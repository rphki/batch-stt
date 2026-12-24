//! Whisper results combined with the corrections.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ai::Ai;
use crate::edits::{Edits, start_key};
use crate::{Error, Result, io};

/// Segments below this average log probability are marked as uncertain.
/// Whisper itself retries a passage below -1.0; -0.7 is a first guess, not measured.
const UNSURE_LOGPROB: f64 = -0.7;

#[derive(Deserialize)]
struct WhisperResult {
    segments: Vec<WhisperSegment>,
}

#[derive(Deserialize)]
struct WhisperSegment {
    #[serde(default)]
    start: f64,
    #[serde(default)]
    end: f64,
    #[serde(default)]
    text: String,
    avg_logprob: Option<f64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Segment {
    pub key: String,
    pub start: f64,
    pub end: f64,
    pub original: String,
    /// The text a language model suggests in place of the original, if it changed something.
    pub ai: Option<String>,
    /// The corrected text, if there is one. Empty means the segment is dropped.
    pub edited: Option<String>,
    pub unsure: bool,
}

impl Segment {
    pub fn text(&self) -> &str {
        let changed = self.edited.as_deref().or(self.ai.as_deref());
        changed.unwrap_or(&self.original)
    }
}

pub fn load(json: &Path, edits: &Edits, ai: &Ai) -> Result<Vec<Segment>> {
    let raw = std::fs::read_to_string(json).map_err(io(json))?;
    let result: WhisperResult = serde_json::from_str(&raw)
        // Python writes NaN, which is not valid JSON.
        .or_else(|e| {
            if raw.contains("NaN") {
                serde_json::from_str(&raw.replace(": NaN", ": null"))
            } else {
                Err(e)
            }
        })
        .map_err(|e| Error::Format {
            path: json.to_path_buf(),
            message: e.to_string(),
        })?;
    Ok(result
        .segments
        .into_iter()
        .map(|s| {
            let key = start_key(s.start);
            let original = s.text.trim().to_owned();
            Segment {
                ai: ai.text(&key, &original).map(str::to_owned),
                edited: edits.text(&key).map(str::to_owned),
                key,
                start: s.start,
                end: s.end,
                original,
                unsure: s.avg_logprob.is_some_and(|p| p < UNSURE_LOGPROB),
            }
        })
        .collect())
}

/// Joins segments into lines that end with a sentence, like the prototype does.
pub fn merge<'a>(texts: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = String::new();
    let mut line = String::new();
    for text in texts {
        for word in text.split_whitespace() {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        if ends_sentence(&line) {
            out.push_str(&line);
            out.push('\n');
            line.clear();
        }
    }
    if !line.is_empty() {
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn ends_sentence(line: &str) -> bool {
    let line = line
        .strip_suffix(['"', '\'', '»', '”', '’'])
        .unwrap_or(line);
    line.ends_with(['.', '!', '?', '…'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_until_a_sentence_ends() {
        let text = merge([
            "Der Weg verläuft,",
            " in einem  Bogen.",
            "",
            "Er sagte: „Ja!”",
            "Und dann",
        ]);
        assert_eq!(
            text,
            "Der Weg verläuft, in einem Bogen.\nEr sagte: „Ja!”\nUnd dann\n"
        );
        assert_eq!(merge([]), "");
    }

    #[test]
    fn combines_segments_and_edits() {
        let dir = tempfile::tempdir().unwrap();
        let json = dir.path().join("a.json");
        std::fs::write(
            &json,
            r#"{"text":"x","segments":[
                {"start":0,"end":2.5,"text":" Eins.","avg_logprob":-0.2},
                {"start":2.5,"end":4.0,"text":" Zwei.","avg_logprob":-0.9},
                {"start":4.0,"end":5.0,"text":" Drei.","avg_logprob": NaN}],"language":"de"}"#,
        )
        .unwrap();
        let mut edits = Edits::default();
        edits.set_text("2.5", Some("Zwo."));
        edits.set_text("4", Some(""));
        let segs = load(&json, &edits, &Ai::default()).unwrap();
        assert_eq!(
            segs.iter().map(Segment::text).collect::<Vec<_>>(),
            ["Eins.", "Zwo.", ""]
        );
        assert_eq!(segs[1].original, "Zwei.");
        assert_eq!(
            segs.iter().map(|s| s.unsure).collect::<Vec<_>>(),
            [false, true, false]
        );
    }
}
