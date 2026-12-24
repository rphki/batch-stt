//! The `.edits.json` file, shared with the PHP prototype "Whisper Post-Edit":
//!
//! ```json
//! {"done": false, "important": true, "edits": {"12.34": {"text": "…"}}}
//! ```
//!
//! Keys are segment start times, see [`start_key`]. An empty text drops the segment.

use std::path::Path;

use serde_json::{Map, Value, json};

use crate::{Error, Result, io, write_atomic};

#[derive(Debug, Clone, Default)]
pub struct Edits {
    /// The whole document, so that fields added by other versions survive a save.
    doc: Map<String, Value>,
}

/// Start time as the prototype writes it: up to ten decimals, no trailing zeros.
pub fn start_key(start: f64) -> String {
    let s = format!("{start:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

impl Edits {
    /// A missing or empty file means no edits. A damaged file is an error, so it is never overwritten.
    pub fn load(path: &Path) -> Result<Self> {
        let raw = match std::fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(io(path)(e)),
        };
        if raw.trim().is_empty() {
            return Ok(Self::default());
        }
        let damaged = |message: String| Error::Format {
            path: path.to_path_buf(),
            message,
        };
        let value: Value = serde_json::from_str(&raw).map_err(|e| damaged(e.to_string()))?;
        let Value::Object(mut doc) = value else {
            return Err(damaged("not a JSON object".into()));
        };
        // PHP writes `[]` for no edits, and a list when the only keys are 0, 1, …
        if let Some(Value::Array(list)) = doc.get_mut("edits") {
            let map = std::mem::take(list)
                .into_iter()
                .enumerate()
                .map(|(i, v)| (i.to_string(), v))
                .collect();
            doc.insert("edits".into(), Value::Object(map));
        }
        Ok(Self { doc })
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut doc = Map::new();
        doc.insert("done".into(), json!(self.done()));
        doc.insert("important".into(), json!(self.important()));
        doc.insert(
            "edits".into(),
            self.doc.get("edits").cloned().unwrap_or(json!({})),
        );
        for (k, v) in &self.doc {
            if !doc.contains_key(k) {
                doc.insert(k.clone(), v.clone());
            }
        }
        let mut text = serde_json::to_string_pretty(&doc).expect("JSON values serialize");
        text.push('\n');
        write_atomic(path, text.as_bytes())
    }

    fn flag(&self, name: &str) -> bool {
        match self.doc.get(name) {
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_f64() != Some(0.0),
            _ => false,
        }
    }

    pub fn done(&self) -> bool {
        self.flag("done")
    }

    pub fn important(&self) -> bool {
        self.flag("important")
    }

    pub fn set_done(&mut self, on: bool) {
        self.doc.insert("done".into(), json!(on));
    }

    pub fn set_important(&mut self, on: bool) {
        self.doc.insert("important".into(), json!(on));
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.doc.get("edits")?.get(key)?.get("text")?.as_str()
    }

    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.doc
            .get("edits")
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(|m| m.values())
            .filter_map(|v| v.get("text")?.as_str())
    }

    /// Moves the corrections whose key does not pass `keep` to the list "replaced", where they do
    /// nothing but are not lost. Returns whether there were any.
    pub fn set_aside(&mut self, keep: impl Fn(&str) -> bool) -> bool {
        let Some(Value::Object(edits)) = self.doc.get_mut("edits") else {
            return false;
        };
        let (kept, aside): (Map<_, _>, Map<_, _>) =
            std::mem::take(edits).into_iter().partition(|(key, _)| keep(key));
        *edits = kept;
        if aside.is_empty() {
            return false;
        }
        match self.doc.entry("replaced").or_insert_with(|| json!([])) {
            Value::Array(list) => list.push(Value::Object(aside)),
            other => *other = json!([other.take(), aside]),
        }
        true
    }

    /// `None` goes back to the original.
    pub fn set_text(&mut self, key: &str, text: Option<&str>) {
        let edits = self.doc.entry("edits").or_insert_with(|| json!({}));
        if !edits.is_object() {
            *edits = json!({});
        }
        let edits = edits.as_object_mut().expect("just made an object");
        match text {
            Some(text) => {
                edits.insert(key.into(), json!({ "text": text }));
            }
            None => {
                edits.shift_remove(key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_keys_match_the_prototype() {
        for (start, key) in [
            (0.0, "0"),
            (30.0, "30"),
            (100.0, "100"),
            (1893.2, "1893.2"),
            (64.62, "64.62"),
            (0.1 + 0.2, "0.3"),
        ] {
            assert_eq!(start_key(start), key);
        }
    }

    #[test]
    fn reads_the_list_forms_php_writes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.edits.json");
        std::fs::write(&path, r#"{"done":true,"important":false,"edits":[]}"#).unwrap();
        let mut e = Edits::load(&path).unwrap();
        assert!(e.done() && !e.important());
        e.set_text("1.5", Some("Neu"));
        e.save(&path).unwrap();
        assert_eq!(Edits::load(&path).unwrap().text("1.5"), Some("Neu"));

        std::fs::write(&path, r#"{"edits":[{"text":"Anfang"}]}"#).unwrap();
        assert_eq!(Edits::load(&path).unwrap().text("0"), Some("Anfang"));
    }

    #[test]
    fn keeps_unknown_fields_and_other_edits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.edits.json");
        std::fs::write(&path, r#"{"later":[1],"edits":{"1":{"text":"a"},"2":{"text":""}}}"#).unwrap();
        let mut e = Edits::load(&path).unwrap();
        e.set_important(true);
        e.set_text("1", None);
        e.save(&path).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            v,
            json!({"done":false,"important":true,"edits":{"2":{"text":""}},"later":[1]})
        );
    }

    #[test]
    fn a_damaged_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.edits.json");
        std::fs::write(&path, "{\"done\": tr").unwrap();
        assert!(Edits::load(&path).is_err());
        assert!(Edits::load(&dir.path().join("none.edits.json")).is_ok());
    }
}
