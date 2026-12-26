//! Per-host request admission and a passive view of the response headers.
//! Never store request URLs, query strings, user credentials or response bodies.
use crate::{config::write_json_atomic, paths::DataDirs};
use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};

const PROVIDERS: [(&str, &str); 3] = [
    ("api.github.com", "core"),
    ("api.github.com", "search"),
    ("git.gtahub.st", "core"),
];

type Remote<T> = std::result::Result<T, NetworkError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{detail}")]
pub struct NetworkError {
    pub kind: String,
    pub host: String,
    pub resource: String,
    pub status: Option<u16>,
    pub retry_at: Option<i64>,
    pub detail: String,
}

impl NetworkError {
    pub(crate) fn invalid(url: &str) -> Self {
        Scope::new(url).error("invalid_response", None, None)
    }
}

/// All dates are Unix seconds. A missing counter means the service did not report it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiUsage {
    pub host: String,
    pub resource: String,
    pub limit: Option<u64>,
    pub remaining: Option<u64>,
    pub used: Option<u64>,
    pub reset_at: Option<i64>,
    pub retry_at: Option<i64>,
    pub last_success: Option<i64>,
    pub observed_at: Option<i64>,
    pub last_error: Option<String>,
    pub authenticated: bool,
}

impl ApiUsage {
    fn expire(&mut self, now: i64) {
        let recovered = self.retry_at.is_some_and(|at| at <= now);
        if self.reset_at.is_some_and(|at| at <= now) || (recovered && self.remaining == Some(0)) {
            self.limit = None;
            self.remaining = None;
            self.used = None;
            self.reset_at = None;
        }
        if recovered {
            self.retry_at = None;
            if self.last_error.as_deref() == Some("rate_limited") {
                self.last_error = None;
            }
        }
    }
}

pub(super) struct Scope {
    host: String,
    resource: String,
}

impl Scope {
    pub(super) fn new(url: &str) -> Self {
        let parsed = reqwest::Url::parse(url).ok();
        let host = parsed
            .as_ref()
            .and_then(|u| u.host_str())
            .unwrap_or("server");
        let search = host == "api.github.com"
            && parsed
                .as_ref()
                .is_some_and(|u| u.path().starts_with("/search/"));
        Self {
            host: host.to_string(),
            resource: if search { "search" } else { "core" }.into(),
        }
    }

    fn error(&self, kind: &str, status: Option<u16>, retry_at: Option<i64>) -> NetworkError {
        let message = match kind {
            "rate_limited" => "Request limit reached. Checks are paused until the limit resets.",
            "forbidden" => "Access denied. Check that the repository is public.",
            "not_found" => "Resource not found. Check the repository or release address.",
            "timeout" => "The request timed out.",
            "server" => "The server is temporarily unavailable.",
            "invalid_response" => "The server returned an unexpected response.",
            _ => "The connection failed. Check your connection and try again.",
        };
        let code = status.map(|s| format!(" (HTTP {s})")).unwrap_or_default();
        NetworkError {
            kind: kind.into(),
            host: self.host.clone(),
            resource: self.resource.clone(),
            status,
            retry_at,
            detail: format!("{}{code} - {message}", self.host),
        }
    }
}

fn value<'a>(headers: &'a HeaderMap, key: &str) -> Option<&'a str> {
    headers.get(key)?.to_str().ok().map(str::trim)
}

fn quota(headers: &HeaderMap, field: &str) -> Option<u64> {
    ["x-ratelimit-", "x-rate-limit-", "ratelimit-"]
        .iter()
        .find_map(|prefix| value(headers, &format!("{prefix}{field}"))?.parse().ok())
}

fn retry_after(headers: &HeaderMap, now: i64) -> Option<i64> {
    let raw = value(headers, "retry-after")?;
    let time = if let Ok(seconds) = raw.parse::<u32>() {
        now + i64::from(seconds)
    } else {
        chrono::DateTime::parse_from_rfc2822(raw).ok()?.timestamp()
    };
    (time > now).then_some(time)
}

#[derive(Default, Serialize, Deserialize)]
struct Bucket {
    usage: ApiUsage,
    consecutive: u8,
}

impl Bucket {
    fn observe(
        &mut self,
        scope: &Scope,
        status: u16,
        headers: &HeaderMap,
        throttle: bool,
        now: i64,
    ) -> Remote<()> {
        let row = &mut self.usage;
        row.expire(now);
        row.observed_at = Some(now);
        let remaining = quota(headers, "remaining");
        let limit = quota(headers, "limit");
        let used = quota(headers, "used");
        let reset = quota(headers, "reset")
            .and_then(|s| i64::try_from(s).ok())
            .map(|s| {
                if headers.contains_key("ratelimit-reset") && s < 86_400 {
                    now + s
                } else {
                    s
                }
            })
            .filter(|&at| at > now && chrono::DateTime::from_timestamp(at, 0).is_some());
        let retry = retry_after(headers, now);
        if remaining.is_some() || limit.is_some() || used.is_some() || reset.is_some() {
            row.limit = limit;
            row.remaining = remaining;
            row.used = used.or_else(|| limit?.checked_sub(remaining?));
            row.reset_at = reset;
        }
        let exhausted = remaining == Some(0);
        let limited =
            status == 429 || (status == 403 && (exhausted || throttle || retry.is_some()));
        // Even a success can spend the final request of the window. A secondary
        // throttle with primary quota left has its own, often shorter, deadline.
        if exhausted || limited {
            let primary = reset.filter(|_| exhausted || remaining.is_none() && !throttle);
            row.retry_at = Some(
                retry
                    .max(primary)
                    .unwrap_or_else(|| now + (60 << self.consecutive.min(4))),
            );
            self.consecutive = self.consecutive.saturating_add(1);
        } else if matches!(status, 200..=299 | 304) {
            self.consecutive = 0;
        }
        let kind = match status {
            200..=299 | 304 => {
                row.last_error = None;
                row.last_success = Some(now);
                return Ok(());
            }
            _ if limited => "rate_limited",
            401 | 403 => "forbidden",
            404 => "not_found",
            408 => "timeout",
            500..=599 => "server",
            _ => "invalid_response",
        };
        row.last_error = Some(kind.into());
        Err(scope.error(kind, Some(status), row.retry_at))
    }
}

#[derive(Default)]
struct Ledger {
    path: Option<PathBuf>,
    rows: Vec<Bucket>,
}

impl Ledger {
    fn row(&mut self, scope: &Scope) -> &mut Bucket {
        if let Some(i) = self
            .rows
            .iter()
            .position(|b| b.usage.host == scope.host && b.usage.resource == scope.resource)
        {
            return &mut self.rows[i];
        }
        self.rows.push(Bucket {
            usage: ApiUsage {
                host: scope.host.clone(),
                resource: scope.resource.clone(),
                ..ApiUsage::default()
            },
            consecutive: 0,
        });
        self.rows.last_mut().unwrap()
    }

    fn save(&self) {
        if let Some(path) = &self.path {
            let tracked = self
                .rows
                .iter()
                .filter(|b| PROVIDERS.contains(&(b.usage.host.as_str(), b.usage.resource.as_str())))
                .collect::<Vec<_>>();
            if write_json_atomic(path, &tracked).is_err() {
                tracing::warn!("Could not save API usage. Limits remain active in this session.");
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Traffic {
    ledger: Mutex<Ledger>,
    hosts: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl Traffic {
    pub(super) fn configure(&self, dirs: &DataDirs) {
        let path = dirs.cache().join("api-usage.json");
        let mut ledger = self.ledger.lock().unwrap();
        if ledger.path.as_ref() == Some(&path) {
            return;
        }
        let rows = std::fs::metadata(&path)
            .ok()
            .filter(|m| m.len() <= 16 * 1024)
            .and_then(|_| std::fs::read(&path).ok())
            .and_then(|bytes| serde_json::from_slice::<Vec<Bucket>>(&bytes).ok())
            .unwrap_or_default();
        *ledger = Ledger {
            path: Some(path),
            rows: Vec::new(),
        };
        for mut bucket in rows {
            let row = &mut bucket.usage;
            if PROVIDERS.contains(&(row.host.as_str(), row.resource.as_str())) {
                if row.host != "api.github.com" {
                    row.authenticated = false;
                }
                row.last_error = row.last_error.take().filter(|s| {
                    matches!(
                        s.as_str(),
                        "network"
                            | "timeout"
                            | "rate_limited"
                            | "forbidden"
                            | "server"
                            | "invalid_response"
                            | "not_found"
                    )
                });
                ledger.rows.push(bucket);
            }
        }
    }

    pub(super) fn github(&self, connected: bool, changed: bool) {
        let mut ledger = self.ledger.lock().unwrap();
        for resource in ["core", "search"] {
            let scope = Scope {
                host: "api.github.com".into(),
                resource: resource.into(),
            };
            let bucket = ledger.row(&scope);
            if changed || bucket.usage.authenticated != connected {
                bucket.usage = ApiUsage {
                    host: scope.host,
                    resource: scope.resource,
                    authenticated: connected,
                    ..Default::default()
                };
                bucket.consecutive = 0;
            }
        }
        if changed {
            ledger.save()
        }
    }
    pub(super) fn usage(&self, now: i64) -> Vec<ApiUsage> {
        let mut ledger = self.ledger.lock().unwrap();
        PROVIDERS
            .into_iter()
            .map(|(host, resource)| {
                let mut usage = ledger
                    .row(&Scope {
                        host: host.into(),
                        resource: resource.into(),
                    })
                    .usage
                    .clone();
                usage.expire(now);
                usage
            })
            .collect()
    }

    /// Only one request at a time can cross a host's admission gate until the
    /// response headers have been accounted for. Other hosts stay independent.
    pub(super) fn send<T>(
        &self,
        scope: &Scope,
        clock: impl Fn() -> i64,
        send: impl FnOnce() -> Remote<T>,
    ) -> Remote<T> {
        let gate = self
            .hosts
            .lock()
            .unwrap()
            .entry(scope.host.clone())
            .or_default()
            .clone();
        let _permit = gate.lock().unwrap();
        {
            let mut ledger = self.ledger.lock().unwrap();
            let row = &mut ledger.row(scope).usage;
            row.expire(clock());
            if row.retry_at.is_some() {
                return Err(scope.error("rate_limited", None, row.retry_at));
            }
        }
        send()
    }

    pub(super) fn observe(
        &self,
        scope: &Scope,
        status: u16,
        headers: &HeaderMap,
        throttle: bool,
        now: i64,
    ) -> Remote<()> {
        let reported = value(headers, "x-ratelimit-resource");
        let scope = if scope.host == "api.github.com" && matches!(reported, Some("core" | "search"))
        {
            &Scope {
                host: scope.host.clone(),
                resource: reported.unwrap().into(),
            }
        } else {
            scope
        };
        let mut ledger = self.ledger.lock().unwrap();
        let result = ledger
            .row(scope)
            .observe(scope, status, headers, throttle, now);
        ledger.save();
        result
    }

    pub(super) fn failure(&self, scope: &Scope, timeout: bool, now: i64) -> NetworkError {
        let kind = if timeout { "timeout" } else { "network" };
        let mut ledger = self.ledger.lock().unwrap();
        let row = &mut ledger.row(scope).usage;
        row.observed_at = Some(now);
        row.last_error = Some(kind.into());
        ledger.save();
        scope.error(kind, None, None)
    }
}
