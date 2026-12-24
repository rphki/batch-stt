//! Turns recordings into text.
//!
//! Each platform has its own [`Engine`]: MLX on Macs with Apple Silicon. Others, such as
//! whisper.cpp, only need an implementation of that trait and an entry in [`load`].

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod mlx;
pub mod models;

use std::path::Path;

use serde_json::Value;

pub use models::Model;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cancelled")]
    Cancelled,
    /// Whisper repeats itself in every attempt.
    #[error("repeat loop")]
    Loop,
    #[error("the model is not on this computer")]
    NoModel,
    #[error("download: {0}")]
    Download(String),
    #[error("there is no engine for this computer")]
    Unsupported,
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// What one more stretch of the recording has brought.
pub struct Progress<'a> {
    /// From 0 to 1. Starts again if Whisper has to try a second time.
    pub done: f64,
    pub text: &'a str,
}

pub trait Engine {
    /// `samples`: mono, 16 kHz. `language`: a code such as "de", or `None` to detect it.
    /// `report` returns false to stop. The result has the form of Whisper's JSON files.
    fn transcribe(
        &self,
        samples: &[f32],
        language: Option<&str>,
        report: &mut dyn FnMut(Progress) -> bool,
    ) -> Result<Value>;
}

pub const SUPPORTED: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));

/// Loads a model that is on this computer. The engine has to stay on the thread that loaded it.
/// `resources`: the folder with the files that come with the program.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub fn load(model: &Model, resources: Option<&Path>) -> Result<Box<dyn Engine>> {
    Ok(Box::new(mlx::Mlx::load(&model.dir().ok_or(Error::NoModel)?, resources)?))
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
pub fn load(_: &Model, _: Option<&Path>) -> Result<Box<dyn Engine>> {
    Err(Error::Unsupported)
}
