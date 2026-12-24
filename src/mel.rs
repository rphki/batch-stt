//! Log-mel spectrogram, ported from mlx-whisper `audio.py`.

use std::io::{Cursor, Read};

use anyhow::{Context, Result, ensure};
use mlx_rs::{Array, Dtype, fft::rfft, ops};

pub const SAMPLE_RATE: usize = 16_000;
pub const N_FFT: usize = 400;
pub const HOP_LENGTH: usize = 160;
pub const N_SAMPLES: usize = 30 * SAMPLE_RATE;
pub const N_FRAMES: usize = N_SAMPLES / HOP_LENGTH;

static MEL_FILTERS: &[u8] = include_bytes!("../assets/mel_filters.npz");

fn mel_filters(n_mels: usize) -> Result<Array> {
    let mut archive = zip::ZipArchive::new(Cursor::new(MEL_FILTERS))?;
    let mut entry = archive
        .by_name(&format!("mel_{n_mels}.npy"))
        .with_context(|| format!("no mel filters for n_mels={n_mels}"))?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes)?;
    crate::npz::parse_npy(&bytes)
}

/// Returns `[frames, n_mels]`, with 30 s of silence padded at the end.
pub fn log_mel_spectrogram(audio: &[f32], n_mels: usize) -> Result<Array> {
    let half = N_FFT / 2;
    ensure!(audio.len() > half, "recording is too short");

    // Reflect padding on the left; the right side reflects the padded silence.
    let mut x: Vec<f32> = Vec::with_capacity(audio.len() + N_SAMPLES + N_FFT);
    x.extend(audio[1..=half].iter().rev());
    x.extend_from_slice(audio);
    x.resize(x.len() + N_SAMPLES + half, 0.0);

    let frames = (x.len() - N_FFT + HOP_LENGTH) / HOP_LENGTH;
    let window: Vec<f32> = (0..N_FFT)
        .map(|i| {
            (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / N_FFT as f64).cos()) as f32
        })
        .collect();

    let x = Array::from_slice(&x, &[x.len() as i32]);
    let shape = [frames as i32, N_FFT as i32];
    let strides = [HOP_LENGTH as i64, 1i64];
    let x = ops::as_strided(&x, &shape[..], &strides[..], None)?;
    let window = Array::from_slice(&window, &[N_FFT as i32]);
    let freqs = rfft(x.multiply(&window)?, None, None)?;

    use mlx_rs::ops::indexing::IndexOp;
    let magnitudes = freqs.index(..(frames as i32 - 1)).abs()?.square()?;
    let mel = magnitudes.matmul(mel_filters(n_mels)?.t())?;

    let f = Array::from_f32;
    let log = ops::maximum(&mel, f(1e-10))?.log10()?;
    let log = ops::maximum(&log, log.max(None)?.subtract(f(8.0))?)?;
    let log = log.add(f(4.0))?.divide(f(4.0))?;
    debug_assert_eq!(log.dtype(), Dtype::Float32);
    log.eval()?;
    Ok(log)
}
