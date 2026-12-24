//! Whisper on Apple MLX, ported from mlx-whisper, with batch-stt's chunks and loop detection.

mod decode;
mod mel;
mod model;
mod npz;
mod tokenizer;
mod transcribe;

use std::path::Path;

use anyhow::Result;

pub use mel::SAMPLE_RATE;
pub use transcribe::{Cancelled, Progress, RepeatLoop, Transcript};

/// A loaded model. MLX ties it to the thread that loaded it.
pub struct Whisper {
    model: model::Whisper,
    tokenizer: tokenizer::Tokenizer,
}

impl Whisper {
    /// Loads an mlx-community model folder.
    pub fn load(dir: &Path) -> Result<Self> {
        let model = model::Whisper::load(dir)?;
        let tokenizer = tokenizer::Tokenizer::new(model.num_languages())?;
        Ok(Self { model, tokenizer })
    }

    /// `samples`: mono at [`SAMPLE_RATE`]. `language`: a code such as "de"; detected from the first
    /// 30 seconds if missing. `report` hears of every finished window and returns false to stop.
    ///
    /// Fails with [`Cancelled`] or [`RepeatLoop`] where these are the reason.
    pub fn transcribe(
        &self,
        samples: &[f32],
        language: Option<&str>,
        report: &mut dyn FnMut(Progress) -> bool,
    ) -> Result<Transcript> {
        let duration = samples.len() as f64 / SAMPLE_RATE as f64;
        let mel = mel::log_mel_spectrogram(samples, self.model.dims.n_mels)?;
        let transcriber = transcribe::Transcriber::new(&self.model, &self.tokenizer)?;
        transcriber.run(&mel, duration, language, report)
    }
}

/// Where MLX finds `mlx.metallib`. Without this it looks beside the program and where it was built.
/// Must come before the first use of MLX.
pub fn set_kernels(file: &Path) -> Result<()> {
    Ok(mlx_rs::metal::set_metallib_path(file.to_string_lossy())?)
}

/// Gives memory back to the system that MLX keeps for the next run.
pub fn release_memory() -> Result<()> {
    Ok(mlx_rs::memory::clear_cache()?)
}

/// The most memory MLX has used so far, in bytes.
pub fn peak_memory() -> Result<usize> {
    Ok(mlx_rs::memory::peak_memory()?)
}
