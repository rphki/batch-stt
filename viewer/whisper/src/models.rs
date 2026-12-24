//! The speech models and where they are: in the cache that Hugging Face's own tools use, so that
//! the Python program and this one share them.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use reqwest::blocking::{Client, Response};
use reqwest::header::{HeaderMap, RANGE};
use reqwest::{StatusCode, redirect};
use serde::Serialize;

use crate::{Error, Result};

const SITE: &str = "https://huggingface.co";

#[derive(Debug, Serialize)]
pub struct Model {
    /// Short name for settings and the interface.
    pub id: &'static str,
    /// Download size in bytes.
    pub size: u64,
    #[serde(skip)]
    repo: &'static str,
    #[serde(skip)]
    weights: &'static str,
}

/// The first one is the best.
pub const MODELS: &[Model] = &[
    Model {
        id: "large",
        size: 3_083_520_416,
        repo: "mlx-community/whisper-large-v3-mlx",
        weights: "weights.npz",
    },
    Model {
        id: "turbo",
        size: 1_613_977_612,
        repo: "mlx-community/whisper-large-v3-turbo",
        weights: "weights.safetensors",
    },
    Model {
        id: "small",
        size: 481_307_592,
        repo: "mlx-community/whisper-small-mlx",
        weights: "weights.npz",
    },
];

pub fn find(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

fn cache() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    var("HF_HUB_CACHE")
        .or_else(|| Some(var("HF_HOME")?.join("hub")))
        .or_else(|| Some(std::env::home_dir()?.join(".cache/huggingface/hub")))
}

fn download(e: impl std::fmt::Display) -> Error {
    Error::Download(e.to_string())
}

struct Remote {
    commit: String,
    etag: String,
    size: u64,
}

impl Remote {
    fn of(headers: &HeaderMap) -> Result<Self> {
        let get = |name: &str| {
            let value = headers.get(name).and_then(|v| v.to_str().ok());
            value.ok_or_else(|| download(format!("no {name} in the answer")))
        };
        let remote = Self {
            commit: get("x-repo-commit")?.to_owned(),
            etag: get("x-linked-etag")?.trim_start_matches("W/").trim_matches('"').to_owned(),
            size: get("x-linked-size")?.parse().map_err(download)?,
        };
        // Both become file names.
        let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric());
        if plain(&remote.commit) && plain(&remote.etag) {
            Ok(remote)
        } else {
            Err(download("unexpected answer"))
        }
    }
}

impl Model {
    fn files(&self) -> [&'static str; 2] {
        ["config.json", self.weights]
    }

    /// The folder with the model, if it is complete.
    pub fn dir(&self) -> Option<PathBuf> {
        self.dir_in(&cache()?)
    }

    fn repo_in(&self, cache: &Path) -> PathBuf {
        cache.join(format!("models--{}", self.repo.replace('/', "--")))
    }

    fn dir_in(&self, cache: &Path) -> Option<PathBuf> {
        let repo = self.repo_in(cache);
        let commit = fs::read_to_string(repo.join("refs/main")).ok()?;
        let dir = repo.join("snapshots").join(commit.trim());
        self.files().iter().all(|f| dir.join(f).is_file()).then_some(dir)
    }

    /// Fetches the model. An interrupted download goes on where it stopped.
    /// `report` hears how many bytes are there and returns false to stop.
    pub fn fetch(&self, report: &mut dyn FnMut(u64) -> bool) -> Result<()> {
        let cache = cache().ok_or_else(|| download("no home folder"))?;
        self.fetch_from(SITE, &cache, report)
    }

    fn fetch_from(&self, site: &str, cache: &Path, report: &mut dyn FnMut(u64) -> bool) -> Result<()> {
        // The facts about a file come with the redirect to its real place.
        let asking = Client::builder().redirect(redirect::Policy::none()).build().map_err(download)?;
        // No limit for the whole download, only for silence.
        let loading = Client::builder().timeout(None).build().map_err(download)?;
        let repo = self.repo_in(cache);
        let blobs = repo.join("blobs");
        fs::create_dir_all(&blobs).map_err(download)?;

        let mut done = 0;
        let mut found = Vec::new();
        for file in self.files() {
            let url = format!("{site}/{}/resolve/main/{file}", self.repo);
            let answer = asking.head(&url).send().map_err(download)?;
            if answer.status().is_client_error() || answer.status().is_server_error() {
                return Err(download(answer.status()));
            }
            let remote = Remote::of(answer.headers())?;
            let blob = blobs.join(&remote.etag);
            if !blob.is_file() {
                let part = blobs.join(format!("{}.incomplete", remote.etag));
                let mut report = |bytes| report(done + bytes);
                fetch_blob(&loading, &url, &part, remote.size, &mut report)?;
                fs::rename(&part, &blob).map_err(download)?;
            }
            done += remote.size;
            found.push((file, remote));
        }

        let commit = &found[0].1.commit;
        let dir = repo.join("snapshots").join(commit);
        fs::create_dir_all(&dir).map_err(download)?;
        for (file, remote) in &found {
            let to = dir.join(file);
            if !to.is_file() {
                link(&blobs, &remote.etag, &to).map_err(download)?;
            }
        }
        fs::create_dir_all(repo.join("refs")).map_err(download)?;
        fs::write(repo.join("refs/main"), commit).map_err(download)
    }
}

#[cfg(unix)]
fn link(_: &Path, etag: &str, to: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(Path::new("../../blobs").join(etag), to)
}

/// Links need special rights on Windows.
#[cfg(not(unix))]
fn link(blobs: &Path, etag: &str, to: &Path) -> std::io::Result<()> {
    fs::rename(blobs.join(etag), to)
}

fn fetch_blob(client: &Client, url: &str, part: &Path, size: u64, report: &mut dyn FnMut(u64) -> bool) -> Result<()> {
    let mut have = fs::metadata(part).map_or(0, |m| m.len());
    if have > size {
        have = 0;
    }
    if have < size {
        let mut request = client.get(url);
        if have > 0 {
            request = request.header(RANGE, format!("bytes={have}-"));
        }
        let mut answer: Response = request.send().and_then(Response::error_for_status).map_err(download)?;
        if answer.status() != StatusCode::PARTIAL_CONTENT {
            have = 0;
        }
        let file = if have > 0 { OpenOptions::new().append(true).open(part) } else { File::create(part) };
        let mut file = file.map_err(download)?;
        let mut buffer = vec![0; 1 << 20];
        loop {
            if !report(have) {
                return Err(Error::Cancelled);
            }
            let n = answer.read(&mut buffer).map_err(download)?;
            if n == 0 {
                break;
            }
            file.write_all(&buffer[..n]).map_err(download)?;
            have += n as u64;
        }
        file.sync_all().map_err(download)?;
    }
    if have == size { Ok(()) } else { Err(download("the connection broke off")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    const SMALL: Model = Model { id: "t", size: 0, repo: "a/b", weights: "weights.npz" };

    /// Answers like Hugging Face, with bodies of 10 bytes. Returns the address.
    fn server() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let lines: Vec<String> = BufReader::new(stream.try_clone().unwrap())
                    .lines()
                    .map(|l| l.unwrap())
                    .take_while(|l| !l.is_empty())
                    .collect();
                let etag = if lines[0].contains("config") { "aaa" } else { "bbb" };
                let from = lines.iter().find_map(|l| l.to_lowercase().strip_prefix("range: bytes=")?.trim_end_matches('-').parse().ok());
                let body = &"0123456789"[from.unwrap_or(0)..];
                let status = if from.is_some() { "206 Partial Content" } else { "200 OK" };
                let head = lines[0].starts_with("HEAD");
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nx-repo-commit: c1\r\nx-linked-etag: \"{etag}\"\r\nx-linked-size: 10\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                    body.len(),
                    if head { "" } else { body },
                )
                .unwrap();
            }
        });
        address
    }

    #[test]
    fn fetches_into_the_shared_cache_and_goes_on_after_a_break() {
        let (site, cache) = (server(), tempfile::tempdir().unwrap());
        assert!(SMALL.dir_in(cache.path()).is_none());
        let stopped = SMALL.fetch_from(&site, cache.path(), &mut |_| false);
        assert!(matches!(stopped, Err(Error::Cancelled)));
        assert!(SMALL.dir_in(cache.path()).is_none());

        let blobs = cache.path().join("models--a--b/blobs");
        fs::write(blobs.join("bbb.incomplete"), "0123").unwrap();
        let mut seen = Vec::new();
        SMALL.fetch_from(&site, cache.path(), &mut |n| { seen.push(n); true }).unwrap();
        assert!(seen.contains(&14) && seen.last() == Some(&20), "{seen:?}");
        let dir = SMALL.dir_in(cache.path()).unwrap();
        assert_eq!(fs::read_to_string(dir.join("weights.npz")).unwrap(), "0123456789");
        assert!(dir.ends_with("snapshots/c1"));
    }
}
