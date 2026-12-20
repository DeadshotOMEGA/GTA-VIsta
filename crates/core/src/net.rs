//! HTTP(S) and `file://` fetching. HTTPS only for remote hosts, rustls, no certificate exceptions.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::error::{Error, IoContext, Result};

/// The answer to a GET.
pub enum Fetched {
    Body {
        bytes: Vec<u8>,
        etag: Option<String>,
    },
    /// The server said our cached copy (by ETag) is still current.
    NotModified,
}

/// Progress callback: (bytes so far, total if known).
pub type Progress<'a> = &'a (dyn Fn(u64, Option<u64>) + Sync);

pub trait Http: Send + Sync {
    fn get(&self, url: &str, headers: &[(&str, &str)], etag: Option<&str>) -> Result<Fetched>;
    /// Streams `url` into `dest`, stopping with an error past `max_bytes`.
    fn download(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        dest: &Path,
        max_bytes: u64,
        progress: Progress,
    ) -> Result<()>;
}

pub struct Net {
    client: reqwest::blocking::Client,
}

impl Net {
    pub fn new() -> Result<Self> {
        let client = reqwest::blocking::Client::builder()
            .user_agent(concat!(
                "GTAVista/",
                env!("CARGO_PKG_VERSION"),
                " (+https://github.com/DeadshotOMEGA/GTA-VIsta)"
            ))
            .https_only(true)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(600))
            .build()
            .map_err(|e| Error::Network(e.to_string()))?;
        Ok(Self { client })
    }
}

fn file_url_path(url: &str) -> Option<PathBuf> {
    let rest = url
        .strip_prefix("file:///")
        .or_else(|| url.strip_prefix("file://"))?;
    let decoded = rest.replace("%20", " ");
    Some(PathBuf::from(decoded))
}

/// Turns a local path into a `file:///` URL.
pub fn file_url(path: &Path) -> String {
    let s = path
        .to_string_lossy()
        .replace('\\', "/")
        .replace(' ', "%20");
    format!("file:///{}", s.trim_start_matches('/'))
}

fn net_err(e: reqwest::Error) -> Error {
    Error::Network(e.to_string())
}

impl Http for Net {
    fn get(&self, url: &str, headers: &[(&str, &str)], etag: Option<&str>) -> Result<Fetched> {
        if let Some(p) = file_url_path(url) {
            let bytes = fs::read(&p).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Error::NotFound(url.to_string()),
                _ => Error::Network(format!("{url}: {e}")),
            })?;
            return Ok(Fetched::Body { bytes, etag: None });
        }
        let mut req = self.client.get(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        if let Some(t) = etag {
            req = req.header("If-None-Match", t);
        }
        let resp = req.send().map_err(net_err)?;
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_MODIFIED {
            return Ok(Fetched::NotModified);
        }
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(Error::NotFound(url.to_string()));
        }
        if !status.is_success() {
            return Err(Error::Network(format!("{url}: HTTP {status}")));
        }
        let etag = resp
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let bytes = resp.bytes().map_err(net_err)?.to_vec();
        Ok(Fetched::Body { bytes, etag })
    }

    fn download(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        dest: &Path,
        max_bytes: u64,
        progress: Progress,
    ) -> Result<()> {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).ctx(|| format!("creating {}", parent.display()))?;
        }
        let (mut reader, total): (Box<dyn Read>, Option<u64>) = if let Some(p) = file_url_path(url)
        {
            let f = fs::File::open(&p).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Error::NotFound(url.to_string()),
                _ => Error::Network(format!("{url}: {e}")),
            })?;
            let len = f.metadata().ok().map(|m| m.len());
            (Box::new(f), len)
        } else {
            let mut req = self.client.get(url);
            for (k, v) in headers {
                req = req.header(*k, *v);
            }
            let resp = req.send().map_err(net_err)?;
            if resp.status() == reqwest::StatusCode::NOT_FOUND {
                return Err(Error::NotFound(url.to_string()));
            }
            if !resp.status().is_success() {
                return Err(Error::Network(format!("{url}: HTTP {}", resp.status())));
            }
            let total = resp.content_length();
            (Box::new(resp), total)
        };
        if total.is_some_and(|t| t > max_bytes) {
            return Err(Error::UnsafeArchive(format!(
                "download is larger than {} MB",
                max_bytes >> 20
            )));
        }
        let mut out = fs::File::create(dest).ctx(|| format!("writing {}", dest.display()))?;
        let mut buf = vec![0u8; 1 << 16];
        let mut done = 0u64;
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| Error::Network(format!("{url}: {e}")))?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > max_bytes {
                return Err(Error::UnsafeArchive(format!(
                    "download is larger than {} MB",
                    max_bytes >> 20
                )));
            }
            out.write_all(&buf[..n])
                .ctx(|| format!("writing {}", dest.display()))?;
            progress(done, total);
        }
        out.sync_all()
            .ctx(|| format!("writing {}", dest.display()))?;
        Ok(())
    }
}
