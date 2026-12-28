//! Per-game installation observations. Tracking never grants ownership of a game file.
use crate::crypto::sha256_file;
use crate::frameworks::plain;
use crate::paths::{Roots, check_relative};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

mod conflict_review;
mod evidence;
pub mod review;
pub use conflict_review::InstallationConflict;
pub(crate) mod snapshot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub roots: Roots,
    pub game: Option<PathBuf>,
    pub(crate) extra: Vec<(String, PathBuf)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct InstallFile {
    pub path: String,
    pub from: Option<String>,
    pub sha256: Option<String>,
    pub previous_sha256: Option<String>,
    pub size: u64,
    pub change: String,
    pub shared: bool,
    pub selected: bool,
    pub linkable: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Record {
    pub id: String,
    pub name: String,
    pub project: Option<String>,
    pub version: Option<String>,
    pub method: String,
    pub installer: Option<String>,
    pub package_id: Option<String>,
    pub started_at: Option<String>,
    pub installed_at: Option<String>,
    pub recorded_at: Option<String>,
    pub source: String,
    pub confidence: String,
    pub files: Vec<InstallFile>,
    pub warnings: Vec<String>,
    pub current: String,
    pub previous_version: Option<String>,
    /// Required manifest entries for the reported release. Informational
    /// companions and shared libraries cannot attest to a project on their own.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub verification_files: Vec<String>,
}

fn allowed(scope: &Scope, token: &str) -> Option<PathBuf> {
    let (prefix, rel) = token.split_once('/')?;
    if rel.is_empty() || rel.len() > 4096 || check_relative(rel).is_err() {
        return None;
    }
    let lower = rel.to_ascii_lowercase();
    let top = lower.split('/').next()?;
    let root = match prefix {
        "{mods}" => &scope.roots.mods,
        "{exe}"
            if snapshot::loader(&lower)
                || matches!(
                    top,
                    "scripts" | "plugins" | "tools" | "profiles" | "sdk" | "mods"
                ) =>
        {
            &scope.roots.exe
        }
        "{game}" => {
            let pack = lower.strip_prefix("pack/wardrobe")?.split_once('/')?.0;
            if pack.len() != 3 || !pack.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            scope.game.as_ref()?
        }
        _ => {
            return scope.extra.iter().find_map(|(name, root)| {
                Some(root.join(token.strip_prefix(name)?.strip_prefix('/')?))
            });
        }
    };
    Some(root.join(rel))
}

pub fn resolve(scope: &Scope, token: &str) -> Option<PathBuf> {
    allowed(scope, token).filter(|p| plain(p, false))
}

pub fn hash(scope: &Scope, token: &str) -> Option<(String, u64)> {
    let file = resolve(scope, token)?;
    let before = file.metadata().ok()?;
    if before.len() > 2 * 1024 * 1024 * 1024 {
        return None;
    }
    let digest = sha256_file(&file).ok()?;
    let after = file.metadata().ok()?;
    (before.len() == after.len() && before.modified().ok() == after.modified().ok())
        .then_some((digest, after.len()))
}

use crate::{
    Error, Result,
    config::{Install, write_json_atomic},
    crypto::sha256_bytes,
    forge::Repo,
    manage::{Method, ModLink, ProjectFile},
    repositories::RepositoryLinks,
    session::Session,
};
use chrono::Utc;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

fn invalid(reason: &str) -> Error {
    Error::Invalid(reason.into())
}
fn now() -> String {
    Utc::now().to_rfc3339()
}

impl Scope {
    fn active(s: &Session, id: &str) -> Result<Self> {
        let builds = s.builds_offline();
        let t = s.target(&builds, None)?;
        if t.install.id != id || Install::id_for(&t.install.exe) != id {
            return Err(invalid("The active game changed. Rescan and try again."));
        }
        Self::for_target(s, t)
    }

    fn for_target(s: &Session, t: crate::engine::Target<'_>) -> Result<Self> {
        crate::ownership::check_target(t)?;
        let game = crate::locations::game_dir(s, t.install);
        Ok(Self {
            roots: t.roots(),
            game,
            extra: crate::inventory::tracking_roots(s, t)?,
        })
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StartStep {
    Validating,
    Snapshot,
    Watching,
}

#[derive(Deserialize)]
#[serde(tag = "kind", content = "relative", rename_all = "snake_case")]
pub enum TrackingFolder {
    Stage(String),
    Runner,
    Mods,
    Additional,
    Plugins,
    Scripts,
    ModsShvi,
    AdditionalShvi,
    PluginsShvi,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Draft {
    pub name: String,
    pub project: Option<String>,
    pub version: Option<String>,
    pub method: String,
    pub installer: Option<String>,
    pub package_id: Option<String>,
}

impl Draft {
    fn validated(mut self) -> Result<Self> {
        self.name = self.name.trim().to_owned();
        self.version = self
            .version
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());
        for (value, max) in [
            (Some(&self.name), 200),
            (self.version.as_ref(), 100),
            (self.project.as_ref(), 2048),
            (self.installer.as_ref(), 4096),
        ] {
            if value.is_some_and(|v| v.len() > max || v.chars().any(char::is_control)) {
                return Err(invalid("Check the installation details."));
            }
        }
        if self.name.is_empty()
            || self
                .installer
                .as_deref()
                .is_some_and(|v| check_relative(v).is_err())
            || !matches!(
                self.method.as_str(),
                "bat" | "cmd" | "exe" | "manual" | "archive" | "ps1" | "msi" | "script" | "unknown"
            )
        {
            return Err(invalid(
                "Check the installation name, version, method and installer filename.",
            ));
        }
        if let Some(url) = self.project.as_ref() {
            self.project = Some(
                Repo::source_page(url)
                    .ok_or_else(|| invalid("Choose a GitHub or GTA Hub project."))?
                    .web(),
            )
        }
        Ok(self)
    }
}

#[derive(Clone, Default, Debug, Serialize)]
pub struct InstallationReport {
    pub checks: Vec<review::ProjectReview>,
    pub reviews: review::ReviewBook,
    pub findings: Vec<Record>,
    pub history: Vec<Record>,
    pub warnings: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct History {
    schema: u32,
    install_id: String,
    records: Vec<Record>,
}

fn history_file(s: &Session, id: &str) -> PathBuf {
    s.dirs
        .home
        .join("installation-history")
        .join(format!("{id}.json"))
}

pub(crate) fn previous(s: &Session, id: &str) -> Result<Vec<Record>> {
    Ok(history(s, id)?.records)
}
fn history(s: &Session, id: &str) -> Result<History> {
    let file = history_file(s, id);
    match file.try_exists() {
        Ok(false) => {
            return Ok(History {
                schema: 1,
                install_id: id.into(),
                records: vec![],
            });
        }
        Ok(true) if plain(&file, false) => {}
        _ => return Err(invalid("Unable to safely read installation history.")),
    }
    let bytes = fs::read(&file).map_err(|_| invalid("Cannot read installation history."))?;
    let h: History = serde_json::from_slice(&bytes)
        .map_err(|_| invalid("Invalid installation history. The original file was preserved."))?;
    if h.schema != 1 || h.install_id != id {
        return Err(invalid(
            "This installation history belongs to a different game or version.",
        ));
    }
    Ok(h)
}

fn save_history(s: &Session, h: &History) -> Result<()> {
    let file = history_file(s, &h.install_id);
    let dir = file.parent().unwrap();
    if (dir.symlink_metadata().is_ok() && !plain(dir, true))
        || file
            .with_extension("tmp")
            .symlink_metadata()
            .is_ok_and(|_| !plain(&file.with_extension("tmp"), false))
    {
        return Err(invalid("Unsafe history folder or temporary file."));
    }
    write_json_atomic(&file, h)
}

fn key(links: &[RepositoryLinks], project: &str) -> String {
    RepositoryLinks::primary_for(links, project).to_ascii_lowercase()
}

pub(crate) fn project_key(r: &Record, links: &[RepositoryLinks]) -> String {
    r.project
        .as_deref()
        .map(|p| key(links, p))
        .unwrap_or_else(|| format!("name:{}", r.name.to_lowercase()))
}

fn identity(r: &Record) -> String {
    // No clock-based identity for a rescan of the same installation.
    let files: BTreeMap<_, _> = r
        .files
        .iter()
        .map(|f| {
            (
                f.path.to_lowercase(),
                (&f.sha256, &f.previous_sha256, &f.change, &f.from),
            )
        })
        .collect();
    sha256_bytes(
        &serde_json::to_vec(&(
            &r.project,
            &r.name,
            &r.version,
            &r.method,
            &r.installer,
            &r.installed_at,
            &r.started_at,
            &r.source,
            files,
        ))
        .unwrap(),
    )
}

fn binary(p: &str) -> bool {
    let lower = p.to_ascii_lowercase();
    matches!(
        lower.trim_end_matches(".off").rsplit('.').next(),
        Some("dll" | "asi" | "luau")
    )
}
fn common(p: &str) -> bool {
    let p = p.to_ascii_lowercase();
    let file = p.trim_end_matches(".off").rsplit('/').next().unwrap_or("");
    matches!(
        file,
        "uikit.dll" | "vicehook.dll" | "scripthookvi.dll" | "xinput1_4.dll"
    ) || p.starts_with("{mods}/fonts/")
}

fn actual(
    scope: &Scope,
    token: &str,
    cache: &mut BTreeMap<String, Option<String>>,
) -> Option<String> {
    cache
        .entry(token.to_lowercase())
        .or_insert_with(|| hash(scope, token).map(|v| v.0))
        .clone()
}

fn current(r: &Record, scope: &Scope, cache: &mut BTreeMap<String, Option<String>>) -> String {
    let mut counts = [0; 3];
    for f in &r.files {
        let Some(expected) = f.sha256.as_deref() else {
            continue;
        };
        let pos = match actual(scope, &f.path, cache) {
            Some(value) if value.eq_ignore_ascii_case(expected) => 0,
            Some(_) => 1,
            None => 2,
        };
        counts[pos] += 1;
    }
    match counts {
        [0, 0, 0] => "unknown",
        [_, changed, _] if changed > 0 => "changed",
        [0, 0, _] => "missing",
        [_, 0, 0] => "current",
        _ => "partial",
    }
    .into()
}

fn inventory(s: &Session) -> Result<Vec<crate::manage::ManagedItem>> {
    let catalog = crate::catalog::Catalog {
        builds: s.builds_offline(),
        mods: vec![],
        problems: vec![],
        offline: true,
        generated: None,
    };
    s.manage_scan(s.target(&catalog.builds, None)?, &catalog)
}

// A package receipt supplies a release tag only when the installed filename,
// digest and repository identify exactly one release. It cannot date an install.
fn receipt_findings(
    s: &Session,
    files: &[crate::manage::ManagedItem],
    scope: &Scope,
    report: &mut InstallationReport,
) {
    let links = s.config.repositories();
    let known: BTreeSet<_> = report
        .findings
        .iter()
        .filter(|r| r.confidence == "verified")
        .map(|r| project_key(r, &links))
        .collect();
    let payloads = crate::packages::payload_matches(&s.dirs);
    let mut groups: BTreeMap<String, Record> = BTreeMap::new();
    for file in files {
        if !file.enabled || file.changed || common(&file.path) {
            continue;
        }
        let Some(hash) = file.sha256.as_ref() else {
            continue;
        };
        let hits: BTreeSet<_> = payloads
            .iter()
            .filter(|p| {
                p.filename.eq_ignore_ascii_case(&file.name) && p.sha256.eq_ignore_ascii_case(hash)
            })
            .filter_map(|p| Some((key(&links, p.project.as_deref()?), p.version.clone())))
            .collect();
        if hits.len() != 1 {
            continue;
        }
        let (id, version) = hits.into_iter().next().unwrap();
        if known.contains(&id)
            || file
                .project_link
                .as_ref()
                .or(file.link.as_ref())
                .is_some_and(|l| key(&links, &l.url) != id)
        {
            continue;
        }
        let Some(url) = payloads
            .iter()
            .filter_map(|p| p.project.as_deref())
            .find(|p| key(&links, p) == id)
        else {
            continue;
        };
        let Some(repo) = Repo::source_page(url) else {
            continue;
        };
        let record = groups.entry(id).or_insert_with(|| Record {
            name: repo.name.clone(),
            project: Some(repo.web()),
            version: Some(version.clone()),
            method: "unknown".into(),
            source: "Package receipt · SHA-256".into(),
            confidence: "verified".into(),
            ..Default::default()
        });
        if record.version.as_ref() != Some(&version) {
            record.version = None;
            record.confidence = "unconfirmed".into();
        }
        record.files.push(InstallFile {
            path: file.path.clone(),
            sha256: Some(hash.clone()),
            change: "present".into(),
            size: resolve(scope, &file.path)
                .and_then(|p| p.metadata().ok())
                .map_or(0, |m| m.len()),
            selected: true,
            ..Default::default()
        });
    }
    for (k, mut record) in groups {
        // A Wardrobe helper may remain after uninstall, or be identical
        // across releases. Only the project's main ASI can establish its tag.
        if record.files.iter().any(|file| {
            matches!(
                file.path.to_ascii_lowercase().rsplit('/').next(),
                Some("0-wardrobestudiorow.asi" | "wardrobestudioarchives.dll")
            )
        }) {
            let Some(primary) = record.files.iter().find(|file| {
                file.path
                    .to_ascii_lowercase()
                    .ends_with("/wardrobestudio.asi")
            }) else {
                continue;
            };
            record.verification_files.push(primary.path.clone());
        }
        if record.confidence == "verified" {
            report.findings.retain(|r| {
                !(project_key(r, &links) == k
                    && r.confidence != "verified"
                    && r.files.iter().all(|f| {
                        record
                            .files
                            .iter()
                            .any(|m| m.path.eq_ignore_ascii_case(&f.path))
                    }))
            });
        }
        report.findings.push(record);
    }
}

fn owners(records: &[Record], links: &[RepositoryLinks]) -> BTreeMap<String, BTreeSet<String>> {
    let mut by_path: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for r in records {
        let key = project_key(r, links);
        for f in &r.files {
            if f.sha256.is_some() && f.selected {
                by_path
                    .entry(f.path.to_lowercase())
                    .or_default()
                    .insert(key.clone());
            }
        }
    }
    by_path
}

pub fn report(s: &Session, id: &str) -> Result<InstallationReport> {
    report_with_inventory(s, id, &inventory(s)?)
}

pub(crate) fn report_with_inventory(
    s: &Session,
    id: &str,
    rows: &[crate::manage::ManagedItem],
) -> Result<InstallationReport> {
    let scope = Scope::active(s, id)?;
    report_in_scope(s, id, rows, scope)
}

pub(crate) fn report_for_target(
    s: &Session,
    target: crate::engine::Target<'_>,
    rows: &[crate::manage::ManagedItem],
) -> Result<InstallationReport> {
    let scope = Scope::for_target(s, target)?;
    report_in_scope(s, &target.install.id, rows, scope)
}

fn report_in_scope(
    s: &Session,
    id: &str,
    rows: &[crate::manage::ManagedItem],
    scope: Scope,
) -> Result<InstallationReport> {
    let links = s.config.repositories();
    let mut report = InstallationReport {
        findings: evidence::discover(s, &scope),
        ..Default::default()
    };
    match history(s, id) {
        Ok(h) => report.history = h.records,
        Err(e) => report.warnings.push(e.to_string()),
    }
    receipt_findings(s, rows, &scope, &mut report);
    // Evidence files have already been read on this scan. Reuse their
    // digests when checking confirmed history, especially large asset packs.
    let mut checked: BTreeMap<_, _> = rows
        .iter()
        .filter(|f| f.enabled && f.sha256.is_some())
        .map(|f| (f.path.to_lowercase(), f.sha256.clone()))
        .collect();
    checked.extend(
        report
            .findings
            .iter()
            .flat_map(|r| &r.files)
            .filter(|f| f.sha256.is_some())
            .map(|f| (f.path.to_lowercase(), f.sha256.clone())),
    );
    let mut seen = BTreeSet::new();
    for r in &mut report.history {
        let k = project_key(r, &links);
        r.current = if !seen.insert(k) {
            "superseded".into()
        } else {
            current(r, &scope, &mut checked)
        };
    }
    match review::load(s, id) {
        Ok(book) => report.reviews = book,
        Err(e) => report.warnings.push(e.to_string()),
    }
    review::inspect(&scope, &mut report, &mut checked, &links);
    let known = owners(&report.history, &links);
    for r in &mut report.findings {
        let k = project_key(r, &links);
        r.id = identity(r);
        r.previous_version = report
            .history
            .iter()
            .find(|old| project_key(old, &links) == k && old.version != r.version)
            .and_then(|r| r.version.clone());
        for f in &mut r.files {
            f.shared |= common(&f.path)
                || known
                    .get(&f.path.to_lowercase())
                    .is_some_and(|set| set.iter().any(|p| *p != k));
        }
    }
    report.findings.retain(|r| {
        !report.history.iter().any(|h| {
            h.current == "current"
                && (h.id == r.id
                    || ((h.version == r.version
                        || (h.confidence == "manual"
                            && h.source == r.source
                            && h.installed_at == r.installed_at))
                        && project_key(h, &links) == project_key(r, &links)
                        && r.files.iter().any(|f| f.selected)
                        && r.files.iter().filter(|f| f.selected).all(|f| {
                            h.files.iter().any(|p| {
                                p.path.eq_ignore_ascii_case(&f.path) && p.sha256 == f.sha256
                            })
                        })))
        })
    });
    Ok(report)
}

#[derive(Clone, Debug, Serialize)]
pub struct TrackingState {
    pub phase: &'static str,
    pub record: Option<Record>,
    pub events: u64,
    pub conflicts: Vec<InstallationConflict>,
    pub review_token: Option<String>,
}

struct Active {
    id: String,
    scope: Scope,
    record: Record,
    events: Arc<AtomicU64>,
    watching: Option<(snapshot::Snapshot, snapshot::Watch)>,
    correcting: bool,
    before: Option<crate::inventory::Inventory>,
    conflicts: Vec<InstallationConflict>,
    stamp: Option<String>,
}

#[derive(Default)]
pub struct Tracker {
    active: Option<Active>,
}

impl Tracker {
    pub fn idle(&self) -> Result<()> {
        if self.active.is_some() {
            return Err(invalid(
                "Finish or discard the current installation review before continuing.",
            ));
        }
        Ok(())
    }
    fn active(&self, id: &str) -> Result<&Active> {
        self.active
            .as_ref()
            .filter(|a| a.id == id)
            .ok_or_else(|| invalid("No matching installation session."))
    }
    pub fn state(&self, id: &str) -> Result<TrackingState> {
        if self.active.is_none() {
            return Ok(TrackingState {
                phase: "idle",
                record: None,
                events: 0,
                conflicts: vec![],
                review_token: None,
            });
        }
        let a = self.active(id)?;
        Ok(TrackingState {
            phase: if a.watching.is_some() {
                "watching"
            } else {
                "review"
            },
            record: Some(a.record.clone()),
            conflicts: a.conflicts.clone(),
            review_token: a
                .stamp
                .clone()
                .filter(|_| a.conflicts.iter().any(|c| c.change != "existing")),
            events: a.events.load(Ordering::Relaxed),
        })
    }
    pub fn cancel(&mut self, id: &str) -> Result<TrackingState> {
        self.active(id)?;
        self.active = None;
        self.state(id)
    }
    pub fn start(
        &mut self,
        s: &Session,
        id: &str,
        draft: Draft,
        notify: Arc<dyn Fn(u64) + Send + Sync>,
    ) -> Result<TrackingState> {
        self.start_with_progress(s, id, draft, notify, |_| {})
            .map(|(state, _)| state)
    }

    pub fn start_with_progress(
        &mut self,
        s: &Session,
        id: &str,
        draft: Draft,
        notify: Arc<dyn Fn(u64) + Send + Sync>,
        step: impl Fn(StartStep),
    ) -> Result<(TrackingState, Option<crate::packages::StageInspection>)> {
        step(StartStep::Validating);
        self.idle()?;
        let scope = Scope::active(s, id)?;
        let d = draft.validated()?;
        let inspection = if let Some(pkg_id) = &d.package_id {
            let packages = s.packages();
            let pkg = packages
                .iter()
                .find(|p| p.id == *pkg_id && p.inspection.is_some())
                .ok_or_else(|| invalid("The staged package changed. Rescan and try again."))?;
            if let Some(name) = d.installer.as_deref()
                && !pkg
                    .inspection
                    .as_ref()
                    .unwrap()
                    .installers
                    .iter()
                    .any(|p| p.eq_ignore_ascii_case(name))
            {
                return Err(invalid(
                    "Choose an installer from the current staged package.",
                ));
            }
            pkg.inspection.clone()
        } else {
            None
        };
        step(StartStep::Snapshot);
        let initial = conflict_review::capture(s, id)?;
        let before = snapshot::capture(&scope)?;
        step(StartStep::Watching);
        let events = Arc::new(AtomicU64::new(0));
        let counter = events.clone();
        let watcher = snapshot::Watch::start(
            &scope,
            Arc::new(move |n| {
                counter.store(n, Ordering::Relaxed);
                notify(n)
            }),
        );
        let started = now();
        let mut r = Record {
            name: d.name,
            project: d.project,
            version: d.version,
            method: d.method,
            installer: d.installer,
            package_id: d.package_id,
            source: "Tracked installation".into(),
            confidence: "unconfirmed".into(),
            started_at: Some(started),
            warnings: before.warnings.clone(),
            ..Default::default()
        };
        r.warnings.extend(watcher.warnings());
        r.id = identity(&r);
        let links = s.config.repositories();
        let k = project_key(&r, &links);
        r.previous_version = history(s, id)?
            .records
            .into_iter()
            .find(|old| project_key(old, &links) == k)
            .and_then(|old| old.version);
        if r.previous_version.is_none() && r.project.is_some() {
            // Existing saves and matching primary files can predate tracking.
            r.previous_version = inventory(s)?
                .iter()
                .filter(|f| !f.changed && !common(&f.path))
                .find_map(|f| {
                    let link = f.project_link.as_ref().or(f.link.as_ref())?;
                    (key(&links, &link.url) == k)
                        .then(|| link.version.clone().or_else(|| f.installed_version.clone()))
                        .flatten()
                });
        }
        if r.previous_version.is_none() && r.project.is_some() {
            r.previous_version = report(s, id)?
                .checks
                .into_iter()
                .find(|c| {
                    c.project == k
                        && !c.incomplete
                        && c.files.iter().any(|f| !f.shared && f.change == "verified")
                })
                .and_then(|c| c.version);
        }
        self.active = Some(Active {
            id: id.into(),
            scope,
            record: r,
            events,
            watching: Some((before, watcher)),
            correcting: false,
            before: Some(initial),
            conflicts: vec![],
            stamp: None,
        });
        Ok((self.state(id)?, inspection))
    }

    /// Resolve a folder for the live session. Webview input cannot escape a
    /// validated stage or configured game location.
    pub fn ready_folder(
        &self,
        s: &Session,
        id: &str,
        record_id: &str,
        target: TrackingFolder,
    ) -> Result<PathBuf> {
        let active = self.active(id)?;
        if active.record.id != record_id || active.watching.is_none() {
            return Err(invalid("This installation is no longer being tracked."));
        }
        let locations = crate::locations::current(s, id)?;
        let path = match target {
            TrackingFolder::Stage(relative) => {
                let pkg = active
                    .record
                    .package_id
                    .as_deref()
                    .ok_or_else(|| invalid("This installation has no staged package."))?;
                let root = s.package_folder(pkg, crate::packages::Folder::Staging)?;
                if relative.len() > 4096 || check_relative(&relative).is_err() {
                    return Err(invalid("The staged folder could not be verified."));
                }
                root.join(relative)
            }
            TrackingFolder::Additional | TrackingFolder::AdditionalShvi => {
                let root = locations
                    .additional
                    .ok_or_else(|| invalid("The additional mods folder is unavailable."))?;
                if matches!(target, TrackingFolder::AdditionalShvi) {
                    root.join("shvi").join("plugins")
                } else {
                    root
                }
            }
            TrackingFolder::Runner => locations.folder("runner")?,
            TrackingFolder::Mods => locations.folder("mods")?,
            TrackingFolder::Plugins => locations.folder("plugins")?,
            TrackingFolder::Scripts => locations.folder("scripts")?,
            TrackingFolder::ModsShvi => locations.folder("mods")?.join("shvi").join("plugins"),
            TrackingFolder::PluginsShvi => {
                locations.folder("plugins")?.join("shvi").join("plugins")
            }
        };
        if !path.is_absolute()
            || path.parent().is_none()
            || path.to_string_lossy().starts_with(r"\\")
            || path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
            || !plain(&path, true)
        {
            return Err(invalid(
                "Choose an existing local folder without links or junctions.",
            ));
        }
        Ok(path)
    }
}

// Do not let a user's choice of a project make an unrelated replacement or a
// moved plugin look like a verified member of the installation.
fn review_files(s: &Session, r: &mut Record, history: &[Record]) -> Result<()> {
    let linked = inventory(s)?;
    let repos = s.config.repositories();
    let ownership = owners(history, &repos);
    let project = project_key(r, &repos);
    let mut conflicts = 0;
    for f in &mut r.files {
        let item = linked.iter().find(|m| m.path.eq_ignore_ascii_case(&f.path));
        let other = ownership
            .get(&f.path.to_lowercase())
            .is_some_and(|set| set.iter().any(|p| *p != project))
            || item
                .and_then(|m| m.project_link.as_ref().or(m.link.as_ref()))
                .is_some_and(|link| key(&repos, &link.url) != project);
        f.shared |= other || common(&f.path);
        f.linkable = r.source != "Verified reinstall"
            && !f.shared
            && !matches!(f.change.as_str(), "moved" | "removed" | "missing")
            && f.sha256.is_some()
            && item.is_some_and(|m| m.sha256 == f.sha256 && m.enabled);
        if other {
            f.selected = false;
            conflicts += 1;
        }
    }
    if conflicts > 0 {
        r.warnings.push(format!("{conflicts} file(s) already associated with another project. Their links will stay unchanged."))
    }
    Ok(())
}

impl Tracker {
    pub fn finish(&mut self, s: &Session, id: &str) -> Result<TrackingState> {
        let a = self.active(id)?;
        let (before, watcher) = a
            .watching
            .as_ref()
            .ok_or_else(|| invalid("This installation is already in review."))?;
        if Scope::active(s, id)? != a.scope {
            return Err(invalid(
                "The game folders changed. Discard this tracking session.",
            ));
        }
        let after = snapshot::capture(&a.scope)?;
        let mut r = a.record.clone();
        r.files = snapshot::diff(before, &after);
        r.warnings.extend(after.warnings);
        r.warnings.extend(watcher.warnings());
        r.warnings.sort();
        r.warnings.dedup();
        r.installed_at = Some(now());
        let report = report(s, id)?;
        let links = s.config.repositories();
        let project = project_key(&r, &links);
        let finding = report.findings.iter().find(|h| {
            h.confidence == "verified"
                && project_key(h, &links) == project
                && h.files.iter().any(|f| {
                    f.selected
                        && !f.shared
                        && binary(&f.path)
                        && r.files.iter().any(|d| {
                            d.path.eq_ignore_ascii_case(&f.path)
                                && d.sha256 == f.sha256
                                && d.change != "moved"
                        })
                })
        });
        let mut verified = false;
        for f in &mut r.files {
            if !matches!(f.change.as_str(), "added" | "modified") {
                continue;
            }
            if let Some(hit) = finding.and_then(|h| {
                h.files.iter().find(|hit| {
                    hit.selected && hit.path.eq_ignore_ascii_case(&f.path) && hit.sha256 == f.sha256
                })
            }) {
                f.selected = true;
                f.shared |= hit.shared;
                verified |= !f.shared && binary(&f.path);
            }
        }
        if let Some(h) = finding.filter(|h| {
            verified
                && h.verification_files.iter().all(|required| {
                    r.files
                        .iter()
                        .any(|f| f.selected && f.path.eq_ignore_ascii_case(required))
                })
        }) {
            r.source = format!("Tracked installation · {}", h.source);
            r.version.clone_from(&h.version);
            r.verification_files.clone_from(&h.verification_files);
            r.confidence = "verified".into();
        } else if !r.files.is_empty() {
            r.confidence = "detected".into();
        }
        review::unchanged(s, &mut r, &report);
        if r.files.is_empty() {
            r.warnings
                .push("No changes found in the monitored folders.".into())
        }
        review_files(s, &mut r, &report.history)?;
        let current = conflict_review::capture(s, id)?;
        let before = a
            .before
            .as_ref()
            .ok_or_else(|| invalid("Missing inventory at start."))?;
        let conflicts = conflict_review::compare(before, &current);
        for item in &conflicts {
            if item.change == "existing" {
                continue;
            }
            for f in &mut r.files {
                if f.path.eq_ignore_ascii_case(&item.extra)
                    || (matches!(item.change.as_str(), "both" | "incomplete")
                        && f.path.eq_ignore_ascii_case(&item.original))
                {
                    f.selected = false;
                    f.linkable = false;
                }
            }
        }
        if !before.warnings.is_empty() || !current.warnings.is_empty() {
            r.warnings.push(
                "Loader check incomplete. Review the active folders before linking files.".into(),
            );
        }
        let stamp = conflict_review::stamp(s, id, &current)?;
        let a = self.active.as_mut().unwrap();
        a.conflicts = conflicts;
        a.stamp = Some(stamp);
        a.record = r;
        a.watching = None;
        self.state(id)
    }

    pub fn review(&mut self, s: &Session, id: &str, record_id: &str) -> Result<TrackingState> {
        self.idle()?;
        let scope = Scope::active(s, id)?;
        let report = report(s, id)?;
        let found = report.findings.iter().find(|r| r.id == record_id);
        let mut r = found
            .or_else(|| report.history.iter().find(|r| r.id == record_id))
            .cloned()
            .ok_or_else(|| invalid("This finding changed. Rescan before reviewing it."))?;
        let correcting = found.is_none();
        if correcting && r.current != "current" {
            return Err(invalid(
                "Only current installations can be corrected. Review the latest files instead.",
            ));
        }
        review_files(s, &mut r, &report.history)?;
        self.active = Some(Active {
            id: id.into(),
            scope,
            record: r,
            events: Arc::new(AtomicU64::new(0)),
            watching: None,
            correcting,
            before: None,
            conflicts: vec![],
            stamp: None,
        });
        self.state(id)
    }

    /// Keep cleanup tied to the committed installation. Correcting an old
    /// history entry is an edit, and cannot authorize deleting package files.
    pub fn save_with_retention(
        &mut self,
        s: &Session,
        id: &str,
        choice: Confirmation,
        reviewed: Option<&str>,
    ) -> Result<SavedInstallation> {
        let active = self.active(id)?;
        let should_clean = !active.correcting && active.record.started_at.is_some();
        let record = self.save_reviewed(s, id, choice, reviewed)?;
        let installed = record.source == "Verified reinstall"
            || record.files.iter().any(|file| {
                file.sha256.is_some() && matches!(file.change.as_str(), "added" | "modified")
            });
        let retention = if should_clean && installed {
            s.retain_installed_releases(&record)
        } else {
            Default::default()
        };
        Ok(SavedInstallation { record, retention })
    }

    pub fn save(&mut self, s: &Session, id: &str, choice: Confirmation) -> Result<Record> {
        self.save_reviewed(s, id, choice, None)
    }
    pub fn save_reviewed(
        &mut self,
        s: &Session,
        id: &str,
        choice: Confirmation,
        reviewed: Option<&str>,
    ) -> Result<Record> {
        let a = self.active(id)?;
        if a.watching.is_some() || a.record.id != choice.id || Scope::active(s, id)? != a.scope {
            return Err(invalid(
                "The review or game changed. Please start the review again.",
            ));
        }
        if let Some(stamp) = &a.stamp {
            if a.conflicts.iter().any(|c| c.change != "existing")
                && reviewed != Some(stamp.as_str())
            {
                return Err(invalid("Review the new loader conflicts before saving."));
            }
            let current = conflict_review::capture(s, id)?;
            if conflict_review::stamp(s, id, &current)? != *stamp {
                return Err(invalid(
                    "The files or loader configuration changed. Discard this review and rescan.",
                ));
            }
        }
        let d = choice.draft.validated()?;
        let paths: BTreeSet<_> = choice.paths.into_iter().map(|p| p.to_lowercase()).collect();
        let mut r = a.record.clone();
        if r.source == "Verified reinstall"
            && !a.correcting
            && (choice.link
                || paths.len() != r.files.len()
                || d.version != r.version
                || d.project != r.project
                || d.package_id != r.package_id)
        {
            return Err(invalid(
                "Save a verified reinstall only for the checked release and files.",
            ));
        }
        if a.correcting {
            r.previous_version.clone_from(&r.version);
        }
        if d.name != r.name
            || d.project != r.project
            || d.version != r.version
            || d.method != r.method
            || d.installer != r.installer
            || r.confidence != "verified"
        {
            r.confidence = "manual".into();
        }
        r.name = d.name;
        r.project = d.project;
        r.version = d.version;
        r.installer = d.installer;
        r.method = d.method;
        let mut h = history(s, id)?;
        let key_list = s.config.repositories();
        let original = project_key(&a.record, &key_list);
        let updated = project_key(&r, &key_list);
        let changed_project = original != updated;
        let mut project_files = vec![];
        let mut seen = 0;
        let mut originally_verified = false;
        for f in &mut r.files {
            let selected = paths.contains(&f.path.to_lowercase());
            if selected {
                seen += 1;
                if let Some(expected) = &f.sha256 {
                    if hash(&a.scope, &f.path).is_none_or(|(value, _)| value != *expected) {
                        return Err(invalid(
                            "A reviewed file changed. Discard this review and rescan.",
                        ));
                    }
                    if f.linkable && !f.shared {
                        project_files.push(ProjectFile {
                            path: f.path.clone(),
                            sha256: expected.clone(),
                        });
                    }
                } else if !absent(&a.scope, &f.path) {
                    return Err(invalid(
                        "A missing file reappeared or could not be checked. Rescan the game.",
                    ));
                }
                if let Some(from) = &f.from
                    && !absent(&a.scope, from)
                {
                    return Err(invalid("A moved file changed. Rescan the game."));
                }
                if !f.selected {
                    r.confidence = "manual".into();
                }
                originally_verified |=
                    f.selected && !f.shared && binary(&f.path) && f.sha256.is_some();
            }
            f.selected = selected;
        }
        if seen == 0 || seen != paths.len() {
            return Err(invalid("Choose files from this installation review."));
        }
        if !originally_verified
            || r.verification_files
                .iter()
                .any(|f| !paths.contains(&f.to_lowercase()))
        {
            r.confidence = "manual".into();
        }
        // A correction stays on the same project's timeline. Never include a
        // file the user did not approve, even if the manifest listed it.
        if a.correcting && changed_project {
            return Err(invalid(
                "Correct the project URL with Edit project. History corrections stay with the original project.",
            ));
        }
        r.files.retain(|f| f.selected);
        r.recorded_at = Some(now());
        r.id = identity(&r);
        // A receipt with no timestamp can return to the same bytes after
        // an intervening upgrade. Only the latest entry can be a duplicate.
        if let Some(latest) = h
            .records
            .iter()
            .find(|old| project_key(old, &key_list) == updated)
        {
            if identity(latest) == r.id {
                r.id.clone_from(&latest.id);
            } else if a.correcting || h.records.iter().any(|old| old.id == r.id) {
                r.id = sha256_bytes(format!("{}:{}", latest.id, r.id).as_bytes());
            }
        }
        let mut checked = r
            .files
            .iter()
            .map(|f| (f.path.to_lowercase(), f.sha256.clone()))
            .collect();
        r.current = current(&r, &a.scope, &mut checked);
        let existing = h.records.iter().find(|old| old.id == r.id).cloned();
        let file = history_file(s, id);
        let had_file = file
            .try_exists()
            .map_err(|_| invalid("Cannot inspect installation history."))?;
        if existing.is_none() {
            h.records.insert(0, r.clone());
            save_history(s, &h)?;
        }
        if choice.link {
            let result = link_selected(s, id, &r, project_files);
            if let Err(err) = result {
                if existing.is_none() {
                    if had_file {
                        h.records.remove(0);
                        save_history(s, &h)?;
                    } else {
                        fs::remove_file(&file).map_err(|_| {
                            invalid(
                                "Could not roll back the new history file after linking failed.",
                            )
                        })?;
                    }
                }
                return Err(err);
            }
        }
        self.active = None;
        Ok(existing.unwrap_or(r))
    }
}

#[derive(Debug, Serialize)]
pub struct SavedInstallation {
    pub record: Record,
    pub retention: crate::packages::RetentionReport,
}

#[derive(Deserialize)]
pub struct Confirmation {
    pub id: String,
    pub draft: Draft,
    pub paths: Vec<String>,
    pub link: bool,
}

fn absent(scope: &Scope, token: &str) -> bool {
    allowed(scope, token).is_some_and(|path| {
        path.symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    })
}

fn link_selected(s: &Session, id: &str, r: &Record, mut files: Vec<ProjectFile>) -> Result<()> {
    let project = r
        .project
        .as_ref()
        .ok_or_else(|| invalid("Choose a repository before linking."))?;
    if files.is_empty() {
        return Err(invalid(
            "Select at least one unshared installed mod file to link.",
        ));
    }
    let links = s.config.repositories();
    let owner = key(&links, project);
    let (members, mut installer_url) = s.installation_members(id, project)?;
    // Keep the old digest for every member outside this review. A changed
    // member will fail save_project_match's recheck instead of being adopted.
    for member in members {
        if !files
            .iter()
            .any(|f| f.path.eq_ignore_ascii_case(&member.path))
        {
            files.push(member);
        }
    }
    for item in inventory(s)? {
        let Some(link) = item.project_link.as_ref().or(item.link.as_ref()) else {
            continue;
        };
        if key(&links, &link.url) != owner {
            if files
                .iter()
                .any(|f| f.path.eq_ignore_ascii_case(&item.path))
            {
                return Err(invalid(
                    "A selected file belongs to a different project. Review it in Installations first.",
                ));
            }
            continue;
        }
        if installer_url.is_none() {
            installer_url = link.installer_url.clone()
        }
    }
    let method = match r.method.as_str() {
        "bat" => Method::Bat,
        "cmd" => Method::Cmd,
        "msi" => Method::Msi,
        "ps1" => Method::Ps1,
        "script" => Method::Script,
        "exe" => Method::Exe,
        "archive" => Method::Archive,
        "manual" => Method::Manual,
        _ => Method::Unknown,
    };
    s.save_project_match(
        id,
        project,
        &files,
        Some(ModLink {
            url: project.clone(),
            version: r.version.clone(),
            installer_url,
            method,
        }),
    )
}
