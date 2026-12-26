//! Reads recordings with the ffmpeg that the person has installed. None comes with this program.

use std::ffi::OsString;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::{Error, Result};

/// ffmpeg converts to this, whatever the recording has.
const RATE: u32 = 32_000;

/// Passes mono samples and their rate to `sink`, piece by piece.
pub fn decode(path: &Path, sink: &mut dyn FnMut(&[f32], u32) -> Result<()>) -> Result<()> {
    let mut input = OsString::from("file:"); // nothing in the name can mean another protocol
    input.push(path);
    let started = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(input)
        .args(["-map", "0:a:0", "-ac", "1", "-ar", &RATE.to_string(), "-f", "f32le", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut ffmpeg = started.map_err(|e| match e.kind() {
        ErrorKind::NotFound => Error::Unreadable("ffmpeg is not installed".into()),
        _ => Error::Unreadable(format!("ffmpeg: {e}")),
    })?;
    let mut out = ffmpeg.stdout.take().expect("is piped");
    let mut any = false;
    let mut pass = || -> Result<()> {
        let mut bytes = Vec::new();
        loop {
            bytes.clear();
            let n = out.by_ref().take(1 << 16).read_to_end(&mut bytes);
            if n.map_err(|e| Error::Audio(e.to_string()))? == 0 {
                return Ok(());
            }
            let samples: Vec<f32> =
                bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
            any = true;
            sink(&samples, RATE)?;
        }
    };
    let passed = pass();
    if passed.is_err() {
        let _ = ffmpeg.kill();
    }
    let status = ffmpeg.wait().map_err(|e| Error::Audio(e.to_string()))?;
    passed?;
    match (any, status.success()) {
        (true, true) => Ok(()),
        (true, false) => Err(Error::Audio("ffmpeg stopped within the recording".into())),
        (false, _) => Err(Error::Unreadable("ffmpeg cannot read it".into())),
    }
}
