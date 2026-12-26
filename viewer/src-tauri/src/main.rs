// No console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

mod ai;
mod convert;

use batch_stt_ai::Service;
use batch_stt_archive::audio;
use batch_stt_archive::library::{Detail, Folder, Item, Library};
use serde::{Deserialize, Serialize};
#[cfg(target_os = "macos")]
use tauri::menu::{Menu, MenuItem};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

/// Settings and keys of the time when this program could only show recordings.
const OLD_IDENTIFIER: &str = "com.rphki.batch-stt-viewer";

/// Converted recordings are kept this long.
const CACHE_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

type Answer<T> = Result<T, String>;

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    folders: Vec<PathBuf>,
    services: Vec<Service>,
    /// The service in use.
    service: Option<String>,
}

impl Settings {
    fn path(app: &AppHandle) -> Answer<PathBuf> {
        Ok(app.path().app_config_dir().map_err(text)?.join("settings.json"))
    }

    fn load(app: &AppHandle) -> Self {
        let read = |path: PathBuf| fs::read_to_string(path).ok();
        // Until something is saved under the new name, the old settings count.
        Self::path(app)
            .ok()
            .and_then(|new| {
                let old = new.parent()?.with_file_name(OLD_IDENTIFIER).join("settings.json");
                read(new).or_else(|| read(old))
            })
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save(&self, app: &AppHandle) -> Answer<()> {
        let path = Self::path(app)?;
        fs::create_dir_all(path.parent().expect("has a folder")).map_err(text)?;
        fs::write(path, serde_json::to_string_pretty(self).map_err(text)?).map_err(text)
    }
}

#[derive(Default)]
struct Archive(Mutex<Library>);

impl Archive {
    fn lock(&self) -> MutexGuard<'_, Library> {
        // A panic in another command leaves the library usable.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Serialize)]
struct Overview {
    folders: Vec<Folder>,
    items: Vec<Item>,
}

fn rescan(app: &AppHandle, folders: &[PathBuf]) -> Overview {
    for folder in folders {
        // Lets the web view read the recordings, and nothing outside the chosen folders.
        let _ = app.asset_protocol_scope().allow_directory(folder, true);
    }
    let library = Library::scan(folders);
    let overview = Overview {
        folders: library.folders.clone(),
        items: library.items.clone(),
    };
    *app.state::<Archive>().lock() = library;
    overview
}

#[tauri::command(async)]
fn load_library(app: AppHandle) -> Overview {
    rescan(&app, &Settings::load(&app).folders)
}

/// Asks for a folder. `None` if the person cancels.
#[tauri::command(async)]
fn add_folder(app: AppHandle) -> Answer<Option<Overview>> {
    let Some(folder) = app.dialog().file().blocking_pick_folder() else {
        return Ok(None);
    };
    let folder = folder.into_path().map_err(text)?;
    let mut settings = Settings::load(&app);
    // A folder inside a listed one is already there; a parent replaces its subfolders.
    if !settings.folders.iter().any(|f| folder.starts_with(f)) {
        settings.folders.retain(|f| !f.starts_with(&folder));
        settings.folders.push(folder);
        settings.save(&app)?;
    }
    Ok(Some(rescan(&app, &settings.folders)))
}

/// Takes a folder off the list; its files stay.
#[tauri::command(async)]
fn remove_folder(app: AppHandle, path: PathBuf) -> Answer<Overview> {
    let mut settings = Settings::load(&app);
    settings.folders.retain(|f| *f != path);
    settings.save(&app)?;
    Ok(rescan(&app, &settings.folders))
}

#[tauri::command(async)]
fn open_item(archive: State<Archive>, id: String) -> Answer<Detail> {
    archive.lock().detail(&id).map_err(text)
}

#[tauri::command(async)]
fn save_text(archive: State<Archive>, id: String, key: String, text: Option<String>) -> Answer<Detail> {
    let saved = archive.lock().save_text(&id, &key, text.as_deref());
    saved.map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn set_done(archive: State<Archive>, id: String, on: bool) -> Answer<Detail> {
    archive.lock().set_done(&id, on).map_err(text)
}

#[tauri::command(async)]
fn set_important(archive: State<Archive>, id: String, on: bool) -> Answer<Detail> {
    archive.lock().set_important(&id, on).map_err(text)
}

#[tauri::command(async)]
fn write_text(archive: State<Archive>, id: String) -> Answer<Detail> {
    archive.lock().write_text(&id).map_err(text)
}

#[tauri::command(async)]
fn search(archive: State<Archive>, query: String) -> Vec<String> {
    archive.lock().search(&query)
}

#[tauri::command(async)]
fn folder_note(archive: State<Archive>, dir: PathBuf) -> Answer<Option<String>> {
    archive.lock().note(&dir).map_err(text)
}

#[tauri::command(async)]
fn audio_path(archive: State<Archive>, id: String) -> Answer<PathBuf> {
    Ok(archive.lock().audio(&id).map_err(text)?.to_path_buf())
}

#[tauri::command(async)]
fn peaks(archive: State<Archive>, id: String, count: usize) -> Answer<Vec<u8>> {
    let path = archive.lock().audio(&id).map_err(text)?.to_path_buf();
    audio::peaks(&path, count.min(2000)).map_err(text)
}

/// A WAV copy in the cache, for recordings the web view cannot play.
#[tauri::command(async)]
fn converted_audio(app: AppHandle, archive: State<Archive>, id: String) -> Answer<PathBuf> {
    let from = archive.lock().audio(&id).map_err(text)?.to_path_buf();
    let dir = cache_dir(&app)?;
    fs::create_dir_all(&dir).map_err(text)?;
    app.asset_protocol_scope().allow_directory(&dir, false).map_err(text)?;
    let meta = fs::metadata(&from).map_err(text)?;
    let mut hash = DefaultHasher::new();
    (&from, meta.len(), meta.modified().ok()).hash(&mut hash);
    let to = dir.join(format!("{:016x}.wav", hash.finish()));
    if !to.is_file() {
        audio::to_wav(&from, &to).map_err(text)?;
    }
    Ok(to)
}

#[tauri::command]
fn version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// The pages the program links to. The window can open no others.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Link {
    Repo,
    Rphki,
    Customwebcode,
}

#[tauri::command]
fn open_link(app: AppHandle, link: Link) -> Answer<()> {
    let url = match link {
        Link::Repo => "https://github.com/rphki/batch-stt",
        Link::Rphki => "https://rphki.com",
        Link::Customwebcode => "https://customwebcode.com",
    };
    app.opener().open_url(url, None::<&str>).map_err(text)
}

const ABOUT: &str = "about";

const QUIT: &str = "quit";

/// The usual menu, but "About" opens the window's own page with links and licenses, and "Quit"
/// asks like closing the window does. Elsewhere no menu is needed, as the window has everything.
#[cfg(target_os = "macos")]
fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::default(app)?;
    if let Some(first) = menu.items()?.first().and_then(|i| i.as_submenu()) {
        first.remove_at(0)?;
        first.insert(&MenuItem::with_id(app, ABOUT, "About BatchSTT", true, None::<&str>)?, 0)?;
        first.remove_at(first.items()?.len() - 1)?;
        first.append(&MenuItem::with_id(app, QUIT, "Quit BatchSTT", true, Some("Cmd+Q"))?)?;
    }
    Ok(menu)
}

/// Whether the window now asks before the program ends: the recording in progress would have to
/// start again.
fn ask_first(app: &AppHandle) -> bool {
    app.state::<convert::Converter>().running() && app.emit("closing", ()).is_ok()
}

fn cache_dir(app: &AppHandle) -> Answer<PathBuf> {
    Ok(app.path().app_cache_dir().map_err(text)?.join("audio"))
}

fn clear_old(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let age = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok());
        if age.is_some_and(|a| a > CACHE_AGE) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == convert::MEASURE) {
        let sound = args.next().unwrap_or_default();
        std::process::exit(convert::measure_graphics(Path::new(&sound)));
    }
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu);
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .on_menu_event(|app, event| {
            if event.id() == ABOUT {
                let _ = app.emit(ABOUT, ());
            } else if event.id() == QUIT && !ask_first(app) {
                app.exit(0);
            }
        })
        .manage(Archive::default())
        .manage(ai::Jobs::default())
        .manage(convert::Converter::default())
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && ask_first(window.app_handle())
            {
                api.prevent_close();
            }
        })
        .setup(|app| {
            if let Ok(dir) = cache_dir(app.handle()) {
                clear_old(&dir);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_library,
            add_folder,
            remove_folder,
            open_item,
            save_text,
            set_done,
            set_important,
            write_text,
            search,
            folder_note,
            audio_path,
            peaks,
            converted_audio,
            version,
            open_link,
            ai::ai_services,
            ai::ai_add_service,
            ai::ai_models,
            ai::ai_set_model,
            ai::ai_use_service,
            ai::ai_remove_service,
            ai::ai_clean,
            ai::ai_compile,
            ai::ai_cancel,
            ai::ai_undo,
            ai::save_markdown,
            convert::convert_models,
            convert::convert_start,
            convert::convert_stop,
            convert::hardware,
            convert::trial,
            convert::graphics_crashed,
            convert::quit
        ])
        .run(tauri::generate_context!())
        .expect("the window could not be opened");
}
