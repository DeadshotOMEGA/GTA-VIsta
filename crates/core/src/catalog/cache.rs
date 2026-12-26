//! One validated response per endpoint. A failed refresh can update the problem
//! sidecar, but never overwrites the last good payload, signature or ETag.
use super::{Fetched, Http, sig_url};
use crate::config::write_json_atomic;
use crate::crypto::sha256_bytes;
use crate::net::NetworkError;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, Weak};

pub(super) const HOUR: i64 = 3600;
pub(super) const DAY: i64 = HOUR * 24;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Policy {
    Snapshot,
    Due,
    Force,
}

#[cfg(test)]
thread_local! {
    pub(super) static TEST_TIME: std::cell::Cell<Option<i64>> = const {std::cell::Cell::new(None)};
}

fn now() -> i64 {
    #[cfg(test)]
    if let Some(t) = TEST_TIME.get() {
        return t;
    }
    chrono::Utc::now().timestamp()
}

/// The pre-existing signed envelope remains readable, including its exact
/// UTF-8 JSON bytes. Store a fingerprint instead of copying URLs with queries.
#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Record {
    pub body: String,
    pub signature: Option<String>,
    etag: Option<String>,
    origin: Option<String>,
    pub checked_at: Option<i64>,
}

impl Record {
    pub fn read(path: &Path, legacy: Option<&Path>) -> Result<Option<Self>> {
        let (mut value, file) = match fs::read(path) {
            Ok(bytes) => (
                serde_json::from_slice::<Self>(&bytes)
                    .map_err(|_| Error::Invalid("Unreadable cached response.".into()))?,
                path,
            ),
            // Older unsigned caches stored the raw response and a separate ETag.
            // Use them in place until a successful 200 or 304 creates the new file.
            Err(_) => {
                let Some(old) = legacy else { return Ok(None) };
                let Ok(body) = fs::read_to_string(old) else {
                    return Ok(None);
                };
                let etag = fs::read_to_string(old.with_extension("json.etag")).ok();
                (
                    Self {
                        body,
                        etag,
                        origin: None,
                        signature: None,
                        checked_at: None,
                    },
                    old,
                )
            }
        };
        if value.checked_at.is_none() {
            value.checked_at = fs::metadata(file)
                .and_then(|m| m.modified())
                .ok()
                .map(|t| chrono::DateTime::<chrono::Utc>::from(t).timestamp());
        }
        Ok(Some(value))
    }
}

/// Store only typed, sanitized failures. Never serialize the raw error from
/// an adapter, which could include a query string or a local path.
#[derive(Clone, Deserialize, Serialize)]
enum Failure {
    Http(Box<NetworkError>),
    BadSignature,
    Network,
    NotFound,
    Invalid,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        match error {
            Error::Http(e) => Self::Http(Box::new(e)),
            Error::BadSignature => Self::BadSignature,
            Error::Network(_) => Self::Network,
            Error::NotFound(_) => Self::NotFound,
            _ => Self::Invalid,
        }
    }
}

impl Failure {
    fn error(self, url: &str) -> Error {
        match self {
            Failure::Http(e) => Error::Http(*e),
            Failure::BadSignature => Error::BadSignature,
            Failure::Network => Error::Network("Source unavailable.".into()),
            Failure::NotFound => Error::NotFound("Source unavailable.".into()),
            Failure::Invalid => Error::invalid_response(url),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Problem {
    failed_at: i64,
    failure: Failure,
}

// Keep a failed deadline even with a read-only profile. Losing a deadline
// would make each unrelated snapshot schedule another immediate request.
static UNSAVED: LazyLock<Mutex<HashMap<PathBuf, Problem>>> = LazyLock::new(Mutex::default);

impl Problem {
    fn load(path: &Path) -> Option<Self> {
        let unsaved = UNSAVED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(path)
            .cloned();
        unsaved.or_else(|| serde_json::from_slice(&fs::read(path).ok()?).ok())
    }

    fn save(&self, path: &Path) {
        let result = write_json_atomic(path, self);
        let mut unsaved = UNSAVED.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = result {
            tracing::warn!("Cannot persist catalog error: {e}");
            unsaved.insert(path.to_owned(), self.clone());
        } else {
            unsaved.remove(path);
        }
    }

    fn clear(path: &Path) {
        let _ = fs::remove_file(path);
        UNSAVED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(path);
    }

    fn report(&self, state: &mut State, url: &str) {
        let error = self.failure.clone().error(url);
        state.next_due_at = (error.kind() != "rate_limited")
            .then(|| self.failed_at.min(now()).saturating_add(HOUR));
        state.error = Some(error);
    }
}

// Share in-flight validation and atomic writes too, including the two fetches
// for a signed catalog. Snapshots never wait on network requests.
type Flight = OnceLock<std::result::Result<Record, Problem>>;

fn flight(path: &Path) -> Arc<Flight> {
    static ACTIVE: LazyLock<Mutex<HashMap<PathBuf, Weak<Flight>>>> = LazyLock::new(Mutex::default);
    let mut flights = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(active) = flights.get(path).and_then(Weak::upgrade) {
        return active;
    }
    flights.retain(|_, v| v.strong_count() > 0);
    let new = Arc::new(Flight::new());
    flights.insert(path.to_owned(), Arc::downgrade(&new));
    new
}

#[cfg(test)]
pub(super) fn wait_for_peer(path: &Path) {
    let active = flight(path);
    let started = std::time::Instant::now();
    // Count the first caller, a peer and this test handle. No timed sleeps.
    while Arc::strong_count(&active) < 3 {
        assert!(started.elapsed().as_secs() < 5, "missing concurrent check");
        std::thread::yield_now();
    }
}

#[derive(Default)]
pub(super) struct State {
    pub checked: bool,
    pub absent: Option<bool>,
    pub info: Option<&'static str>,
    pub checked_at: Option<i64>,
    pub next_due_at: Option<i64>,
    pub error: Option<Error>,
}

impl State {
    pub fn stale(&self) -> bool {
        self.error.is_some() || self.next_due_at.is_none_or(|t| t <= now())
    }

    /// A repository card needs both its release list and its description.
    pub fn combine(self, metadata: Self) -> Self {
        Self {
            absent: self.absent,
            checked: self.checked || (metadata.checked && metadata.error.is_some()),
            info: self.info,
            checked_at: self.checked_at,
            // When the description failed we deliberately skipped the release
            // endpoint. A missing release must not turn that into a retry loop.
            next_due_at: if metadata.error.is_some() {
                metadata.next_due_at
            } else if self.error.is_some() {
                self.next_due_at
            } else {
                self.next_due_at
                    .zip(metadata.next_due_at)
                    .map(|(a, b)| a.min(b))
            },
            error: metadata.error.or(self.error),
        }
    }
}

pub(super) struct Response<T> {
    pub data: Option<T>,
    pub state: State,
}

impl<T> Response<T> {
    pub fn result(self) -> Result<(T, Option<Error>)> {
        match self.data {
            Some(data) => Ok((data, self.state.error)),
            None => Err(self
                .state
                .error
                .unwrap_or_else(|| Error::NotFound("No cached data.".into()))),
        }
    }

    fn new(data: Option<T>, at: Option<i64>, ttl: i64, error: Option<Error>) -> Self {
        let checked_at = at.filter(|&t| t > 0 && t <= now());
        let next_due_at = Some(checked_at.map_or(0, |t| t + ttl));
        Self {
            data,
            state: State {
                checked: false,
                absent: None,
                info: None,
                checked_at,
                next_due_at,
                error,
            },
        }
    }
}

pub(super) struct Endpoint<'a> {
    pub path: PathBuf,
    pub legacy: Option<PathBuf>,
    pub urls: &'a [String],
    pub headers: &'a [(&'a str, &'a str)],
    pub signed: bool,
    pub ttl: i64,
}

impl Endpoint<'_> {
    pub fn read<T>(
        &self,
        http: &dyn Http,
        policy: Policy,
        decode: impl Fn(&Record) -> Result<T>,
    ) -> Response<T> {
        let url = &self.urls[0];
        let active = (policy != Policy::Snapshot).then(|| flight(&self.path));
        let problem = self.path.with_extension("problem.json");
        let previous = Problem::load(&problem);
        // Validate even a fresh cache entry. Invalid entries cannot be sent as
        // validators and a 304 can never resurrect a damaged signed catalog.
        let cached = Record::read(&self.path, self.legacy.as_deref())
            .and_then(|r| r.map(|r| decode(&r).map(|data| (r, data))).transpose());
        let (record, mut snapshot) = match cached {
            Ok(Some((record, data))) => {
                let response = Response::new(Some(data), record.checked_at, self.ttl, None);
                (Some(record), response)
            }
            Ok(None) => (None, Response::new(None, None, self.ttl, None)),
            Err(e) => (None, Response::new(None, None, self.ttl, Some(e))),
        };
        if let Some(problem) = previous {
            problem.report(&mut snapshot.state, url);
        }
        let Some(active) = active else {
            return snapshot;
        };
        if policy == Policy::Due && !snapshot.state.stale() {
            return snapshot;
        }

        let mut checked = false;
        let refreshed = active.get_or_init(|| {
            checked = true;
            let result = self
                .fetch(http, record.as_ref())
                .and_then(|record| {
                    decode(&record)?;
                    Ok(record)
                })
                .map_err(|e| Problem {
                    failed_at: now(),
                    failure: Failure::from(e),
                });
            match &result {
                Ok(record) => {
                    if let Err(e) = write_json_atomic(&self.path, record) {
                        tracing::warn!("Cannot persist checked catalog response: {e}");
                    } else {
                        Problem::clear(&problem);
                    }
                }
                Err(e) => e.save(&problem),
            }
            result
        });
        snapshot.state.checked = checked;
        match refreshed {
            Ok(record) => match decode(record) {
                Ok(data) => {
                    let mut r = Response::new(Some(data), record.checked_at, self.ttl, None);
                    r.state.checked = checked;
                    return r;
                }
                Err(e) => Problem {
                    failed_at: now(),
                    failure: Failure::from(e),
                }
                .report(&mut snapshot.state, url),
            },
            Err(e) => e.report(&mut snapshot.state, url),
        }
        snapshot
    }

    fn fetch(&self, http: &dyn Http, cache: Option<&Record>) -> Result<Record> {
        let mut last = Error::Network("Source unavailable.".into());
        for (i, url) in self.urls.iter().enumerate() {
            let origin = sha256_bytes(url.to_ascii_lowercase().as_bytes());
            let matching = cache.filter(|r| r.origin.as_ref().map_or(i == 0, |s| s == &origin));
            let validator = matching.and_then(|r| r.etag.as_deref());
            let headers = if self.headers.is_empty() && url.starts_with("https://api.github.com/") {
                &[("Accept", "application/vnd.github.raw")][..]
            } else {
                self.headers
            };
            let fetched = match http.get(url, headers, validator) {
                Ok(fetched) => fetched,
                Err(e)
                    if matches!(
                        e.kind(),
                        "network" | "server" | "timeout" | "not_found" | "forbidden"
                    ) =>
                {
                    last = e;
                    continue;
                }
                Err(e) => return Err(e),
            };
            let Fetched::Body { bytes, etag } = fetched else {
                let Some(mut record) = matching.filter(|_| validator.is_some()).cloned() else {
                    return Err(Error::invalid_response(url));
                };
                record.checked_at = Some(now());
                record.origin = Some(origin);
                return Ok(record);
            };
            let signature = if self.signed {
                let fetched = http.get(&sig_url(url), headers, None).map_err(|e| {
                    if e.kind() == "not_found" {
                        Error::BadSignature
                    } else {
                        e
                    }
                })?;
                let Fetched::Body { bytes, .. } = fetched else {
                    return Err(Error::BadSignature);
                };
                Some(String::from_utf8(bytes).map_err(|_| Error::BadSignature)?)
            } else {
                None
            };
            return Ok(Record {
                body: String::from_utf8(bytes).map_err(|_| Error::invalid_response(url))?,
                signature,
                etag,
                origin: Some(origin),
                checked_at: Some(now()),
            });
        }
        Err(last)
    }
}
