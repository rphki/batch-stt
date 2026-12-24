//! The `.ai.json` file: what a language model made of a recording. Kept apart from the
//! corrections, so that both the Whisper result and the person's own work stay as they are.
//!
//! ```json
//! {"cleaned": true, "texts": {"12.34": {"from": "…", "text": "…"}},
//!  "compiled": {"model": "…", "sections": [{"start": "0", "from": "…", "markdown": "…"}]}}
//! ```

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Error, Result, io, write_atomic};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// The whole recording was cleaned up, not only single segments.
    pub cleaned: bool,
    /// Changed segments, by the same keys as the corrections.
    pub texts: BTreeMap<String, Text>,
    pub compiled: Option<Compiled>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Text {
    /// The Whisper text it was made from. After a new transcription it no longer applies.
    pub from: String,
    pub text: String,
}

/// One continuous text, made from all segments.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Compiled {
    pub model: String,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Section {
    /// Key of the first segment.
    pub start: String,
    /// What the segments said when the section was made.
    pub from: String,
    pub markdown: String,
}

impl Ai {
    /// A missing file means nothing was done yet. A damaged file is an error, so it is never overwritten.
    pub fn load(path: &Path) -> Result<Self> {
        let raw = match std::fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(io(path)(e)),
        };
        serde_json::from_str(&raw).map_err(|e| Error::Format {
            path: path.to_path_buf(),
            message: e.to_string(),
        })
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut text = serde_json::to_string_pretty(self).expect("plain data serializes");
        text.push('\n');
        write_atomic(path, text.as_bytes())
    }

    pub fn text(&self, key: &str, original: &str) -> Option<&str> {
        let text = self.texts.get(key).filter(|t| t.from == original)?;
        Some(&text.text)
    }
}
