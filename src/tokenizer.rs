//! Whisper's multilingual BPE tokenizer, ported from mlx-whisper `tokenizer.py`.

use std::collections::{BTreeSet, HashMap};

use anyhow::{Context, Result};
use base64::{Engine, prelude::BASE64_STANDARD};
use fancy_regex::Regex;

static VOCAB: &str = include_str!("../assets/multilingual.tiktoken");

/// In token order; the position is the offset from `<|startoftranscript|>`.
pub const LANGUAGES: [&str; 100] = [
    "en", "zh", "de", "es", "ru", "ko", "fr", "ja", "pt", "tr", "pl", "ca", "nl", "ar", "sv", "it",
    "id", "hi", "fi", "vi", "he", "uk", "el", "ms", "cs", "ro", "da", "hu", "ta", "no", "th", "ur",
    "hr", "bg", "lt", "la", "mi", "ml", "cy", "sk", "te", "fa", "lv", "bn", "sr", "az", "sl", "kn",
    "et", "mk", "br", "eu", "is", "hy", "ne", "mn", "bs", "kk", "sq", "sw", "gl", "mr", "pa", "si",
    "km", "sn", "yo", "so", "af", "oc", "ka", "be", "tg", "sd", "gu", "am", "yi", "lo", "uz", "fo",
    "ht", "ps", "tk", "nn", "mt", "sa", "lb", "my", "bo", "tl", "mg", "as", "tt", "haw", "ln", "ha",
    "ba", "jw", "su", "yue",
];

pub struct Tokenizer {
    ranks: HashMap<Vec<u8>, i32>,
    bytes: Vec<Vec<u8>>,
    pattern: Regex,
    pub eot: i32,
    pub sot: i32,
    pub translate: i32,
    pub transcribe: i32,
    pub sot_lm: i32,
    pub sot_prev: i32,
    pub no_speech: i32,
    pub no_timestamps: i32,
    pub timestamp_begin: i32,
}

impl Tokenizer {
    pub fn new(num_languages: usize) -> Result<Self> {
        let mut ranks = HashMap::new();
        let mut bytes = Vec::new();
        for line in VOCAB.lines().filter(|l| !l.is_empty()) {
            let (token, rank) = line.split_once(' ').context("bad vocabulary line")?;
            // The file spells the one empty token as a lone "=".
            let token = BASE64_STANDARD.decode(if token == "=" { "" } else { token })?;
            anyhow::ensure!(rank.parse::<usize>()? == bytes.len(), "vocabulary is not in order");
            ranks.insert(token.clone(), bytes.len() as i32);
            bytes.push(token);
        }
        let eot = bytes.len() as i32;
        let translate = eot + 2 + num_languages as i32;
        Ok(Self {
            ranks,
            bytes,
            pattern: Regex::new(
                r"'s|'t|'re|'ve|'m|'ll|'d| ?\p{L}+| ?\p{N}+| ?[^\s\p{L}\p{N}]+|\s+(?!\S)|\s+",
            )?,
            eot,
            sot: eot + 1,
            translate,
            transcribe: translate + 1,
            sot_lm: translate + 2,
            sot_prev: translate + 3,
            no_speech: translate + 4,
            no_timestamps: translate + 5,
            timestamp_begin: translate + 6,
        })
    }

    pub fn language_token(&self, code: &str) -> Result<i32> {
        let index = LANGUAGES
            .iter()
            .position(|l| *l == code)
            .with_context(|| format!("unknown language {code:?}"))?;
        let token = self.sot + 1 + index as i32;
        anyhow::ensure!(token < self.translate, "model does not support language {code:?}");
        Ok(token)
    }

    pub fn encode(&self, text: &str) -> Result<Vec<i32>> {
        let mut out = Vec::new();
        for piece in self.pattern.find_iter(text) {
            self.encode_piece(piece?.as_str().as_bytes(), &mut out);
        }
        Ok(out)
    }

    fn encode_piece(&self, piece: &[u8], out: &mut Vec<i32>) {
        // Boundaries of the current parts; repeatedly merge the lowest-ranked pair.
        let mut cuts: Vec<usize> = (0..=piece.len()).collect();
        loop {
            let best = (0..cuts.len().saturating_sub(2))
                .filter_map(|i| Some((*self.ranks.get(&piece[cuts[i]..cuts[i + 2]])?, i)))
                .min();
            match best {
                Some((_, i)) => cuts.remove(i + 1),
                None => break,
            };
        }
        out.extend(cuts.windows(2).map(|w| self.ranks[&piece[w[0]..w[1]]]));
    }

    /// Decodes text tokens; special and timestamp tokens are skipped.
    pub fn decode(&self, tokens: &[i32]) -> String {
        let bytes: Vec<u8> = tokens
            .iter()
            .filter(|&&t| t < self.eot)
            .flat_map(|&t| self.bytes[t as usize].iter().copied())
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn non_speech_tokens(&self) -> Result<BTreeSet<i32>> {
        const MISC: [&str; 7] = ["♩", "♪", "♫", "♬", "♭", "♮", "♯"];
        let symbols = "\" # ( ) * + / : ; < = > @ [ \\ ] ^ _ ` { | } ~ 「 」 『 』 \
            << >> <<< >>> -- --- -( -[ (' (\" (( )) ((( ))) [[ ]] {{ }} ♪♪ ♪♪♪";
        let mut out = BTreeSet::from([self.encode(" -")?[0], self.encode(" '")?[0]]);
        for symbol in symbols.split_whitespace().chain(MISC) {
            for text in [symbol.to_owned(), format!(" {symbol}")] {
                let tokens = self.encode(&text)?;
                if tokens.len() == 1 || MISC.contains(&symbol) {
                    out.insert(tokens[0]);
                }
            }
        }
        Ok(out)
    }

    /// Tokens that must never be sampled.
    pub fn suppressed(&self) -> Result<BTreeSet<i32>> {
        let mut out = self.non_speech_tokens()?;
        out.extend([
            self.transcribe,
            self.translate,
            self.sot,
            self.sot_prev,
            self.sot_lm,
            self.no_speech,
        ]);
        Ok(out)
    }
}
