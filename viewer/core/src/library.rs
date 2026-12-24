//! Finds recordings in the chosen folders and changes their files.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::ai::{Ai, Compiled, Section, Text};
use crate::edits::{Edits, start_key};
use crate::transcript::{self, Segment};
use crate::{Error, Result, io, write_atomic};

const AUDIO: &[&str] = &[
    "wav", "mp3", "m4a", "aac", "flac", "ogg", "opus", "wma", "aiff", "aif", "caf", "amr", "3gp",
    "3ga", "webm", "mp4", "m4v", "mov", "mkv", "avi",
];
const EDITS: &str = ".edits.json";
const AI: &str = ".ai.json";
const NOTE: &str = ".index.html";
const MAX_DEPTH: usize = 20;
const PREVIEW_CHARS: usize = 160;

#[derive(Debug, Clone, Serialize)]
pub struct Folder {
    pub path: PathBuf,
    pub name: String,
    pub children: Vec<Folder>,
    pub has_note: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    /// Folder and base name; stable across scans.
    pub id: String,
    pub dir: PathBuf,
    pub title: String,
    pub file: String,
    /// Seconds since 1970, from the audio file.
    pub modified: u64,
    /// False while there is no Whisper result yet.
    pub ready: bool,
    pub done: bool,
    pub important: bool,
    /// There is a text file, perhaps one without a Whisper result.
    pub has_text: bool,
    /// There are corrections by hand.
    pub corrected: bool,
    pub preview: String,
    #[serde(skip)]
    files: Files,
    #[serde(skip)]
    search: String,
}

#[derive(Debug, Clone, Default)]
struct Files {
    audio: Option<PathBuf>,
    json: Option<PathBuf>,
    txt: Option<PathBuf>,
    edits: Option<PathBuf>,
    ai: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Detail {
    pub id: String,
    pub done: bool,
    pub important: bool,
    pub segments: Vec<Segment>,
    /// Content of the `.txt` file.
    pub text: String,
    /// What the `.txt` file would contain if it were written now.
    pub compiled: String,
    /// The whole recording was cleaned up by a language model.
    pub cleaned: bool,
    pub kompilat: Option<Kompilat>,
}

/// The text a language model wrote from all segments.
#[derive(Debug, Clone, Serialize)]
pub struct Kompilat {
    pub model: String,
    pub markdown: String,
    pub sections: Vec<Part>,
    /// Segments were changed since.
    pub stale: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Part {
    pub start: f64,
    pub end: f64,
    /// What Whisper heard in this stretch.
    pub original: String,
    pub markdown: String,
    pub html: String,
}

#[derive(Default)]
pub struct Library {
    pub folders: Vec<Folder>,
    pub items: Vec<Item>,
    index: HashMap<String, usize>,
}

impl Library {
    pub fn scan(roots: &[PathBuf]) -> Self {
        let mut items = Vec::new();
        let folders = roots
            .iter()
            .filter(|r| r.is_dir())
            .map(|r| scan_folder(r, 0, &mut items).unwrap_or_else(|| Folder::new(r, vec![], false)))
            .collect();
        let index = items
            .iter()
            .enumerate()
            .map(|(i, item): (usize, &Item)| (item.id.clone(), i))
            .collect();
        Self {
            folders,
            items,
            index,
        }
    }

    fn get(&self, id: &str) -> Result<&Item> {
        self.index
            .get(id)
            .map(|i| &self.items[*i])
            .ok_or_else(|| Error::UnknownItem(id.into()))
    }

    pub fn audio(&self, id: &str) -> Result<&Path> {
        let audio = self.get(id)?.files.audio.as_deref();
        audio.ok_or_else(|| Error::UnknownItem(id.into()))
    }

    pub fn item(&self, id: &str) -> Result<&Item> {
        self.get(id)
    }

    /// Writes a new Whisper result and its text file beside the recording, in the form the Python
    /// program uses. Corrections that no longer fit the new text are set aside in the edits file.
    pub fn save_transcript(&mut self, id: &str, result: &Value) -> Result<Item> {
        let item = self.get(id)?;
        let audio = item.files.audio.clone().ok_or_else(|| Error::UnknownItem(id.into()))?;
        let json = item.files.json.clone().unwrap_or_else(|| audio.with_extension("json"));
        let txt = item.files.txt.clone().unwrap_or_else(|| audio.with_extension("txt"));
        let edits_path = item.edits_path();
        let mut edits = Edits::load(&edits_path)?;
        let text = |s: &Value| s["text"].as_str().unwrap_or_default().trim().to_owned();
        let segments = result["segments"].as_array().map(Vec::as_slice).unwrap_or_default();

        if edits.texts().next().is_some() {
            let new: HashMap<_, _> = segments
                .iter()
                .map(|s| (start_key(s["start"].as_f64().unwrap_or_default()), text(s)))
                .collect();
            // An unreadable old result matches nothing, so every correction is set aside.
            let old = transcript::load(&json, &Edits::default(), &Ai::default()).unwrap_or_default();
            let same: HashSet<_> = old
                .into_iter()
                .filter(|s| new.get(&s.key) == Some(&s.original))
                .map(|s| s.key)
                .collect();
            if edits.set_aside(|key| same.contains(key)) {
                edits.save(&edits_path)?;
            }
        }
        let lines: String = segments.iter().map(|s| text(s) + "\n").collect();
        let mut document = serde_json::to_string_pretty(result).expect("JSON values serialize");
        document.push('\n');
        // The result comes last: only with it does the recording count as done.
        write_atomic(&txt, lines.as_bytes())?;
        write_atomic(&json, document.as_bytes())?;

        let i = self.index[id];
        let item = &mut self.items[i];
        item.files.json = Some(json);
        item.files.txt = Some(txt);
        item.ready = true;
        item.refresh();
        Ok(item.clone())
    }

    pub fn detail(&self, id: &str) -> Result<Detail> {
        let item = self.get(id)?;
        let edits = Edits::load(&item.edits_path())?;
        let ai = Ai::load(&item.ai_path())?;
        let segments = match &item.files.json {
            Some(json) => transcript::load(json, &edits, &ai)?,
            None => vec![],
        };
        let text = match &item.files.txt {
            Some(txt) => read_lossy(txt)?,
            None => String::new(),
        };
        Ok(Detail {
            id: item.id.clone(),
            done: edits.done(),
            important: edits.important(),
            compiled: transcript::merge(segments.iter().map(Segment::text)),
            cleaned: ai.cleaned,
            kompilat: ai.compiled.map(|c| kompilat(c, &segments)),
            segments,
            text,
        })
    }

    /// Reads the edits again, changes them and writes them back.
    fn change(&mut self, id: &str, change: impl FnOnce(&mut Edits)) -> Result<Detail> {
        let path = self.get(id)?.edits_path();
        let mut edits = Edits::load(&path)?;
        change(&mut edits);
        edits.save(&path)?;
        let i = self.index[id];
        let item = &mut self.items[i];
        item.files.edits = Some(path);
        item.refresh();
        self.detail(id)
    }

    /// The same for the texts of the language model.
    fn change_ai(&mut self, id: &str, change: impl FnOnce(&mut Ai)) -> Result<Detail> {
        let path = self.get(id)?.ai_path();
        let mut ai = Ai::load(&path)?;
        change(&mut ai);
        ai.save(&path)?;
        let i = self.index[id];
        let item = &mut self.items[i];
        item.files.ai = Some(path);
        item.refresh();
        self.detail(id)
    }

    /// Adds texts from a language model, as pairs of key and text. `all`: this completes the recording.
    pub fn save_ai_texts(&mut self, id: &str, texts: Vec<(String, String)>, all: bool) -> Result<Detail> {
        let detail = self.detail(id)?;
        let originals: HashMap<_, _> = detail.segments.into_iter().map(|s| (s.key, s.original)).collect();
        self.change_ai(id, |ai| {
            for (key, text) in texts {
                if let Some(from) = originals.get(&key) {
                    let from = from.clone();
                    ai.texts.insert(key, Text { from, text });
                }
            }
            ai.cleaned |= all;
        })
    }

    /// Goes back to the original, for one segment or for all. Corrections by hand stay.
    pub fn drop_ai_texts(&mut self, id: &str, key: Option<&str>) -> Result<Detail> {
        self.change_ai(id, |ai| match key {
            Some(key) => drop(ai.texts.remove(key)),
            None => {
                ai.texts.clear();
                ai.cleaned = false;
            }
        })
    }

    pub fn save_kompilat(&mut self, id: &str, model: String, sections: Vec<Section>) -> Result<Detail> {
        self.change_ai(id, |ai| ai.compiled = Some(Compiled { model, sections }))
    }

    /// Where a Markdown copy would go by default.
    pub fn markdown_path(&self, id: &str) -> Result<PathBuf> {
        let item = self.get(id)?;
        Ok(item.dir.join(format!("{}.md", item.title)))
    }

    /// Saves a correction. `None`, or the original text, removes it, and the language model's text too.
    pub fn save_text(&mut self, id: &str, key: &str, text: Option<&str>) -> Result<Detail> {
        let detail = self.detail(id)?;
        let segment = detail.segments.iter().find(|s| s.key == key);
        let segment = segment.ok_or_else(|| Error::UnknownItem(format!("{id} @ {key}")))?;
        let text = text.map(str::trim).filter(|t| *t != segment.original);
        if text.is_none() && segment.ai.is_some() {
            self.drop_ai_texts(id, Some(key))?;
        }
        let text = text.filter(|t| Some(*t) != segment.ai.as_deref());
        self.change(id, |e| e.set_text(key, text))
    }

    pub fn set_done(&mut self, id: &str, on: bool) -> Result<Detail> {
        self.change(id, |e| e.set_done(on))
    }

    pub fn set_important(&mut self, id: &str, on: bool) -> Result<Detail> {
        self.change(id, |e| e.set_important(on))
    }

    /// Overwrites the `.txt` file with the corrected text.
    pub fn write_text(&mut self, id: &str) -> Result<Detail> {
        let detail = self.detail(id)?;
        let i = self.index[id];
        let item = &mut self.items[i];
        let json = item.files.json.as_deref();
        let json = json.ok_or_else(|| Error::UnknownItem(id.into()))?;
        let path = item
            .files
            .txt
            .clone()
            .unwrap_or_else(|| json.with_extension("txt"));
        write_atomic(&path, detail.compiled.as_bytes())?;
        item.files.txt = Some(path);
        item.refresh();
        self.detail(id)
    }

    /// Recordings whose title or text contains the query, in list order.
    pub fn search(&self, query: &str) -> Vec<String> {
        let query = fold(query.trim());
        self.items
            .iter()
            .filter(|i| i.search.contains(&query))
            .map(|i| i.id.clone())
            .collect()
    }

    /// The folder's `.index.html`, reduced to harmless markup.
    pub fn note(&self, dir: &Path) -> Result<Option<String>> {
        if !self.folders.iter().any(|f| f.contains(dir)) {
            return Err(Error::UnknownItem(dir.display().to_string()));
        }
        let path = dir.join(NOTE);
        if !path.is_file() {
            return Ok(None);
        }
        Ok(Some(ammonia::clean(&read_lossy(&path)?)))
    }
}

impl Folder {
    fn new(path: &Path, children: Vec<Folder>, has_note: bool) -> Self {
        Self {
            name: path
                .file_name()
                .map(|n| nfc(&n.to_string_lossy()))
                .unwrap_or_else(|| path.display().to_string()),
            path: path.to_path_buf(),
            children,
            has_note,
        }
    }

    fn contains(&self, dir: &Path) -> bool {
        self.path == dir || self.children.iter().any(|c| c.contains(dir))
    }
}

impl Item {
    /// Uses the name of the Whisper file, as the prototype does.
    fn edits_path(&self) -> PathBuf {
        let known = self.files.edits.clone();
        known.unwrap_or_else(|| self.beside(EDITS))
    }

    fn ai_path(&self) -> PathBuf {
        let known = self.files.ai.clone();
        known.unwrap_or_else(|| self.beside(AI))
    }

    fn beside(&self, ending: &str) -> PathBuf {
        let files = &self.files;
        let base = files.json.as_ref().or(files.audio.as_ref());
        let stem = base.and_then(|p| p.file_stem()).unwrap_or_default();
        let mut name = stem.to_os_string();
        name.push(ending);
        self.dir.join(name)
    }

    fn refresh(&mut self) {
        let edits = self.files.edits.as_deref();
        // A damaged file must not hide the recording; opening it reports the error.
        let edits = edits.and_then(|p| Edits::load(p).ok()).unwrap_or_default();
        let ai = self.files.ai.as_deref();
        let ai = ai.and_then(|p| Ai::load(p).ok()).unwrap_or_default();
        let txt = self.files.txt.as_deref();
        let text = txt.and_then(|p| read_lossy(p).ok()).unwrap_or_default();
        self.done = edits.done();
        self.important = edits.important();
        self.corrected = edits.texts().next().is_some();
        self.has_text = txt.is_some();
        self.preview = preview(&text);
        self.search = fold(&self.title);
        for t in std::iter::once(text.as_str()).chain(edits.texts()).chain(ai.texts.values().map(|t| t.text.as_str())) {
            self.search.push('\n');
            self.search.push_str(&fold(t));
        }
    }
}

/// `None` for folders without any recording.
fn scan_folder(dir: &Path, depth: usize, items: &mut Vec<Item>) -> Option<Folder> {
    let before = items.len();
    let mut children = Vec::new();
    let mut found: BTreeMap<String, Files> = BTreeMap::new();
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| Some(e.ok()?.path()))
        .collect();
    entries.sort();
    let mut dirs = Vec::new();
    for path in entries {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        // Links to folders could lead in circles.
        if path.is_dir() {
            if !path.is_symlink() && depth < MAX_DEPTH {
                dirs.push(path);
            }
            continue;
        }
        let lower = name.to_lowercase();
        if lower.ends_with(EDITS) {
            let stem = nfc(&name[..name.len() - EDITS.len()]);
            found.entry(stem).or_default().edits = Some(path);
            continue;
        }
        if lower.ends_with(AI) {
            let stem = nfc(&name[..name.len() - AI.len()]);
            found.entry(stem).or_default().ai = Some(path);
            continue;
        }
        let Some((stem, _)) = name.rsplit_once('.') else {
            continue;
        };
        let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or_default();
        if !matches!(ext, "json" | "txt") && !AUDIO.contains(&ext) {
            continue;
        }
        let files = found.entry(nfc(stem)).or_default();
        match ext {
            "json" => files.json = Some(path),
            "txt" => files.txt = Some(path),
            _ => files.audio = Some(path),
        }
    }

    let mut own: Vec<Item> = found
        .into_iter()
        .filter_map(|(title, files)| {
            let audio = files.audio.as_ref()?;
            let modified = std::fs::metadata(audio).and_then(|m| m.modified()).ok();
            let mut item = Item {
                id: dir.join(&title).to_string_lossy().into_owned(),
                dir: dir.to_path_buf(),
                file: nfc(&audio.file_name()?.to_string_lossy()),
                modified: modified
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs()),
                ready: files.json.is_some(),
                done: false,
                important: false,
                has_text: false,
                corrected: false,
                preview: String::new(),
                search: String::new(),
                title,
                files,
            };
            item.refresh();
            Some(item)
        })
        .collect();
    own.sort_by(|a, b| natural(&a.title).cmp(&natural(&b.title)));
    items.append(&mut own);

    dirs.sort_by_key(|d| natural(&d.file_name().unwrap_or_default().to_string_lossy()));
    for d in dirs {
        children.extend(scan_folder(&d, depth + 1, items));
    }
    (items.len() > before).then(|| Folder::new(dir, children, dir.join(NOTE).is_file()))
}

fn kompilat(compiled: Compiled, segments: &[Segment]) -> Kompilat {
    let begin = |s: &Section| segments.iter().position(|g| g.key == s.start);
    let starts: Vec<_> = compiled.sections.iter().map(begin).collect();
    let mut stale = starts.first() != Some(&Some(0));
    let mut parts = Vec::new();
    for (i, section) in compiled.sections.iter().enumerate() {
        let from = starts[i].unwrap_or(segments.len());
        let to = starts.get(i + 1).copied().flatten().unwrap_or(segments.len()).max(from);
        let own = &segments[from..to];
        stale |= section.from != spoken(own.iter().map(Segment::text));
        parts.push(Part {
            start: own.first().map_or(0.0, |s| s.start),
            end: own.last().map_or(0.0, |s| s.end),
            original: spoken(own.iter().map(|s| s.original.as_str())),
            html: html(&section.markdown),
            markdown: section.markdown.clone(),
        });
    }
    let markdown: Vec<_> = compiled.sections.iter().map(|s| s.markdown.as_str()).collect();
    Kompilat {
        markdown: markdown.join("\n\n") + "\n",
        model: compiled.model,
        sections: parts,
        stale,
    }
}

/// Texts of segments in one line.
pub fn spoken<'a>(texts: impl Iterator<Item = &'a str>) -> String {
    texts.filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
}

fn html(markdown: &str) -> String {
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, pulldown_cmark::Parser::new(markdown));
    ammonia::clean(&html)
}

/// macOS may store "ü" as two characters; compare and show it as one.
fn nfc(s: &str) -> String {
    s.nfc().collect()
}

fn fold(s: &str) -> String {
    nfc(s).to_lowercase()
}

fn read_lossy(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).map_err(io(path))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn preview(text: &str) -> String {
    let mut out = String::new();
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
        if out.chars().count() > PREVIEW_CHARS {
            return out.chars().take(PREVIEW_CHARS).chain(['…']).collect();
        }
    }
    out
}

/// Sort key that puts "Teil 2" before "Teil 10".
fn natural(s: &str) -> Vec<(u8, u64, String)> {
    let mut key = Vec::new();
    let mut chars = s.to_lowercase().chars().collect::<Vec<_>>().into_iter().peekable();
    while let Some(c) = chars.peek().copied() {
        let digit = c.is_ascii_digit();
        let mut part = String::new();
        while let Some(c) = chars.next_if(|c| c.is_ascii_digit() == digit) {
            part.push(c);
        }
        match part.parse() {
            Ok(n) if digit => key.push((0, n, part)),
            _ => key.push((1, 0, part)),
        }
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const JSON: &str = r#"{"segments":[{"start":0.0,"end":1.5,"text":" Der Apfelbaum,"},{"start":1.5,"end":3.0,"text":" er blüht."}]}"#;

    fn archive() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("Handy");
        fs::create_dir(&sub).unwrap();
        fs::create_dir(dir.path().join("leer")).unwrap();
        for n in ["Teil 10", "Teil 2", "über"] {
            fs::write(sub.join(format!("{n}.mp3")), "").unwrap();
        }
        fs::write(sub.join("Teil 2.json"), JSON).unwrap();
        fs::write(sub.join("Teil 2.txt"), "Der Apfelbaum,\ner blüht.\n").unwrap();
        // "ü" in two characters, as some macOS tools write it
        fs::write(sub.join("u\u{308}ber.json"), JSON).unwrap();
        fs::write(sub.join(".index.html"), "<h3>Notiz</h3><script>x()</script>").unwrap();
        let lib = Library::scan(&[dir.path().to_path_buf()]);
        (dir, lib)
    }

    fn id(lib: &Library, title: &str) -> String {
        lib.items.iter().find(|i| i.title == title).unwrap().id.clone()
    }

    #[test]
    fn finds_recordings_in_natural_order() {
        let (_dir, lib) = archive();
        let found: Vec<_> = lib.items.iter().map(|i| (i.title.as_str(), i.ready)).collect();
        assert_eq!(found, [("Teil 2", true), ("Teil 10", false), ("über", true)]);
        assert_eq!(lib.folders[0].children.len(), 1, "empty folder is hidden");
        assert!(lib.folders[0].children[0].has_note);
    }

    #[test]
    fn corrections_leave_the_whisper_result_alone() {
        let (dir, mut lib) = archive();
        let id = id(&lib, "Teil 2");
        let d = lib.save_text(&id, "1.5", Some(" er blüht schon. ")).unwrap();
        assert_eq!(d.segments[1].text(), "er blüht schon.");
        assert_eq!(d.segments[1].original, "er blüht.");
        assert_ne!(d.text, d.compiled);
        let d = lib.write_text(&id).unwrap();
        assert_eq!(d.text, "Der Apfelbaum, er blüht schon.\n");
        assert_eq!(fs::read_to_string(dir.path().join("Handy/Teil 2.json")).unwrap(), JSON);

        let d = lib.save_text(&id, "1.5", None).unwrap();
        assert_eq!(d.segments[1].edited, None);
        assert!(lib.save_text(&id, "99", Some("x")).is_err());
    }

    #[test]
    fn marks_are_kept_and_text_is_searchable() {
        let (dir, mut lib) = archive();
        let id = id(&lib, "über");
        lib.set_important(&id, true).unwrap();
        lib.save_text(&id, "0", Some("Die Kirsche,")).unwrap();
        assert!(dir.path().join("Handy/u\u{308}ber.edits.json").is_file());
        assert_eq!(lib.search("KIRSCHE"), [id.clone()]);
        assert_eq!(lib.search("u\u{308}ber").len(), 1);
        let again = Library::scan(&[dir.path().to_path_buf()]);
        let item = again.items.iter().find(|i| i.id == id).unwrap();
        assert!(item.important && !item.done);
    }

    #[test]
    fn ai_texts_come_after_hand_corrections_and_before_the_original() {
        let (dir, mut lib) = archive();
        let id = id(&lib, "Teil 2");
        lib.save_text(&id, "0", Some("Von Hand,")).unwrap();
        let both = vec![("0".into(), "KI,".into()), ("1.5".into(), "er blüht bald.".into())];
        let d = lib.save_ai_texts(&id, both, true).unwrap();
        assert_eq!((d.compiled.as_str(), d.cleaned), ("Von Hand, er blüht bald.\n", true));
        assert_eq!(d.segments[1].original, "er blüht.");
        assert_eq!(lib.search("bald"), [id.clone()]);

        // Correcting back to the original also drops the text of the language model.
        let d = lib.save_text(&id, "1.5", Some("er blüht.")).unwrap();
        assert_eq!((d.segments[1].ai.as_deref(), d.segments[1].text()), (None, "er blüht."));
        let d = lib.save_text(&id, "0", Some("KI,")).unwrap();
        assert_eq!((d.segments[0].edited.as_deref(), d.segments[0].text()), (None, "KI,"));
        let d = lib.drop_ai_texts(&id, None).unwrap();
        assert_eq!((d.segments[0].text(), d.cleaned), ("Der Apfelbaum,", false));
        assert_eq!(fs::read_to_string(dir.path().join("Handy/Teil 2.json")).unwrap(), JSON);
        assert_eq!(Library::scan(&[dir.path().to_path_buf()]).items.len(), 3);
    }

    #[test]
    fn a_new_transcription_makes_ai_texts_void() {
        let (dir, mut lib) = archive();
        let id = id(&lib, "Teil 2");
        lib.save_ai_texts(&id, vec![("1.5".into(), "er blüht bald.".into())], false).unwrap();
        fs::write(dir.path().join("Handy/Teil 2.json"), JSON.replace("blüht", "welkt")).unwrap();
        assert_eq!(lib.detail(&id).unwrap().segments[1].text(), "er welkt.");
    }

    #[test]
    fn a_new_recording_gets_its_files() {
        let (dir, mut lib) = archive();
        let id = id(&lib, "Teil 10");
        let result: Value = serde_json::from_str(JSON).unwrap();
        let item = lib.save_transcript(&id, &result).unwrap();
        assert!(item.ready && item.has_text && !item.corrected);
        assert_eq!(item.preview, "Der Apfelbaum, er blüht.");
        let txt = fs::read_to_string(dir.path().join("Handy/Teil 10.txt")).unwrap();
        assert_eq!(txt, "Der Apfelbaum,\ner blüht.\n");
        assert_eq!(lib.detail(&id).unwrap().segments.len(), 2);
        assert!(!dir.path().join("Handy/Teil 10.edits.json").exists());
    }

    #[test]
    fn a_new_result_sets_corrections_aside_that_no_longer_fit() {
        let (dir, mut lib) = archive();
        let id = id(&lib, "Teil 2");
        lib.set_important(&id, true).unwrap();
        lib.save_text(&id, "0", Some("Der Birnbaum,")).unwrap();
        lib.save_text(&id, "1.5", Some("er blüht spät.")).unwrap();
        let result: Value = serde_json::from_str(&JSON.replace("er blüht", "er glüht")).unwrap();
        let item = lib.save_transcript(&id, &result).unwrap();
        assert!(item.corrected && item.important);
        let texts: Vec<_> = lib.detail(&id).unwrap().segments.iter().map(|s| s.text().to_owned()).collect();
        assert_eq!(texts, ["Der Birnbaum,", "er glüht."]);
        let edits = fs::read_to_string(dir.path().join("Handy/Teil 2.edits.json")).unwrap();
        assert!(edits.contains("er blüht spät."), "nothing is lost: {edits}");
    }

    #[test]
    fn the_kompilat_knows_its_segments_and_when_they_changed() {
        let (_dir, mut lib) = archive();
        let id = id(&lib, "Teil 2");
        let section = |start: &str, from: &str, markdown: &str| Section {
            start: start.into(),
            from: from.into(),
            markdown: markdown.into(),
        };
        let sections = vec![
            section("0", "Der Apfelbaum,", "## Garten\n\nDer Baum<script>x</script>"),
            section("1.5", "er blüht.", "- blüht"),
        ];
        let k = lib.save_kompilat(&id, "m".into(), sections).unwrap().kompilat.unwrap();
        assert!(!k.stale && k.sections[1].start == 1.5 && k.sections[1].end == 3.0);
        assert!(k.sections[0].html.contains("<h2>Garten</h2>") && !k.sections[0].html.contains("script"));
        assert_eq!(k.sections[1].original, "er blüht.");
        let d = lib.save_text(&id, "1.5", Some("er blüht nicht.")).unwrap();
        assert!(d.kompilat.unwrap().stale);
    }

    #[test]
    fn notes_lose_their_scripts() {
        let (dir, lib) = archive();
        let note = lib.note(&dir.path().join("Handy")).unwrap().unwrap();
        assert_eq!(note, "<h3>Notiz</h3>");
        assert!(lib.note(Path::new("/etc")).is_err());
    }
}
