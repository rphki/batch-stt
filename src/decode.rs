//! Greedy/sampled decoding of one 30-second window, ported from mlx-whisper `decoding.py`.

use std::io::Write;

use anyhow::Result;
use mlx_rs::{
    Array, Dtype, ops,
    ops::indexing::{IndexOp, argmax_axis},
    random, transforms,
};

use crate::{
    model::{Cache, Whisper},
    tokenizer::{LANGUAGES, Tokenizer},
};

/// First timestamp may be at most 1.0 s (in 0.02 s steps).
const MAX_INITIAL_TIMESTAMP: i32 = 50;

pub struct Decoded {
    pub tokens: Vec<i32>,
    pub avg_logprob: f32,
    pub no_speech_prob: f32,
    pub temperature: f32,
    pub compression_ratio: f32,
}

pub struct Decoder<'a> {
    model: &'a Whisper,
    tokenizer: &'a Tokenizer,
    suppress: Array,
    suppress_first: Array,
}

pub fn compression_ratio(text: &str) -> Result<f32> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(text.as_bytes())?;
    Ok(text.len() as f32 / z.finish()?.len() as f32)
}

impl<'a> Decoder<'a> {
    pub fn new(model: &'a Whisper, tokenizer: &'a Tokenizer) -> Result<Self> {
        let n_vocab = model.dims.n_vocab;
        let mut mask = vec![0f32; n_vocab];
        for t in tokenizer.suppressed()? {
            mask[t as usize] = f32::NEG_INFINITY;
        }
        let suppress = Array::from_slice(&mask, &[1, n_vocab as i32]);
        // A window must not start with a blank or end immediately.
        for t in tokenizer.encode(" ")?.into_iter().chain([tokenizer.eot]) {
            mask[t as usize] = f32::NEG_INFINITY;
        }
        let suppress_first = Array::from_slice(&mask, &[1, n_vocab as i32]);
        Ok(Self { model, tokenizer, suppress, suppress_first })
    }

    pub fn detect_language(&self, mel: &Array) -> Result<&'static str> {
        let audio = self.model.encode(mel)?;
        let sot = Array::from_slice(&[self.tokenizer.sot], &[1, 1]);
        let logits = self.model.decode(&sot, &audio, &mut Cache::default())?;
        let first = self.tokenizer.sot + 1;
        let logits = logits.index((0, 0, first..first + self.model.num_languages() as i32));
        Ok(LANGUAGES[argmax_axis(&logits, 0, None)?.item_exact::<u32>() as usize])
    }

    /// Timestamp rules that depend on the tokens sampled so far.
    fn timestamp_mask(&self, sampled: &[i32]) -> Array {
        const NO: f32 = f32::NEG_INFINITY;
        let t = self.tokenizer;
        let begin = t.timestamp_begin as usize;
        let mut mask = vec![0f32; self.model.dims.n_vocab];
        mask[t.no_timestamps as usize] = NO;
        if let Some(&last) = sampled.last() {
            // Timestamps come in pairs, except directly before the end.
            if last >= t.timestamp_begin {
                let pair = sampled.len() < 2 || sampled[sampled.len() - 2] >= t.timestamp_begin;
                if pair {
                    mask[begin..].fill(NO);
                } else {
                    mask[..t.eot as usize].fill(NO);
                }
            }
            // mlx-whisper 0.4.3 also means to forbid decreasing timestamps, but slices with a
            // position instead of a token there, so the rule never applies. Kept identical.
        } else {
            mask[..begin].fill(NO);
            mask[begin + MAX_INITIAL_TIMESTAMP as usize + 1..].fill(NO);
        }
        Array::from_slice(&mask, &[1, mask.len() as i32])
    }

    /// Picks the next token from `[1, n_vocab]` logits; returns (token, its log-probability).
    fn sample(&self, logits: &Array, sampled: &[i32], temperature: f32) -> Result<(Array, Array)> {
        let begin = self.tokenizer.timestamp_begin;
        let base = if sampled.is_empty() { &self.suppress_first } else { &self.suppress };
        let logits = logits.add(base)?;

        // If timestamps together are likelier than any text token, force a timestamp.
        let logprobs = logits.subtract(logits.logsumexp_axis(-1, true)?)?;
        let stamps = logprobs.index((.., begin..)).logsumexp_axis(-1, true)?;
        let text = logprobs.index((.., ..begin)).max_axis(-1, true)?;
        let logits = logits.add(self.timestamp_mask(sampled))?;
        let blocked = ops::select(
            &stamps.gt(&text)?,
            Array::from_f32(f32::NEG_INFINITY),
            logits.index((.., ..begin)),
        )?;
        let logits = ops::concatenate(&[blocked, logits.index((.., begin..))], -1)?;

        let next = if temperature == 0.0 {
            argmax_axis(&logits, -1, None)?
        } else {
            random::categorical(&logits.divide(Array::from_f32(temperature))?, None, None, None)?
        };
        let logprobs = logits.subtract(logits.logsumexp_axis(-1, true)?)?;
        let logprob = logprobs.index(0).take_axis(&next, 0)?;
        Ok((next.as_dtype(Dtype::Int32)?, logprob))
    }

    /// `audio`: encoder output; `prompt`: previous text tokens; `sot`: start sequence.
    pub fn run(
        &self,
        audio: &Array,
        prompt: &[i32],
        sot: &[i32],
        temperature: f32,
    ) -> Result<Decoded> {
        let n_ctx = self.model.dims.n_text_ctx;
        let mut initial = Vec::new();
        if !prompt.is_empty() {
            initial.push(self.tokenizer.sot_prev);
            initial.extend(&prompt[prompt.len().saturating_sub(n_ctx / 2 - 1)..]);
        }
        let sot_index = initial.len() as i32;
        initial.extend(sot);

        let mut cache = Cache::default();
        let input = Array::from_slice(&initial, &[1, initial.len() as i32]);
        let logits = self.model.decode(&input, audio, &mut cache)?;
        let no_speech = ops::softmax_axis(logits.index((.., sot_index)), -1, None)?
            .index((0, self.tokenizer.no_speech));
        let mut sampled: Vec<i32> = Vec::new();
        let (mut next, mut sum) = self.sample(&logits.index((.., -1)), &sampled, temperature)?;
        transforms::async_eval([&next, &sum, &no_speech])?;

        for _ in 1..n_ctx / 2 {
            if initial.len() + sampled.len() + 1 > n_ctx {
                break;
            }
            // Build the next step while the GPU still computes the current one.
            let logits = self.model.decode(&next.reshape(&[1, 1])?, audio, &mut cache)?;
            let token = next.item_exact::<i32>();
            if token == self.tokenizer.eot {
                break;
            }
            sampled.push(token);
            let (n, logprob) = self.sample(&logits.index((.., -1)), &sampled, temperature)?;
            sum = sum.add(logprob)?;
            next = n;
            transforms::async_eval([&next, &sum])?;
        }
        // Loop ended by length: the last sampled token is still pending.
        let last = next.item_exact::<i32>();
        if last != self.tokenizer.eot {
            sampled.push(last);
        }

        let text = self.tokenizer.decode(&sampled);
        Ok(Decoded {
            avg_logprob: sum.item_exact::<f32>() / (sampled.len() + 1) as f32,
            no_speech_prob: no_speech.item_exact::<f32>(),
            temperature,
            compression_ratio: compression_ratio(text.trim())?,
            tokens: sampled,
        })
    }
}
