//! Turns recordings into text.
//!
//! Each platform has its own [`Engine`]: MLX on Macs with Apple Silicon, whisper.cpp elsewhere.

#[cfg(any(feature = "cpp", not(all(target_os = "macos", target_arch = "aarch64"))))]
mod cpp;
pub mod hardware;
#[cfg(all(target_os = "macos", target_arch = "aarch64", not(feature = "cpp")))]
mod mlx;
pub mod models;
#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
mod vulkan;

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

    /// The graphics card it works on, if it had the choice and is not on the processor.
    fn graphics(&self) -> Option<&str> {
        None
    }
}

/// Loads a model that is on this computer. The engine has to stay on the thread that loaded it.
/// `resources`: the folder with the files that come with the program. `graphics`: use the graphics
/// card if there is one that works, else the processor. Macs have no choice.
#[cfg(all(target_os = "macos", target_arch = "aarch64", not(feature = "cpp")))]
pub fn load(model: &Model, resources: Option<&Path>, _graphics: bool) -> Result<Box<dyn Engine>> {
    Ok(Box::new(mlx::Mlx::load(&model.dir().ok_or(Error::NoModel)?, resources)?))
}

#[cfg(any(feature = "cpp", not(all(target_os = "macos", target_arch = "aarch64"))))]
pub fn load(model: &Model, _: Option<&Path>, graphics: bool) -> Result<Box<dyn Engine>> {
    Ok(Box::new(cpp::Cpp::load(&model.weights().ok_or(Error::NoModel)?, graphics)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Loads models from the internet: `cargo test --release -p batch-stt-whisper -- --ignored --nocapture`.
    /// With other names in `MODELS`, such as "small large", it tells what they cost compared to the trial.
    #[test]
    #[ignore]
    fn turns_the_trial_recording_into_text() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src-tauri/trial/kafka.mp3");
        let samples = batch_stt_archive::audio::speech(&file).unwrap();
        let names = std::env::var("MODELS").unwrap_or_default();
        for model in std::iter::once(&models::TRIAL).chain(names.split_whitespace().map(|n| models::find(n).unwrap())) {
            if model.dir().is_none() {
                model.fetch(&mut |_| true).unwrap();
            }
            // GRAPHICS=1 insists on a graphics card.
            let graphics = std::env::var_os("GRAPHICS").is_some();
            let engine = load(model, None, graphics).unwrap();
            println!("{:?}", engine.graphics());
            assert_eq!(engine.graphics().is_some(), graphics);
            for _ in 0..2 {
                let start = std::time::Instant::now();
                let mut last = 0.0;
                let result = engine.transcribe(&samples, Some("de"), &mut |p| { last = p.done; true }).unwrap();
                println!("{}: {:.2} s, {last}", model.id, start.elapsed().as_secs_f64());
                let text: String = result["segments"].as_array().unwrap().iter().map(|s| s["text"].as_str().unwrap()).collect();
                println!("{text}");
                assert!(text.to_lowercase().contains("zimmer") && last > 0.9);
            }
            let stopped = engine.transcribe(&samples, None, &mut |_| false);
            assert!(matches!(stopped, Err(Error::Cancelled)));
        }
    }
}
