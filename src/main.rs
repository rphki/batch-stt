//! PoC: transcribes one recording with Whisper on Apple MLX, without Python.

mod audio;
mod decode;
mod mel;
mod model;
mod npz;
mod tokenizer;
mod transcribe;

use std::{path::PathBuf, time::Instant};

use anyhow::{Context, Result};
use clap::Parser;
use serde_json::json;

#[derive(Parser)]
struct Args {
    /// Recording to transcribe
    audio: PathBuf,
    /// Model folder, or a Hugging Face name that is already in the local cache
    #[arg(long, default_value = "mlx-community/whisper-large-v3-mlx")]
    model: String,
    /// Language code; detected from the first 30 seconds if omitted
    #[arg(long)]
    language: Option<String>,
    /// Also write text, segments and timings to this JSON file
    #[arg(long)]
    json: Option<PathBuf>,
}

fn model_dir(model: &str) -> Result<PathBuf> {
    let local = PathBuf::from(model);
    if local.is_dir() {
        return Ok(local);
    }
    let hub = match (std::env::var_os("HF_HUB_CACHE"), std::env::var_os("HF_HOME")) {
        (Some(dir), _) => PathBuf::from(dir),
        (None, Some(home)) => PathBuf::from(home).join("hub"),
        (None, None) => PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?)
            .join(".cache/huggingface/hub"),
    };
    let repo = hub.join(format!("models--{}", model.replace('/', "--")));
    let revision = std::fs::read_to_string(repo.join("refs/main"))
        .with_context(|| format!("model {model} is not in {}", hub.display()))?;
    Ok(repo.join("snapshots").join(revision.trim()))
}

fn main() -> Result<()> {
    let args = Args::parse();
    let start = Instant::now();
    let model = model::Whisper::load(&model_dir(&args.model)?)?;
    let tokenizer = tokenizer::Tokenizer::new(model.num_languages())?;
    let transcriber = transcribe::Transcriber::new(&model, &tokenizer)?;
    let load_secs = start.elapsed().as_secs_f64();

    let start = Instant::now();
    let samples = audio::load(&args.audio)?;
    let duration = samples.len() as f64 / mel::SAMPLE_RATE as f64;
    let mel = mel::log_mel_spectrogram(&samples, model.dims.n_mels)?;
    let audio_secs = start.elapsed().as_secs_f64();

    let start = Instant::now();
    let result = transcriber.run(&mel, duration, args.language.as_deref())?;
    let whisper_secs = start.elapsed().as_secs_f64();

    println!("{}", result.text);
    let peak_gb = mlx_rs::memory::peak_memory()? as f64 / 1e9;
    eprintln!(
        "audio {duration:.1}s | load {load_secs:.2}s | decode+mel {audio_secs:.2}s | \
         whisper {whisper_secs:.2}s ({:.1}x realtime) | attempts {} | MLX peak {peak_gb:.2} GB",
        duration / whisper_secs,
        result.attempts,
    );
    if let Some(path) = args.json {
        let segments: Vec<_> =
            result.segments.iter().enumerate().map(|(i, s)| s.to_json(i)).collect();
        let out = json!({
            "text": result.text, "language": result.language, "segments": segments,
            "timings": {
                "audio_duration": duration, "load": load_secs,
                "audio": audio_secs, "whisper": whisper_secs, "peak_gb": peak_gb,
            },
        });
        std::fs::write(&path, serde_json::to_vec_pretty(&out)?)?;
    }
    Ok(())
}
