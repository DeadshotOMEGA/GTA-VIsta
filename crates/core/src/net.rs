//! HTTP(S) and `file://` fetching. HTTPS only for remote hosts, rustls, no certificate exceptions.

mod github;
pub use github::Connection;
mod limits;
#[cfg(test)]
mod tests;

pub use limits::{ApiUsage, NetworkError};
use limits::{Scope, Traffic};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use crate::error::{Error, IoContext, Result};
use crate::paths::DataDirs;

type Remote<T> = std::result::Result<T, NetworkError>;

/// The answer to a GET.
#[derive(Debug, Clone)]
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
    fn github(&self, _action: &str, _input: &str) -> Result<Connection> {
        Ok(Connection::default())
    }
    fn configure(&self, _dirs: &DataDirs) {}
    fn usage(&self) -> Vec<ApiUsage> {
        vec![]
    }
    fn document(&self, url: &str, accept: &str, limit: u64) -> Result<Vec<u8>> {
        match self.get(url, &[("Accept", accept)], None)? {
            Fetched::Body { bytes, .. } if bytes.len() as u64 <= limit => Ok(bytes),
            _ => Err(Error::invalid_response(url)),
        }
    }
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
    github: github::Github,
    auth_client: reqwest::blocking::Client,
    client: reqwest::blocking::Client,
    traffic: Traffic,
    flights: Flights,
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct Request {
    url: String,
    headers: Vec<(String, String)>,
    etag: Option<String>,
    limit: Option<u64>,
}

type Flight = Arc<OnceLock<Remote<Fetched>>>;

/// Coalesce overlapping identical reads only. No downloads or completed entries
/// are replayed, and different ETags or representations stay independent.
#[derive(Default)]
struct Flights(Mutex<HashMap<Request, Flight>>);

impl Flights {
    fn get(&self, key: Request, fetch: impl FnOnce() -> Remote<Fetched>) -> Remote<Fetched> {
        let slot = self
            .0
            .lock()
            .unwrap()
            .entry(key.clone())
            .or_default()
            .clone();
        slot.get_or_init(fetch);
        let mut flights = self.0.lock().unwrap();
        if flights
            .get(&key)
            .is_some_and(|entry| Arc::ptr_eq(entry, &slot))
        {
            flights.remove(&key);
        }
        drop(flights);
        Arc::unwrap_or_clone(slot).into_inner().unwrap()
    }
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn throttled(message: &[u8]) -> bool {
    let message = String::from_utf8_lossy(message).to_ascii_lowercase();
    [
        "rate limit",
        "rate-limit",
        "too many requests",
        "abuse detection",
    ]
    .iter()
    .any(|term| message.contains(term))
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
        Ok(Self {
            client,
            github: Default::default(),
            auth_client: reqwest::blocking::Client::builder()
                .user_agent("GTA-VIsta")
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(20))
                .build()
                .map_err(|_| Error::Network("GitHub client initialization".into()))?,
            traffic: Traffic::default(),
            flights: Flights::default(),
        })
    }

    fn request(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        etag: Option<&str>,
        timeout: u64,
    ) -> Remote<reqwest::blocking::Response> {
        let scope = Scope::new(url);
        self.traffic.send(&scope, now, || {
            let credential = self.github_header(url).filter(|_| timeout != 600);
            let mut req = if let Some(value) = credential.as_ref() {
                self.auth_client
                    .get(url)
                    .header(reqwest::header::AUTHORIZATION, value.clone())
            } else {
                self.client.get(url)
            }
            .timeout(Duration::from_secs(timeout));
            for (k, v) in headers {
                req = req.header(*k, *v);
            }
            if let Some(t) = etag {
                req = req.header("If-None-Match", t);
            }
            let mut resp = req
                .send()
                .map_err(|e| self.traffic.failure(&scope, e.is_timeout(), now()))?;
            if resp.status().as_u16() == 401
                && let Some(sent) = credential.as_ref()
            {
                self.reject_github(sent);
            }
            let status = resp.status().as_u16();
            // An unsolicited 304 has no payload. In particular it must never
            // turn a download into a successful, empty file.
            if status == 304 && etag.is_none() {
                return Err(NetworkError::invalid(url));
            }
            // Some 403s are secondary throttles without quota headers. Never put
            // the response text into an error, log, API usage record or cache.
            let mut reason = Vec::new();
            if status == 403 {
                let _ = (&mut resp).take(8192).read_to_end(&mut reason);
            }
            self.traffic
                .observe(&scope, status, resp.headers(), throttled(&reason), now())?;
            Ok(resp)
        })
    }

    fn read_error(&self, url: &str, e: std::io::Error) -> NetworkError {
        let timed_out = e.kind() == std::io::ErrorKind::TimedOut
            || e.get_ref()
                .and_then(|e| e.downcast_ref::<reqwest::Error>())
                .is_some_and(reqwest::Error::is_timeout);
        self.traffic.failure(&Scope::new(url), timed_out, now())
    }

    fn fetch(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        etag: Option<&str>,
        limit: Option<u64>,
    ) -> Result<Fetched> {
        let key = Request {
            url: url.into(),
            headers: headers.iter().map(|&(k, v)| (k.into(), v.into())).collect(),
            etag: etag.map(String::from),
            limit,
        };
        Ok(self.flights.get(key, || {
            let resp = self.request(url, headers, etag, if limit.is_some() { 15 } else { 30 })?;
            if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
                return Ok(Fetched::NotModified);
            }
            let etag = resp
                .headers()
                .get("etag")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string);
            let mut bytes = Vec::new();
            let limit = limit.unwrap_or(32 * 1024 * 1024);
            resp.take(limit.saturating_add(1))
                .read_to_end(&mut bytes)
                .map_err(|e| self.read_error(url, e))?;
            if bytes.len() as u64 > limit {
                return Err(NetworkError::invalid(url));
            }
            Ok(Fetched::Body { bytes, etag })
        })?)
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

impl Http for Net {
    fn github(&self, action: &str, input: &str) -> Result<Connection> {
        self.github_action(action, input)
    }
    fn configure(&self, dirs: &DataDirs) {
        self.traffic.configure(dirs);
    }

    fn usage(&self) -> Vec<ApiUsage> {
        self.traffic.usage(now())
    }

    fn document(&self, url: &str, accept: &str, limit: u64) -> Result<Vec<u8>> {
        match self.fetch(url, &[("Accept", accept)], None, Some(limit))? {
            Fetched::Body { bytes, .. } => Ok(bytes),
            _ => Err(Error::invalid_response(url)),
        }
    }

    fn get(&self, url: &str, headers: &[(&str, &str)], etag: Option<&str>) -> Result<Fetched> {
        if let Some(p) = file_url_path(url) {
            let bytes = fs::read(&p).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Error::NotFound(url.to_string()),
                _ => Error::Network(format!("{url}: {e}")),
            })?;
            return Ok(Fetched::Body { bytes, etag: None });
        }
        self.fetch(url, headers, etag, None)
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
            let resp = self.request(url, headers, None, 600)?;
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
            let n = reader.read(&mut buf).map_err(|e| self.read_error(url, e))?;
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
