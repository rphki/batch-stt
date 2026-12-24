//! Reads any Symphonia-supported recording as 16 kHz mono samples.

use std::{fs::File, path::Path};

use anyhow::{Context, Result, bail, ensure};
use rubato::{Fft, FixedSync, Resampler, WindowFunction, audioadapter_buffers::owned::InterleavedOwned};
use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    errors::Error,
    formats::{FormatOptions, TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
};

use crate::mel::SAMPLE_RATE;

pub fn load(path: &Path) -> Result<Vec<f32>> {
    let (mono, rate) = decode_mono(path)?;
    let samples = if rate == SAMPLE_RATE { mono } else { resample(mono, rate)? };
    // mlx-whisper receives 16-bit samples from ffmpeg; round the same way.
    Ok(samples
        .into_iter()
        .map(|s| (s * 32768.0).round_ties_even().clamp(-32768.0, 32767.0) / 32768.0)
        .collect())
}

fn decode_mono(path: &Path) -> Result<(Vec<f32>, usize)> {
    let file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .context("unsupported audio container")?;
    let track = format.default_track(TrackType::Audio).context("no audio track")?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .context("no audio codec parameters")?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .context("unsupported audio codec")?;

    let mut mono = Vec::new();
    let mut rate = None;
    let mut buffer: Vec<f32> = Vec::new();
    let mut damaged = 0usize;
    while let Some(packet) = format.next_packet().context("cannot read audio packet")? {
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(Error::DecodeError(_)) => {
                damaged += 1;
                continue;
            }
            Err(e) => return Err(e).context("cannot decode audio"),
        };
        let packet_rate = decoded.spec().rate() as usize;
        ensure!(*rate.get_or_insert(packet_rate) == packet_rate, "sample rate changes mid-file");
        let channels = decoded.num_planes();
        if channels == 0 {
            continue;
        }
        decoded.copy_to_vec_interleaved(&mut buffer);
        let gain = 1.0 / channels as f32;
        mono.extend(buffer.chunks_exact(channels).map(|f| f.iter().sum::<f32>() * gain));
    }
    if damaged > 0 {
        eprintln!("warning: skipped {damaged} damaged audio packets");
    }
    match rate {
        Some(rate) if !mono.is_empty() => Ok((mono, rate)),
        _ => bail!("no audio in {}", path.display()),
    }
}

fn resample(samples: Vec<f32>, rate: usize) -> Result<Vec<f32>> {
    let len = samples.len();
    let input = InterleavedOwned::new_from(samples, 1, len)?;
    let mut resampler = Fft::<f32>::new_custom(
        rate,
        SAMPLE_RATE,
        4096,
        1,
        1,
        WindowFunction::BlackmanHarris2,
        FixedSync::Both,
    )?;
    Ok(resampler.process_all(&input, len, None)?.take_data())
}
