//! Whisper on the GPU of Apple Silicon.

use std::path::Path;

use batch_stt_mlx as mlx;
use serde_json::Value;

use crate::{Engine, Error, Progress, Result};

pub struct Mlx(mlx::Whisper);

fn error(e: anyhow::Error) -> Error {
    if e.is::<mlx::Cancelled>() {
        Error::Cancelled
    } else if e.is::<mlx::RepeatLoop>() {
        Error::Loop
    } else {
        Error::Other(format!("{e:#}"))
    }
}

impl Mlx {
    pub fn load(model: &Path, resources: Option<&Path>) -> Result<Self> {
        // During development the file is not there, and MLX uses the one from its own build.
        let kernels = resources.map(|r| r.join("mlx.metallib")).filter(|p| p.is_file());
        if let Some(file) = kernels {
            mlx::set_kernels(&file).map_err(error)?;
        }
        mlx::Whisper::load(model).map(Self).map_err(error)
    }
}

impl Drop for Mlx {
    fn drop(&mut self) {
        let _ = mlx::release_memory();
    }
}

impl Engine for Mlx {
    fn transcribe(
        &self,
        samples: &[f32],
        language: Option<&str>,
        report: &mut dyn FnMut(Progress) -> bool,
    ) -> Result<Value> {
        let mut report = |p: mlx::Progress| report(Progress { done: p.until / p.duration, text: p.text });
        let transcript = self.0.transcribe(samples, language, &mut report).map_err(error)?;
        let _ = mlx::release_memory();
        Ok(transcript.to_json())
    }
}
