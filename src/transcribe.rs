//! Window loop from mlx-whisper `transcribe.py` plus batch-stt's 90 s chunks and loop retry.

use std::collections::HashMap;

use anyhow::Result;
use mlx_rs::{Array, ops, ops::indexing::IndexOp};
use serde_json::{Value, json};

use crate::{
    decode::{Decoded, Decoder},
    mel::{HOP_LENGTH, N_FRAMES, SAMPLE_RATE},
    model::Whisper,
    tokenizer::Tokenizer,
};

const TEMPERATURES: [f32; 6] = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0];
const COMPRESSION_RATIO_THRESHOLD: f32 = 2.4;
const LOGPROB_THRESHOLD: f32 = -1.0;
const NO_SPEECH_THRESHOLD: f32 = 0.6;
const FRAMES_PER_SECOND: f64 = (SAMPLE_RATE / HOP_LENGTH) as f64;

// Defaults of the Python batch-stt.
const CHUNK_SECS: f64 = 90.0;
const PROMPT_CHARS: usize = 224;
const LOOP_MAX_CONSECUTIVE: usize = 5;
const LOOP_MODE_FRACTION: f64 = 0.4;
const LOOP_MODE_MIN_SEGMENTS: usize = 12;

#[derive(Clone)]
pub struct Segment {
    /// Mel frame at which the window with this segment begins.
    pub seek: usize,
    pub start: f64,
    pub end: f64,
    pub text: String,
    pub tokens: Vec<i32>,
    pub temperature: f32,
    pub avg_logprob: f32,
    pub no_speech_prob: f32,
    pub compression_ratio: f32,
}

impl Segment {
    pub fn to_json(&self, id: usize) -> Value {
        json!({
            "id": id, "seek": self.seek, "start": self.start, "end": self.end, "text": self.text,
            "tokens": self.tokens, "temperature": (f64::from(self.temperature) * 10.0).round() / 10.0,
            "avg_logprob": self.avg_logprob, "compression_ratio": self.compression_ratio,
            "no_speech_prob": self.no_speech_prob,
        })
    }
}

pub struct Transcript {
    pub text: String,
    pub language: String,
    pub segments: Vec<Segment>,
    pub attempts: usize,
}

impl Transcript {
    /// The same document as from mlx-whisper.
    pub fn to_json(&self) -> Value {
        let segments: Vec<_> = self.segments.iter().enumerate().map(|(i, s)| s.to_json(i)).collect();
        json!({ "text": self.text, "segments": segments, "language": self.language })
    }
}

/// What one more window has brought.
pub struct Progress<'a> {
    /// Seconds of the recording that are finished. Starts again if a repeat loop forces a retry.
    pub until: f64,
    pub duration: f64,
    /// The text of this window.
    pub text: &'a str,
}

/// `report` asked to stop.
#[derive(Debug)]
pub struct Cancelled;

/// Whisper got stuck repeating itself in every attempt.
#[derive(Debug)]
pub struct RepeatLoop;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("cancelled")
    }
}

impl std::fmt::Display for RepeatLoop {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("repeat loop in every attempt")
    }
}

impl std::error::Error for Cancelled {}
impl std::error::Error for RepeatLoop {}

type Report<'r> = &'r mut dyn FnMut(Progress) -> bool;

pub struct Transcriber<'a> {
    model: &'a Whisper,
    tokenizer: &'a Tokenizer,
    decoder: Decoder<'a>,
}

fn seconds(frames: usize) -> f64 {
    (frames * HOP_LENGTH) as f64 / SAMPLE_RATE as f64
}

impl<'a> Transcriber<'a> {
    pub fn new(model: &'a Whisper, tokenizer: &'a Tokenizer) -> Result<Self> {
        Ok(Self { model, tokenizer, decoder: Decoder::new(model, tokenizer)? })
    }

    /// One padded `[1, 3000, n_mels]` window.
    fn window(&self, mel: &Array, seek: usize, size: usize) -> Result<Array> {
        let part = mel.index((seek as i32)..((seek + size) as i32));
        let pad = (N_FRAMES - size) as i32;
        let part = if pad > 0 { ops::pad(&part, &[(0, pad), (0, 0)], None, None)? } else { part };
        Ok(part.reshape(&[1, N_FRAMES as i32, -1])?)
    }

    fn decode_with_fallback(&self, mel: &Array, prompt: &[i32], sot: &[i32]) -> Result<Decoded> {
        // mlx-whisper re-encodes the audio for every temperature; once is enough.
        let audio = self.model.encode(mel)?;
        let mut last = None;
        for t in TEMPERATURES {
            let r = self.decoder.run(&audio, prompt, sot, t)?;
            let failed = r.compression_ratio > COMPRESSION_RATIO_THRESHOLD
                || r.avg_logprob < LOGPROB_THRESHOLD;
            let done = !failed || r.no_speech_prob > NO_SPEECH_THRESHOLD;
            last = Some(r);
            if done {
                break;
            }
        }
        Ok(last.expect("at least one temperature"))
    }

    fn clip(
        &self,
        mel: &Array,
        (start, end): (f64, f64),
        language: &str,
        condition: bool,
        initial_prompt: Option<&str>,
        report: &mut dyn FnMut(f64, &str) -> Result<()>,
    ) -> Result<(String, Vec<Segment>)> {
        let tk = self.tokenizer;
        let content = mel.dim(0) as usize - N_FRAMES;
        let mut seek = (start * FRAMES_PER_SECOND).round_ties_even() as usize;
        let clip_end = content.min((end * FRAMES_PER_SECOND).round_ties_even() as usize);
        let sot = [tk.sot, tk.language_token(language)?, tk.transcribe];
        let mut all_tokens = match initial_prompt {
            Some(p) => tk.encode(&format!(" {}", p.trim()))?,
            None => Vec::new(),
        };
        let prompt_len = all_tokens.len();
        let mut prompt_since = 0;
        let mut segments = Vec::new();

        while seek < clip_end {
            let offset = seconds(seek);
            let size = N_FRAMES.min(clip_end - seek);
            let window = self.window(mel, seek, size)?;
            let r = self.decode_with_fallback(&window, &all_tokens[prompt_since..], &sot)?;
            if r.no_speech_prob > NO_SPEECH_THRESHOLD && r.avg_logprob <= LOGPROB_THRESHOLD {
                seek += size;
                report(seconds(seek), "")?;
                continue;
            }

            let stamp = |t: i32| (t - tk.timestamp_begin) as f64 * 0.02;
            let is_stamp = |t: &i32| *t >= tk.timestamp_begin;
            let window_seek = seek;
            let segment = |start: f64, end: f64, tokens: &[i32]| {
                let text = tk.decode(tokens);
                // Instantaneous or empty segments are kept but cleared.
                let clear = start == end || text.trim().is_empty();
                Segment {
                    seek: window_seek,
                    start,
                    end,
                    text: if clear { String::new() } else { text },
                    tokens: if clear { Vec::new() } else { tokens.to_vec() },
                    temperature: r.temperature,
                    avg_logprob: r.avg_logprob,
                    no_speech_prob: r.no_speech_prob,
                    compression_ratio: r.compression_ratio,
                }
            };

            let tokens = &r.tokens;
            let n = tokens.len();
            let single_ending = n >= 2 && !is_stamp(&tokens[n - 2]) && is_stamp(&tokens[n - 1]);
            let mut cuts: Vec<usize> =
                (1..n).filter(|&i| is_stamp(&tokens[i - 1]) && is_stamp(&tokens[i])).collect();
            let first_new = segments.len();
            if cuts.is_empty() {
                let duration = match tokens.iter().rfind(|t| is_stamp(t)) {
                    Some(&t) if t != tk.timestamp_begin => stamp(t),
                    _ => seconds(size),
                };
                segments.push(segment(offset, offset + duration, tokens));
                seek += size;
            } else {
                if single_ending {
                    cuts.push(n);
                }
                let mut from = 0;
                for cut in cuts {
                    let part = &tokens[from..cut];
                    let (a, b) = (stamp(part[0]), stamp(part[part.len() - 1]));
                    segments.push(segment(offset + a, offset + b, part));
                    from = cut;
                }
                seek += if single_ending {
                    size
                } else {
                    // Continue at the last complete timestamp (2 mel frames per step).
                    (tokens[from - 1] - tk.timestamp_begin) as usize * 2
                };
            }
            let mut heard = String::new();
            for s in &segments[first_new..] {
                all_tokens.extend(&s.tokens);
                heard.push_str(&s.text);
            }
            report(seconds(seek.min(clip_end)), heard.trim())?;
            if !condition || r.temperature > 0.5 {
                prompt_since = all_tokens.len();
            }
        }
        Ok((tk.decode(&all_tokens[prompt_len..]), segments))
    }

    fn attempt(
        &self,
        mel: &Array,
        duration: f64,
        language: &str,
        condition: bool,
        report: Report,
    ) -> Result<Option<(String, Vec<Segment>)>> {
        let mut report = |until: f64, text: &str| {
            if report(Progress { until, duration, text }) { Ok(()) } else { Err(Cancelled.into()) }
        };
        let mut segments: Vec<Segment> = Vec::new();
        let mut texts: Vec<String> = Vec::new();
        let mut start = 0.0;
        while start < duration {
            let end = duration.min(start + CHUNK_SECS);
            let prompt = prompt_tail(&segments);
            let (text, new) = self.clip(
                mel,
                (start, end),
                language,
                condition,
                prompt.as_deref(),
                &mut report,
            )?;
            segments.extend(new);
            if !text.trim().is_empty() {
                texts.push(text.trim().to_owned());
            }
            if has_repeat_loop(&segments) {
                return Ok(None);
            }
            start = end;
        }
        Ok(Some((texts.join(" "), segments)))
    }

    /// `duration`: length of the recording in seconds.
    pub fn run(
        &self,
        mel: &Array,
        duration: f64,
        language: Option<&str>,
        report: Report,
    ) -> Result<Transcript> {
        let language = match language {
            Some(l) => l.to_owned(),
            None => self.decoder.detect_language(&self.window(mel, 0, N_FRAMES)?)?.to_owned(),
        };
        for (i, condition) in [true, false].into_iter().enumerate() {
            if let Some((text, segments)) = self.attempt(mel, duration, &language, condition, report)? {
                return Ok(Transcript { text, language, segments, attempts: i + 1 });
            }
        }
        Err(RepeatLoop.into())
    }
}

fn prompt_tail(segments: &[Segment]) -> Option<String> {
    let text = segments.iter().map(|s| s.text.trim()).collect::<Vec<_>>().join(" ");
    let text = text.trim();
    let skip = text.chars().count().saturating_sub(PROMPT_CHARS);
    let tail: String = text.chars().skip(skip).collect();
    let tail = if skip > 0 { tail.trim_start().to_owned() } else { tail };
    (!tail.is_empty()).then_some(tail)
}

fn has_repeat_loop(segments: &[Segment]) -> bool {
    let normalize =
        |s: &Segment| s.text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let (mut run, mut previous) = (0, String::new());
    let (mut total, mut counts) = (0usize, HashMap::<String, usize>::new());
    for line in segments.iter().map(normalize) {
        if line.is_empty() {
            (run, previous) = (0, line);
            continue;
        }
        run = if line == previous { run + 1 } else { 1 };
        if run >= LOOP_MAX_CONSECUTIVE {
            return true;
        }
        total += 1;
        *counts.entry(line.clone()).or_default() += 1;
        previous = line;
    }
    let top = counts.into_values().max().unwrap_or(0);
    total >= LOOP_MODE_MIN_SEGMENTS
        && top >= LOOP_MAX_CONSECUTIVE
        && top as f64 / total as f64 >= LOOP_MODE_FRACTION
}
