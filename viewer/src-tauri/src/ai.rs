//! Commands for language models: setting up services, and the jobs they do.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use batch_stt_ai::{self as ai, Client, Kind, Line, Service};
use batch_stt_archive::ai::Section;
use batch_stt_archive::library::{Detail, spoken};
use batch_stt_archive::transcript::Segment;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tokio_util::sync::CancellationToken;

use crate::{Archive, OLD_IDENTIFIER, Settings, text};

/// Under this name the keys are in the system's keychain.
const KEYCHAIN: &str = "com.rphki.batch-stt";

/// `name` tells the web view which message to show.
#[derive(Serialize)]
pub struct Failure {
    name: &'static str,
    message: String,
}

impl From<ai::Error> for Failure {
    fn from(e: ai::Error) -> Self {
        Self {
            name: e.name(),
            message: e.to_string(),
        }
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self { name: "other", message }
    }
}

impl Failure {
    fn named(name: &'static str) -> Self {
        Self { name, message: name.into() }
    }

    fn keychain(e: keyring::Error) -> Self {
        Self {
            name: "keychain",
            message: e.to_string(),
        }
    }
}

type Answer<T> = Result<T, Failure>;

#[derive(Serialize)]
pub struct Services {
    services: Vec<Shown>,
    current: Option<String>,
}

#[derive(Serialize)]
struct Shown {
    #[serde(flatten)]
    service: Service,
    /// Texts stay on this computer or in the network around it.
    private: bool,
}

impl Services {
    fn of(settings: Settings) -> Self {
        let shown = |service: Service| Shown {
            private: service.is_private(),
            service,
        };
        Self {
            services: settings.services.into_iter().map(shown).collect(),
            current: settings.service,
        }
    }
}

fn key_entry(id: &str) -> Answer<keyring::Entry> {
    keyring::Entry::new(KEYCHAIN, id).map_err(Failure::keychain)
}

/// The entry from before the program was renamed.
fn old_key_entry(id: &str) -> Answer<keyring::Entry> {
    keyring::Entry::new(OLD_IDENTIFIER, id).map_err(Failure::keychain)
}

fn load_key(service: &Service) -> Answer<Option<String>> {
    if !service.has_key {
        return Ok(None);
    }
    match key_entry(&service.id)?.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => match old_key_entry(&service.id)?.get_password() {
            Ok(key) => {
                // Copied, so that the old program keeps working. If that fails, it is read there again.
                let _ = key_entry(&service.id)?.set_password(&key);
                Ok(Some(key))
            }
            Err(keyring::Error::NoEntry) => Err(ai::Error::Key.into()),
            Err(e) => Err(Failure::keychain(e)),
        },
        Err(e) => Err(Failure::keychain(e)),
    }
}

/// The keychain may ask the person first, so this must not hold up other commands.
async fn client(service: Service) -> Answer<Client> {
    let work = move || Ok(Client::new(&service, load_key(&service)?)?);
    tauri::async_runtime::spawn_blocking(work).await.map_err(text)?
}

fn find(settings: &Settings, id: &str) -> Answer<Service> {
    let found = settings.services.iter().find(|s| s.id == id);
    found.cloned().ok_or_else(|| Failure::named("noService"))
}

#[tauri::command(async)]
pub fn ai_services(app: AppHandle) -> Services {
    Services::of(Settings::load(&app))
}

#[derive(Serialize)]
pub struct Added {
    #[serde(flatten)]
    services: Services,
    id: String,
    models: Vec<String>,
}

/// Adds a service once it has answered with its list of models.
#[tauri::command]
pub async fn ai_add_service(app: AppHandle, kind: Kind, name: String, url: String, key: String) -> Answer<Added> {
    let key = Some(key.trim().to_owned()).filter(|k| !k.is_empty());
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let mut service = Service {
        id: format!("{:x}", now.as_micros()),
        name: name.trim().to_owned(),
        kind,
        url: if kind == Kind::Local { ai::server_url(&url)? } else { String::new() },
        model: String::new(),
        has_key: key.is_some(),
    };
    let models = Client::new(&service, key.clone())?.models().await?;
    if models.is_empty() {
        return Err(Failure::named("noModels"));
    }
    const CLAUDE: &str = "claude-opus-5-6";
    // One model leaves no choice; otherwise the person picks.
    if models.len() == 1 {
        service.model = models[0].clone();
    } else if kind == Kind::Anthropic && models.iter().any(|m| m == CLAUDE) {
        service.model = CLAUDE.into();
    }
    let id = service.id.clone();
    let save = move || -> Answer<Services> {
        if let Some(key) = key {
            key_entry(&service.id)?.set_password(&key).map_err(Failure::keychain)?;
        }
        let mut settings = Settings::load(&app);
        settings.service.get_or_insert_with(|| service.id.clone());
        settings.services.push(service);
        settings.save(&app)?;
        Ok(Services::of(settings))
    };
    let services = tauri::async_runtime::spawn_blocking(save).await.map_err(text)??;
    Ok(Added { services, id, models })
}

#[tauri::command]
pub async fn ai_models(app: AppHandle, id: String) -> Answer<Vec<String>> {
    let service = find(&Settings::load(&app), &id)?;
    Ok(client(service).await?.models().await?)
}

#[tauri::command(async)]
pub fn ai_set_model(app: AppHandle, id: String, model: String) -> Answer<Services> {
    let mut settings = Settings::load(&app);
    if let Some(service) = settings.services.iter_mut().find(|s| s.id == id) {
        service.model = model;
    }
    settings.save(&app)?;
    Ok(Services::of(settings))
}

#[tauri::command(async)]
pub fn ai_use_service(app: AppHandle, id: String) -> Answer<Services> {
    let mut settings = Settings::load(&app);
    settings.service = Some(find(&settings, &id)?.id);
    settings.save(&app)?;
    Ok(Services::of(settings))
}

#[tauri::command(async)]
pub fn ai_remove_service(app: AppHandle, id: String) -> Answer<Services> {
    let mut settings = Settings::load(&app);
    let service = find(&settings, &id)?;
    if service.has_key {
        for entry in [key_entry(&id)?, old_key_entry(&id)?] {
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => {}
                Err(e) => return Err(Failure::keychain(e)),
            }
        }
    }
    settings.services.retain(|s| s.id != id);
    if settings.service.as_ref() == Some(&id) {
        // Never moves on to another service unasked: that could be one in the cloud.
        settings.service = None;
    }
    settings.save(&app)?;
    Ok(Services::of(settings))
}

/// Running jobs by recording, at most one each.
#[derive(Default)]
pub struct Jobs(Mutex<HashMap<String, CancellationToken>>);

impl Jobs {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, CancellationToken>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn run<T>(&self, id: &str, work: impl Future<Output = Answer<T>>) -> Answer<T> {
        let token = CancellationToken::new();
        match self.lock().entry(id.to_owned()) {
            Entry::Occupied(_) => return Err(Failure::named("busy")),
            Entry::Vacant(free) => free.insert(token.clone()),
        };
        let result = token.run_until_cancelled(work).await;
        self.lock().remove(id);
        result.unwrap_or_else(|| Err(Failure::named("cancelled")))
    }
}

#[tauri::command]
pub fn ai_cancel(jobs: State<Jobs>, id: String) {
    if let Some(token) = jobs.lock().get(&id) {
        token.cancel();
    }
}

#[derive(Clone, Serialize)]
pub struct Progress {
    done: usize,
    total: usize,
    /// The recording with everything finished so far.
    detail: Option<Detail>,
}

fn chosen(app: &AppHandle, id: &str) -> Answer<Service> {
    let service = find(&Settings::load(app), id)?;
    if service.model.is_empty() {
        return Err(Failure::named("noModel"));
    }
    Ok(service)
}

/// Cleans up the language of one segment (`key`) or of all.
#[tauri::command]
pub async fn ai_clean(
    app: AppHandle,
    archive: State<'_, Archive>,
    jobs: State<'_, Jobs>,
    id: String,
    key: Option<String>,
    service: String,
    progress: Channel<Progress>,
) -> Answer<Detail> {
    let service = chosen(&app, &service)?;
    let segments = archive.lock().detail(&id).map_err(text)?.segments;
    let one = match &key {
        Some(key) => Some(segments.iter().position(|s| s.key == *key).ok_or_else(|| Failure::named("other"))?),
        None => None,
    };
    let line = |s: &Segment| Line {
        text: s.edited.as_ref().unwrap_or(&s.original).clone(),
        locked: s.edited.is_some(),
    };
    let lines: Vec<Line> = segments.iter().map(line).collect();
    let total = lines.len();
    let work = async {
        let client = client(service).await?;
        ai::clean(&client, &lines, one, |changes, done| {
            let texts = changes.into_iter().map(|c| (segments[c.line].key.clone(), c.text)).collect();
            let saved = archive.lock().save_ai_texts(&id, texts, false);
            let detail = saved.map_err(|e| ai::Error::Other(e.to_string()))?;
            // A closed window does not matter: the texts are saved.
            let _ = progress.send(Progress { done, total, detail: Some(detail) });
            Ok(())
        })
        .await?;
        Ok(archive.lock().save_ai_texts(&id, vec![], one.is_none()).map_err(text)?)
    };
    jobs.run(&id, work).await
}

/// Writes one continuous Markdown text from all segments.
#[tauri::command]
pub async fn ai_compile(
    app: AppHandle,
    archive: State<'_, Archive>,
    jobs: State<'_, Jobs>,
    id: String,
    service: String,
    progress: Channel<Progress>,
) -> Answer<Detail> {
    let service = chosen(&app, &service)?;
    let model = service.model.clone();
    let segments = archive.lock().detail(&id).map_err(text)?.segments;
    let line = |s: &Segment| Line {
        text: s.text().to_owned(),
        locked: false,
    };
    let lines: Vec<Line> = segments.iter().map(line).collect();
    let total = lines.len();
    let work = async {
        let client = client(service).await?;
        let report = |done| {
            let _ = progress.send(Progress { done, total, detail: None });
        };
        let sections = ai::compile(&client, &lines, report).await?;
        let sections = sections
            .into_iter()
            .map(|s| Section {
                start: segments[s.lines.start].key.clone(),
                from: spoken(segments[s.lines].iter().map(Segment::text)),
                markdown: s.markdown,
            })
            .collect();
        Ok(archive.lock().save_kompilat(&id, model, sections).map_err(text)?)
    };
    jobs.run(&id, work).await
}

/// Takes the original again, for one segment or for all.
#[tauri::command(async)]
pub fn ai_undo(archive: State<Archive>, id: String, key: Option<String>) -> Answer<Detail> {
    Ok(archive.lock().drop_ai_texts(&id, key.as_deref()).map_err(text)?)
}

/// Asks where to put the compiled text as a file. `None` if the person cancels.
#[tauri::command(async)]
pub fn save_markdown(app: AppHandle, archive: State<Archive>, id: String) -> Answer<Option<PathBuf>> {
    let (path, detail) = {
        let library = archive.lock();
        (library.markdown_path(&id).map_err(text)?, library.detail(&id).map_err(text)?)
    };
    let Some(kompilat) = detail.kompilat else {
        return Ok(None);
    };
    let mut dialog = app.dialog().file().add_filter("Markdown", &["md"]);
    if let (Some(dir), Some(name)) = (path.parent(), path.file_name()) {
        dialog = dialog.set_directory(dir).set_file_name(name.to_string_lossy());
    }
    let Some(to) = dialog.blocking_save_file() else {
        return Ok(None);
    };
    let to = to.into_path().map_err(text)?;
    std::fs::write(&to, kompilat.markdown).map_err(text)?;
    Ok(Some(to))
}
