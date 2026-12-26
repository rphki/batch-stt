//! Decodes recordings: for Whisper, for the waveform and for formats the web view cannot play.
//!
//! Symphonia reads the free formats. The operating system reads the rest, above all AAC.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

use rubato::audioadapter_buffers::owned::InterleavedOwned;
use rubato::{Fft, FixedSync, Resampler, WindowFunction};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as DecodeError;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType, probe::Hint};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::{Error, Result, io};

/// Speech needs no more; halves the size of converted 44.1 and 48 kHz recordings.
const ENOUGH_RATE: u32 = 32_000;

/// What Whisper expects.
pub const SPEECH_RATE: usize = 16_000;

fn audio(e: impl std::fmt::Display) -> Error {
    Error::Audio(e.to_string())
}

/// Averages interleaved channels.
pub(crate) fn mix(samples: &[f32], channels: usize, mono: &mut Vec<f32>) {
    mono.clear();
    mono.extend(
        samples
            .chunks_exact(channels)
            .map(|f| f.iter().sum::<f32>() / channels as f32),
    );
}

/// Passes mono samples and their rate to `sink`, piece by piece.
fn decode(path: &Path, mut sink: impl FnMut(&[f32], u32) -> Result<()>) -> Result<()> {
    match Known::open(path) {
        Ok(known) => known.decode(sink),
        Err(Error::Unreadable(_)) => crate::system::decode(path, &mut sink),
        Err(e) => Err(e),
    }
}

/// A recording in a format that Symphonia reads.
struct Known {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
}

impl Known {
    fn open(path: &Path) -> Result<Self> {
        let unreadable = |e: &dyn std::fmt::Display| Error::Unreadable(e.to_string());
        let file = File::open(path).map_err(io(path))?;
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(&ext.to_lowercase());
        }
        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                MediaSourceStream::new(Box::new(file), Default::default()),
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| unreadable(&e))?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| unreadable(&"no audio track"))?;
        let params = track.codec_params.as_ref().and_then(|p| p.audio());
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(
                params.ok_or_else(|| unreadable(&"unknown codec"))?,
                &AudioDecoderOptions::default(),
            )
            .map_err(|e| unreadable(&e))?;
        Ok(Self { track: track.id, decoder, format })
    }

    fn decode(mut self, mut sink: impl FnMut(&[f32], u32) -> Result<()>) -> Result<()> {
        let (mut samples, mut mono) = (Vec::<f32>::new(), Vec::<f32>::new());
        let mut any = false;
        while let Some(packet) = self.format.next_packet().map_err(audio)? {
            if packet.track_id != self.track {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(decoded) => decoded,
                Err(DecodeError::DecodeError(_)) => continue, // skip damaged packets
                Err(e) => return Err(audio(e)),
            };
            let channels = decoded.num_planes();
            if channels == 0 {
                continue;
            }
            let rate = decoded.spec().rate();
            decoded.copy_to_vec_interleaved(&mut samples);
            mix(&samples, channels, &mut mono);
            any = true;
            sink(&mono, rate)?;
        }
        if any { Ok(()) } else { Err(audio("no audio")) }
    }
}

/// The whole recording as Whisper wants it: mono, 16 kHz, from -1 to 1.
pub fn speech(path: &Path) -> Result<Vec<f32>> {
    let (mut all, mut all_rate) = (Vec::new(), None);
    decode(path, |mono, rate| {
        if *all_rate.get_or_insert(rate) != rate {
            return Err(audio("the sample rate changes within the recording"));
        }
        all.extend_from_slice(mono);
        Ok(())
    })?;
    let rate = all_rate.unwrap_or_default() as usize;
    let mut samples = if rate == SPEECH_RATE { all } else { resample(all, rate)? };
    // The Python program gets 16-bit samples from ffmpeg; round the same way.
    for s in &mut samples {
        *s = (*s * 32768.0).round_ties_even().clamp(-32768.0, 32767.0) / 32768.0;
    }
    Ok(samples)
}

fn resample(samples: Vec<f32>, rate: usize) -> Result<Vec<f32>> {
    let len = samples.len();
    let input = InterleavedOwned::new_from(samples, 1, len).map_err(audio)?;
    let window = WindowFunction::BlackmanHarris2;
    let mut resampler =
        Fft::<f32>::new_custom(rate, SPEECH_RATE, 4096, 1, 1, window, FixedSync::Both).map_err(audio)?;
    let output = resampler.process_all(&input, len, None).map_err(audio)?;
    Ok(output.take_data())
}

/// Loudness over the whole recording in `count` steps, from 0 to 100.
pub fn peaks(path: &Path, count: usize) -> Result<Vec<u8>> {
    // The length is unknown until the end: collect short blocks first.
    let (mut blocks, mut max, mut filled) = (Vec::<f32>::new(), 0f32, 0u32);
    decode(path, |mono, rate| {
        for s in mono {
            max = max.max(s.abs());
            filled += 1;
            if filled >= rate / 20 {
                blocks.push(max);
                (max, filled) = (0.0, 0);
            }
        }
        Ok(())
    })?;
    if filled > 0 {
        blocks.push(max);
    }
    let loudest = blocks.iter().copied().fold(1e-6, f32::max);
    Ok((0..count)
        .map(|i| {
            let from = i * blocks.len() / count;
            let to = ((i + 1) * blocks.len() / count).clamp(from + 1, blocks.len().max(from + 1));
            let peak = blocks.get(from..to).unwrap_or_default();
            (peak.iter().copied().fold(0.0, f32::max) / loudest * 100.0) as u8
        })
        .collect())
}

/// Converts to 16-bit mono WAV, which every web view plays.
pub fn to_wav(from: &Path, to: &Path) -> Result<()> {
    let dir = to.parent().unwrap_or(Path::new("."));
    let tmp = tempfile::NamedTempFile::new_in(dir).map_err(io(to))?;
    let mut out = BufWriter::new(tmp);
    out.write_all(&[0; 44]).map_err(io(to))?;
    let (mut out_rate, mut len) = (0u32, 0u32);
    let mut held: Option<f32> = None;
    decode(from, |mono, rate| {
        let halve = rate > ENOUGH_RATE;
        out_rate = if halve { rate / 2 } else { rate };
        let mut put = |s: f32| {
            len = len.saturating_add(2);
            out.write_all(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
                .map_err(io(to))
        };
        for &s in mono {
            match held.take() {
                _ if !halve => put(s)?,
                Some(first) => put((first + s) / 2.0)?,
                None => held = Some(s),
            }
        }
        Ok(())
    })?;

    let mut header = Vec::with_capacity(44);
    header.extend(b"RIFF");
    header.extend(len.saturating_add(36).to_le_bytes());
    header.extend(b"WAVEfmt ");
    header.extend(16u32.to_le_bytes());
    header.extend(1u16.to_le_bytes()); // PCM
    header.extend(1u16.to_le_bytes()); // mono
    header.extend(out_rate.to_le_bytes());
    header.extend((out_rate * 2).to_le_bytes());
    header.extend(2u16.to_le_bytes());
    header.extend(16u16.to_le_bytes());
    header.extend(b"data");
    header.extend(len.to_le_bytes());
    out.seek(SeekFrom::Start(0)).map_err(io(to))?;
    out.write_all(&header).map_err(io(to))?;
    let tmp = out.into_inner().map_err(|e| io(to)(e.into_error()))?;
    tmp.persist(to).map_err(|e| io(to)(e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One second of silence, then one second of a 440 Hz tone, 44.1 kHz stereo.
    fn tone(path: &Path) {
        let mut data = Vec::new();
        for i in 0..88_200u32 {
            let t = f64::from(i) / 44_100.0;
            let s = if t < 1.0 { 0.0 } else { (t * 440.0 * std::f64::consts::TAU).sin() * 0.5 };
            for _ in 0..2 {
                data.extend(((s * 32767.0) as i16).to_le_bytes());
            }
        }
        let mut f = Vec::new();
        f.extend(b"RIFF");
        f.extend((36 + data.len() as u32).to_le_bytes());
        f.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
        f.extend(44_100u32.to_le_bytes());
        f.extend((44_100u32 * 4).to_le_bytes());
        f.extend(b"\x04\0\x10\0data");
        f.extend((data.len() as u32).to_le_bytes());
        f.extend(data);
        std::fs::write(path, f).unwrap();
    }

    #[test]
    fn peaks_follow_the_sound() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        tone(&path);
        let p = peaks(&path, 10).unwrap();
        assert_eq!(p.len(), 10);
        assert!(p[..5].iter().all(|v| *v == 0) && p[5..].iter().all(|v| *v > 95), "{p:?}");
        assert_eq!(peaks(&path, 500).unwrap().len(), 500);
    }

    #[test]
    fn converts_to_playable_wav() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a.wav"), dir.path().join("b.wav"));
        tone(&from);
        to_wav(&from, &to).unwrap();
        let bytes = std::fs::read(&to).unwrap();
        assert_eq!(bytes[24..28], 22_050u32.to_le_bytes());
        assert_eq!(bytes.len(), 44 + 88_200);
        assert_eq!(peaks(&to, 10).unwrap(), peaks(&from, 10).unwrap());
        assert!(to_wav(&dir.path().join("none.wav"), &to).is_err());
    }

    #[test]
    fn speech_is_16_khz_mono() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        tone(&path);
        let samples = speech(&path).unwrap();
        assert!(samples.len().abs_diff(32_000) < 10, "{}", samples.len());
        let loudest = |s: &[f32]| s.iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!(loudest(&samples[..15_000]) < 0.01);
        assert!((loudest(&samples[17_000..31_000]) - 0.5).abs() < 0.02);
    }

    #[test]
    fn an_unknown_format_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wma");
        std::fs::write(&path, [7; 5000]).unwrap();
        assert!(matches!(speech(&path), Err(Error::Unreadable(_))));
    }

    /// The same everywhere. On Linux it needs ffmpeg.
    #[test]
    fn the_system_reads_an_m4a_file() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tone.m4a");
        assert!(matches!(Known::open(&path), Err(Error::Unreadable(_))));
        let samples = speech(&path).unwrap();
        assert!(samples.len().abs_diff(16_000) < 2_000, "{}", samples.len());
        assert!(samples[4_000..12_000].iter().any(|s| s.abs() > 0.05));
    }

    /// AAC goes through the system, whatever the file is called.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_system_reads_aac() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        tone(&wav);
        for (kind, name) in [("m4af", "a.m4a"), ("mp4f", "a.mp4"), ("3gpp", "a.3ga"), ("adts", "a.aac")] {
            let path = dir.path().join(name);
            let made = std::process::Command::new("/usr/bin/afconvert")
                .args(["-f", kind, "-d", "aac"])
                .args([&wav, &path])
                .status()
                .unwrap();
            assert!(made.success());
            assert!(matches!(Known::open(&path), Err(Error::Unreadable(_))), "{name} was read here");
            assert!(speech(&path).unwrap().len().abs_diff(32_000) < 2_000, "{name}");
            let p = peaks(&path, 10).unwrap();
            assert!(p[0] < 5 && p[8] > 80, "{name}: {p:?}");
        }
    }
}
