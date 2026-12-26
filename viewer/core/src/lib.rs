//! Folders of recordings with their Whisper transcripts.
//!
//! For `interview.m4a` the archive holds, next to the audio:
//! - `interview.json`: the Whisper result, written only by a (new) transcription
//! - `interview.txt`: the plain text, rewritten only on request
//! - `interview.edits.json`: corrections and marks, see [`edits`]
//! - `interview.ai.json`: texts from a language model, see [`ai`]

pub mod ai;
pub mod audio;
pub mod edits;
pub mod library;
#[cfg_attr(target_os = "macos", path = "system/macos.rs")]
#[cfg_attr(windows, path = "system/windows.rs")]
#[cfg_attr(not(any(target_os = "macos", windows)), path = "system/linux.rs")]
mod system;
pub mod transcript;

use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: {message}")]
    Format { path: PathBuf, message: String },
    #[error("unknown recording: {0}")]
    UnknownItem(String),
    #[error("audio: {0}")]
    Audio(String),
    /// Neither this program nor the operating system knows the sound format.
    #[error("unknown sound format: {0}")]
    Unreadable(String),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Replaces a file in one step, so a crash never leaves half a file behind.
pub(crate) fn write_atomic(path: &Path, content: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut tmp = tempfile::Builder::new()
        .prefix(".batch-stt-")
        .tempfile_in(dir)
        .map_err(io(path))?;
    tmp.write_all(content).map_err(io(path))?;
    // Temporary files are private; keep the permissions of the file being replaced.
    match std::fs::metadata(path) {
        Ok(meta) => tmp
            .as_file()
            .set_permissions(meta.permissions())
            .map_err(io(path))?,
        Err(_) => default_permissions(tmp.as_file()).map_err(io(path))?,
    }
    tmp.as_file().sync_all().map_err(io(path))?;
    tmp.persist(path).map_err(|e| Error::Io {
        path: path.to_path_buf(),
        source: e.error,
    })?;
    Ok(())
}

#[cfg(unix)]
fn default_permissions(file: &std::fs::File) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    file.set_permissions(std::fs::Permissions::from_mode(0o644))
}

#[cfg(not(unix))]
fn default_permissions(_: &std::fs::File) -> std::io::Result<()> {
    Ok(())
}
