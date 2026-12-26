//! Source-level decisions survive endpoint cache eviction. A snapshot is never a check.
use super::*;
use crate::config::write_json_atomic;
use std::sync::Mutex;
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SourceReview {
    pub problem: Option<String>,
    pub failures: u32,
    pub dismissed: Option<String>,
    pub last_release: Option<String>,
    pub last_date: Option<String>,
    pub missing: u8,
    pub occurrence: u64,
    pub reviewed: Option<String>,
}
fn path(d: &DataDirs, id: &str) -> std::path::PathBuf {
    d.home
        .join("source-reviews")
        .join(format!("{}.json", crypto::sha256_bytes(id.as_bytes())))
}
fn read(d: &DataDirs, id: &str) -> Result<SourceReview> {
    let p = path(d, id);
    match std::fs::read(&p) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| Error::Invalid("Source review is unreadable.".into())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(SourceReview::default()),
        _ => Err(Error::Invalid("Source review is unreadable.".into())),
    }
}
pub fn act(d: &DataDirs, id: &str, occurrence: u64, action: &str) -> Result<()> {
    act_with_snapshot(d, id, occurrence, action, None)
}

/// Older profiles can have cached notices without a review sidecar.
/// Only accept a snapshot from the native catalog and never override a newer observation.
pub fn act_with_snapshot(
    d: &DataDirs,
    id: &str,
    occurrence: u64,
    action: &str,
    snapshot: Option<&SourceReview>,
) -> Result<()> {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = read(d, id)?;
    if r.problem.is_none()
        && let Some(seed) = snapshot
        && seed.occurrence == r.occurrence.saturating_add(1)
        && seed.problem.is_some()
    {
        r.clone_from(seed);
    }
    if action == "reset" {
        r = SourceReview {
            occurrence: r.occurrence + 1,
            ..Default::default()
        }
    } else {
        if r.occurrence != occurrence || r.problem.is_none() {
            return Err(Error::Invalid("Refresh this source first.".into()));
        }
        let now = Some(chrono::Utc::now().to_rfc3339());
        match action {
            "dismiss" => r.dismissed = now,
            "restore" => r.dismissed = None,
            "review" => r.reviewed = now,
            "reopen" => r.reviewed = None,
            _ => return Err(Error::Invalid("Unknown source decision.".into())),
        }
    }
    write_json_atomic(&path(d, id), &r)
}

impl SourceReview {
    fn change(&mut self, problem: Option<&str>) {
        if self.problem.as_deref() != problem {
            self.problem = problem.map(str::to_owned);
            self.dismissed = None;
            self.reviewed = None;
            self.occurrence = self.occurrence.saturating_add(1);
        }
    }
    fn observe(&mut self, state: &State, latest: Option<&ModVersion>) {
        let error = state.error.as_ref().map(Error::kind);
        if let Some(e) = error.filter(|_| state.info.is_none()) {
            if !matches!(e, "network" | "rate_limited" | "timeout") {
                self.failures = self.failures.saturating_add(1);
            }
            self.change(Some(e));
            return;
        }
        self.failures = 0;
        if state.absent == Some(true) {
            self.missing = self.missing.saturating_add(1).min(2);
            self.change(Some(if self.missing == 2 {
                "missing_release"
            } else {
                "checking_release"
            }));
        } else if state.absent == Some(false) || self.last_release.is_none() {
            self.missing = 0;
            if let Some(v) = latest {
                self.last_release = Some(v.version.clone());
                self.last_date = Some(v.released.clone())
            }
            self.change(state.info);
        } else if self.missing == 0 {
            self.change(state.info);
        }
    }
}
pub(super) fn prior(d: &DataDirs, id: &str) -> Option<String> {
    read(d, id).ok()?.last_release
}
pub(super) fn migrate(d: &DataDirs, id: &str, latest: &GhRelease) {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !path(d, id).exists() {
        let seed = SourceReview {
            last_release: Some(latest.tag_name.clone()),
            last_date: latest.published_at.clone(),
            ..Default::default()
        };
        if let Err(e) = write_json_atomic(&path(d, id), &seed) {
            eprintln!("Cannot save previous release: {e}");
        }
    }
}
pub fn needs_snapshot(d: &DataDirs, id: &str) -> bool {
    read(d, id).is_ok_and(|r| r.problem.is_none())
}
pub(super) fn has_record(d: &DataDirs, id: &str) -> bool {
    path(d, id).exists()
}
pub(super) fn update(
    d: &DataDirs,
    id: &str,
    state: &State,
    latest: Option<&ModVersion>,
) -> SourceReview {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(mut r) = read(d, id) else {
        return SourceReview::default();
    };
    if state.checked {
        r.observe(state, latest);
        if let Err(e) = write_json_atomic(&path(d, id), &r) {
            eprintln!("Cannot save source review: {e}");
        }
    } else if r.problem.is_none() {
        r.change(state.info.or_else(|| state.error.as_ref().map(Error::kind)))
    }
    r
}

/// Only the release feed can authorize the result. Auxiliary metadata never supplies a download.
fn detail(
    http: &dyn Http,
    d: &DataDirs,
    p: &Repo,
    s: &str,
    suffix: &str,
    policy: Policy,
) -> Response<GhRelease> {
    let url = p.api(suffix);
    let urls = [url.clone()];
    let mut e = repository_endpoint(d, p, s, "detail", &urls, HOUR);
    e.legacy = None;
    e.read(http, policy, |r| {
        let row: GhRelease =
            serde_json::from_str(&r.body).map_err(|_| Error::invalid_response(&url))?;
        if row.draft || row.tag_name.is_empty() {
            return Err(Error::invalid_response(&url));
        }
        Ok(row)
    })
}

pub(super) fn order(
    http: &dyn Http,
    d: &DataDirs,
    p: &Repo,
    s: &str,
    feed: &mut Response<Vec<GhRelease>>,
) {
    let Some(rows) = feed.data.as_mut() else {
        return;
    };
    let any_mod = rows
        .iter()
        .any(|r| !r.draft && !r.tag_name.starts_with("app-v"));
    let eligible = |r: &&GhRelease| !r.draft && (!any_mod || !r.tag_name.starts_with("app-v"));
    let numeric = rows
        .iter()
        .filter(eligible)
        .all(|r| crate::model::release_number(&r.tag_name).is_some());
    if !numeric && rows.iter().filter(eligible).count() > 1 {
        let mode = if feed.state.checked && feed.state.error.is_none() {
            Policy::Due
        } else {
            Policy::Snapshot
        };
        if let Some(result) = detail(http, d, p, s, "/releases/latest", mode).data {
            for row in rows.iter_mut() {
                row.designated = row.tag_name == result.tag_name;
            }
        }
    }
    rows.sort_by_cached_key(|r| {
        std::cmp::Reverse((
            numeric.then(|| crate::model::release_number(&r.tag_name)),
            r.designated,
            r.published_at.clone(),
        ))
    });
}

pub(super) fn absent(
    http: &dyn Http,
    d: &DataDirs,
    p: &Repo,
    s: &str,
    tag: &str,
    rows: &[GhRelease],
    build: Option<&str>,
) -> Option<bool> {
    if let Some(row) = rows.iter().find(|r| !r.draft && r.tag_name == tag) {
        return Some(crate::framework_online::select_release(p, row, build).is_none());
    }
    if rows.len() < 15 {
        return Some(true);
    }
    if matches!(tag, "." | "..") {
        return None;
    }
    let mut url = reqwest::Url::parse("https://example.org/releases/tags").ok()?;
    url.path_segments_mut().ok()?.push(tag);
    let result = detail(http, d, p, s, url.path(), Policy::Force);
    match result.state.error {
        Some(e) if e.kind() == "not_found" => Some(true),
        Some(_) => None,
        None => result
            .data
            .filter(|r| r.tag_name == tag)
            .map(|r| crate::framework_online::select_release(p, &r, build).is_none()),
    }
}
