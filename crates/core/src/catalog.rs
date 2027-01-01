//! The catalog: every mod from every source, merged.
//!
//! Sources:
//! - **official**: GTA VIsta's own list, signed; refused when the signature is wrong.
//! - **registry**: another list in GTA VIsta's format. Verified when it comes with a public key.
//! - **repository**: a GitHub or GTA Hub project the user added; GTA VIsta follows its releases. Not checked by anyone,
//!   so the UI shows a clear warning and install rules are guessed from the zip.

mod cache;
#[cfg(test)]
mod refresh_tests;
pub mod review;

use cache::{DAY, Endpoint, HOUR, Policy, Record, Response, State};
use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::archive::{PackageFormat, package_format};
use crate::compat::{self, Fit};
use crate::config::{AppConfig, SourceConfig, SourceKind};
use crate::crypto;
use crate::error::{Error, Result};
use crate::forge::Repo;
use crate::model::{Asset, BuildDef, BuildsFile, Index, ModEntry, ModKind, ModVersion, Text};
use crate::net::{Fetched, Http};
use crate::paths::DataDirs;

pub const OFFICIAL_ID: &str = "official";
pub const OFFICIAL_INDEX_URLS: [&str; 2] = [
    // CI publishes the signed list to its own branch, so no bot ever writes to the reviewed main branch.
    "https://raw.githubusercontent.com/DeadshotOMEGA/GTA-VIsta-registry/published/index.json",
    "https://api.github.com/repos/DeadshotOMEGA/GTA-VIsta-registry/contents/index.json?ref=published",
];

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    /// Checked by GTA VIsta's curators (official, signed list).
    Checked,
    /// From another list whose signature matched the key the user added.
    Signed,
    /// Not checked by anyone GTA VIsta knows.
    Unverified,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CatalogMod {
    pub key: String,
    pub source_id: String,
    pub source_name: String,
    pub trust: Trust,
    pub entry: ModEntry,
    /// How well the latest version fits each known build (filled in by `load`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fit: BTreeMap<String, Fit>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SourceProblem {
    pub source_id: String,
    pub source_name: String,
    pub kind: String,
    pub detail: String,
    pub network: Option<crate::net::NetworkError>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Catalog {
    pub builds: Vec<BuildDef>,
    pub mods: Vec<CatalogMod>,
    pub problems: Vec<SourceProblem>,
    /// `true` when the official list came from the cache because the internet was not reachable.
    pub offline: bool,
    pub generated: Option<String>,
}

impl Catalog {
    pub fn get(&self, key: &str) -> Option<&CatalogMod> {
        self.mods.iter().find(|m| m.key == key)
    }

    pub fn build(&self, id: &str) -> Option<&BuildDef> {
        self.builds.iter().find(|b| b.id == id)
    }

    /// Resolves a `requires` id from a mod in `source_id`: same source first, then the official list.
    pub fn resolve_requirement(&self, source_id: &str, id: &str) -> Option<&CatalogMod> {
        self.mods
            .iter()
            .find(|m| m.source_id == source_id && m.entry.id == id)
            .or_else(|| {
                self.mods
                    .iter()
                    .find(|m| m.source_id == OFFICIAL_ID && m.entry.id == id)
            })
    }
}

/// Built-in build definitions, used until an index brings newer ones.
pub fn default_builds() -> Vec<BuildDef> {
    serde_json::from_str::<BuildsFile>(crate::DEFAULT_BUILDS)
        .map(|b| b.builds)
        .unwrap_or_default()
}

fn key_for(source_id: &str, id: &str) -> String {
    if source_id == OFFICIAL_ID {
        id.to_string()
    } else {
        format!("{source_id}/{id}")
    }
}

/// The desktop reads a snapshot first, then checks only missing/expired data.
/// Explicit checks revalidate releases and indices, keeping fresh descriptions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefreshMode {
    Snapshot,
    Due,
    Releases,
    Source(String),
    SourceDue(String),
}

impl RefreshMode {
    fn policy(&self, source: &str) -> Policy {
        match self {
            Self::Releases => Policy::Force,
            Self::Due => Policy::Due,
            Self::Source(id) if id == source => Policy::Force,
            Self::SourceDue(id) if id == source => Policy::Due,
            _ => Policy::Snapshot,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SourceStatus {
    pub review: review::SourceReview,
    pub source_id: String,
    /// Time of last successful validation (200 or 304), in Unix seconds.
    pub checked_at: Option<i64>,
    pub stale: bool,
    /// Earliest expiry across this source's endpoints. Failures use the
    /// scheduler's retry deadline instead of an already expired TTL.
    pub next_due_at: Option<i64>,
}

fn parse_index(bytes: &[u8]) -> Result<Index> {
    let index: Index =
        serde_json::from_slice(bytes).map_err(|e| Error::Invalid(format!("index: {e}")))?;
    if index.schema != crate::model::SCHEMA {
        return Err(Error::Invalid("unsupported catalog schema".into()));
    }
    if let Some(rules) = &index.framework_rules
        && let Some(problem) = rules.validate().first()
    {
        return Err(Error::Invalid(problem.clone()));
    }
    Ok(index)
}

pub(crate) fn verified_index(bytes: &[u8], signature: &str, key: &str) -> Result<Index> {
    crypto::verify(key, bytes, signature)?;
    parse_index(bytes)
}

fn official_key() -> String {
    std::env::var("GTAVISTA_OFFICIAL_KEY")
        .ok()
        .filter(|_| cfg!(debug_assertions))
        .unwrap_or_else(|| crypto::OFFICIAL_PUBLIC_KEY.to_string())
}

fn cached_index(path: &Path, key: &str) -> Option<Index> {
    let record: Record = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    verified_index(record.body.as_bytes(), record.signature.as_deref()?, key).ok()
}

pub(crate) fn verified_official_cache(dirs: &DataDirs) -> Option<Index> {
    cached_index(
        &dirs.cache().join("official-index.signed.json"),
        &official_key(),
    )
}

/// Detection and repair must never use an unverified build definition.
pub(crate) fn verified_offline_builds(dirs: &DataDirs) -> Vec<BuildDef> {
    let mut builds = default_builds();
    if let Some(cached) = verified_official_cache(dirs) {
        merge_builds(&mut builds, cached.builds);
    }
    builds
}

fn load_index(
    http: &dyn Http,
    dirs: &DataDirs,
    cache_name: &str,
    urls: &[String],
    public_key: Option<&str>,
    policy: Policy,
) -> Response<Index> {
    let signed = public_key.is_some();
    let suffix = if signed { "signed" } else { "checked" };
    Endpoint {
        path: dirs.cache().join(format!("{cache_name}.{suffix}.json")),
        legacy: (!signed).then(|| dirs.cache().join(format!("{cache_name}.json"))),
        urls,
        headers: &[],
        ttl: HOUR,
        signed,
    }
    .read(http, policy, |record| {
        let bytes = record.body.as_bytes();
        let result = match public_key {
            Some(key) => verified_index(
                bytes,
                record.signature.as_deref().ok_or(Error::BadSignature)?,
                key,
            ),
            None => parse_index(bytes),
        };
        result.map_err(|e| match e {
            Error::BadSignature => e,
            _ => Error::invalid_response(&urls[0]),
        })
    })
}

/// `index.json` -> `index.json.sig`, keeping a query string (`?ref=...`) at the end.
fn sig_url(url: &str) -> String {
    match url.split_once('?') {
        Some((path, query)) => format!("{path}.sig?{query}"),
        None => format!("{url}.sig"),
    }
}

/// The CLI keeps its explicit refresh behavior.
pub fn load(
    http: &dyn Http,
    dirs: &DataDirs,
    config: &AppConfig,
    preferred_build: Option<&str>,
) -> Catalog {
    load_with(http, dirs, config, preferred_build, RefreshMode::Releases).0
}

/// Load every enabled source, but only check endpoints requested by the caller.
/// Source errors and stale items coexist so a failed check never hides good data.
pub fn load_with(
    http: &dyn Http,
    dirs: &DataDirs,
    config: &AppConfig,
    preferred_build: Option<&str>,
    mode: RefreshMode,
) -> (Catalog, Vec<SourceStatus>) {
    let mut statuses = Vec::new();
    let mut cat = Catalog {
        builds: default_builds(),
        mods: vec![],
        problems: vec![],
        offline: false,
        generated: None,
    };

    let official_urls: Vec<String> = match &config.official_index_url {
        Some(u) => vec![u.clone()],
        None => OFFICIAL_INDEX_URLS.iter().map(|s| s.to_string()).collect(),
    };
    // Tests and local development may pin another key; release builds always use the official one.
    let official_key = official_key();
    let official = load_index(
        http,
        dirs,
        "official-index",
        &official_urls,
        Some(&official_key),
        mode.policy(OFFICIAL_ID),
    );
    cat.offline = official.state.stale();
    if let Some(index) = official.data {
        cat.generated = Some(index.generated);
        merge_builds(&mut cat.builds, index.builds);
        for m in index.mods {
            cat.mods.push(CatalogMod {
                key: key_for(OFFICIAL_ID, &m.id),
                source_id: OFFICIAL_ID.into(),
                source_name: "GTA VIsta".into(),
                trust: Trust::Checked,
                entry: m,
                fit: BTreeMap::new(),
            });
        }
    }
    statuses.push(status(
        dirs,
        &mut cat,
        OFFICIAL_ID,
        "GTA VIsta",
        official.state,
    ));

    for s in config.sources.iter().filter(|s| s.enabled) {
        let response = source_mods(http, dirs, s, preferred_build, mode.policy(&s.id));
        if let Some(mods) = response.data {
            cat.mods.extend(mods);
        }
        statuses.push(status(dirs, &mut cat, &s.id, &s.name, response.state));
    }
    let fits: Vec<BTreeMap<String, Fit>> = cat
        .mods
        .iter()
        .map(|m| {
            cat.builds
                .iter()
                .map(|b| (b.id.clone(), compat::fit(&cat, m, b)))
                .collect()
        })
        .collect();
    for (m, f) in cat.mods.iter_mut().zip(fits) {
        m.fit = f;
    }
    (cat, statuses)
}

fn status(dirs: &DataDirs, cat: &mut Catalog, id: &str, name: &str, state: State) -> SourceStatus {
    let review = review::update(
        dirs,
        id,
        &state,
        cat.mods
            .iter()
            .find(|m| m.source_id == id)
            .and_then(|m| m.entry.latest()),
    );
    if let Some(e) = &state.error
        && state.info.is_none()
    {
        cat.problems.push(SourceProblem {
            source_id: id.into(),
            source_name: name.into(),
            kind: e.kind().into(),
            detail: e.to_string(),
            network: e.network_info(),
        });
    }
    if review.missing > 0 && (state.error.is_none() || state.info.is_some()) {
        cat.problems.push(SourceProblem {
            source_id: id.into(),
            source_name: name.into(),
            kind: review.problem.clone().unwrap_or_default(),
            detail: String::new(),
            network: None,
        });
    }
    SourceStatus {
        review,
        source_id: id.into(),
        checked_at: state.checked_at,
        stale: state.stale(),
        next_due_at: state.next_due_at,
    }
}

fn merge_builds(builds: &mut Vec<BuildDef>, newer: Vec<BuildDef>) {
    for b in newer {
        if let Some(existing) = builds.iter_mut().find(|x| x.id == b.id) {
            // An older list may not know a build's family yet; keep the one we have.
            let family = existing.family.take();
            *existing = BuildDef {
                family: b.family.clone().or(family),
                ..b
            };
        } else {
            builds.push(b);
        }
    }
}

/// Download preparation must surface errors instead of acting on stale data.
pub(crate) fn load_source(
    http: &dyn Http,
    dirs: &DataDirs,
    s: &SourceConfig,
    preferred_build: Option<&str>,
) -> Result<Vec<CatalogMod>> {
    let (mods, error) = source_mods(http, dirs, s, preferred_build, Policy::Due).result()?;
    error.map_or(Ok(mods), Err)
}

fn source_mods(
    http: &dyn Http,
    dirs: &DataDirs,
    s: &SourceConfig,
    preferred_build: Option<&str>,
    policy: Policy,
) -> Response<Vec<CatalogMod>> {
    if let Some(project) = s.repository() {
        let response = repository_entry(http, dirs, &s.id, &project, preferred_build, policy);
        return Response {
            state: response.state,
            data: response.data.map(|entry| {
                vec![CatalogMod {
                    key: key_for(&s.id, &entry.id),
                    fit: BTreeMap::new(),
                    source_id: s.id.clone(),
                    source_name: project.label(),
                    trust: Trust::Unverified,
                    entry,
                }]
            }),
        };
    }
    let SourceKind::Registry { url, public_key } = &s.kind else {
        return Response {
            data: None,
            state: State {
                error: Some(Error::Invalid("unsupported source".into())),
                ..Default::default()
            },
        };
    };
    let response = load_index(
        http,
        dirs,
        &format!("src-{}", s.id),
        std::slice::from_ref(url),
        public_key.as_deref(),
        policy,
    );
    let trust = if public_key.is_some() {
        Trust::Signed
    } else {
        Trust::Unverified
    };
    Response {
        state: response.state,
        data: response.data.map(|index| {
            index
                .mods
                .into_iter()
                .map(|m| CatalogMod {
                    key: key_for(&s.id, &m.id),
                    source_id: s.id.clone(),
                    source_name: s.name.clone(),
                    trust,
                    entry: m,
                    fit: BTreeMap::new(),
                })
                .collect()
        }),
    }
}

#[derive(Deserialize)]
struct GhRepo {
    name: String,
    #[serde(default)]
    description: Option<String>,
    owner: GhOwner,
    #[serde(default)]
    license: Option<GhLicense>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    html_url: String,
}

#[derive(Deserialize)]
struct GhOwner {
    login: String,
}

#[derive(Deserialize)]
struct GhLicense {
    #[serde(default)]
    spdx_id: Option<String>,
}

#[derive(Deserialize)]
pub struct GhRelease {
    #[serde(skip)]
    pub designated: bool,
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    pub assets: Vec<GhAsset>,
}

#[derive(Deserialize, Clone)]
pub struct GhAsset {
    #[serde(default)]
    pub created_at: Option<String>,
    pub id: u64,
    pub name: String,
    pub size: u64,
    pub browser_download_url: String,
    #[serde(default)]
    pub digest: Option<String>,
    #[serde(default)]
    pub download_count: u64,
}

const GH_HEADERS: [(&str, &str); 2] = [
    ("Accept", "application/vnd.github+json"),
    ("X-GitHub-Api-Version", "2022-11-28"),
];

/// The registry tools and project preview still distinguish installable ZIPs
/// from formats that require manual staging.
pub fn pick_asset<'a>(assets: &'a [GhAsset], preferred_build: Option<&str>) -> Option<&'a GhAsset> {
    select_asset(assets, preferred_build, true)
}

/// Prefer a Windows mod archive over loose files and a separate installer.
/// Equal matches retain the author's ordering.
pub fn pick_package<'a>(
    assets: &'a [GhAsset],
    preferred_build: Option<&str>,
) -> Option<&'a GhAsset> {
    select_asset(assets, preferred_build, false)
}

fn select_asset<'a>(
    assets: &'a [GhAsset],
    preferred_build: Option<&str>,
    zip_only: bool,
) -> Option<&'a GhAsset> {
    let build = preferred_build.unwrap_or_default().to_ascii_lowercase();
    assets
        .iter()
        .filter_map(|asset| {
            let kind = package_format(&asset.name)?;
            if zip_only && kind != PackageFormat::Zip {
                return None;
            }
            let name = asset
                .name
                .to_ascii_lowercase()
                .replace("x86_64", "x64")
                .replace("x86-64", "x64");
            let words: Vec<_> = name.split(|c: char| !c.is_ascii_alphanumeric()).collect();
            let has = |tags: &[&str]| words.iter().any(|word| tags.contains(word));
            if has(&[
                "pengvin",
                "linux",
                "macos",
                "mac",
                "osx",
                "darwin",
                "android",
                "arm64",
                "aarch64",
                "x86",
                "win32",
                "source",
                "sources",
                "src",
                "sourcecode",
                "symbols",
                "pdb",
                "debug",
                "debugsymbols",
            ]) {
                return None;
            }
            let target = if build.is_empty() || name.contains(&build) {
                0
            } else if matches!(build.as_str(), "larpcity" | "larp-more-better" | "vodka")
                && has(&["larp", "larpcity"])
            {
                1
            } else if has(&["vodka", "larp", "larpcity", "victory", "darner", "clancy"]) {
                return None;
            } else {
                2
            };
            let class = match kind {
                PackageFormat::Installer => 2,
                PackageFormat::Mod => 1,
                _ => 0,
            };
            let rank = (
                class,
                target,
                !has(&["windows", "win", "win64", "x64"]),
                kind != PackageFormat::Zip,
            );
            Some((rank, asset))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, asset)| asset)
}

fn repository_endpoint<'a>(
    dirs: &DataDirs,
    project: &Repo,
    source_id: &str,
    kind: &str,
    urls: &'a [String],
    ttl: i64,
) -> Endpoint<'a> {
    let digest = crypto::sha256_bytes(urls[0].to_ascii_lowercase().as_bytes());
    Endpoint {
        path: dirs
            .cache()
            .join("repositories")
            .join(format!("{digest}.json")),
        legacy: Some(dirs.cache().join(format!("gh-{source_id}-{kind}.json"))),
        urls,
        headers: if project.is_github() {
            &GH_HEADERS
        } else {
            &[("Accept", "application/json")]
        },
        signed: false,
        ttl,
    }
}

fn parse_releases(project: &Repo, record: &Record) -> Result<Vec<GhRelease>> {
    let invalid = || Error::invalid_response(&project.api("/releases"));
    let rows: Vec<GhRelease> = serde_json::from_str(&record.body).map_err(|_| invalid())?;
    let prefix = project.release_downloads();
    let mixed = rows
        .iter()
        .any(|r| !r.draft && !r.tag_name.starts_with("app-v"));
    for release in rows
        .iter()
        .filter(|r| !r.draft && !(mixed && r.tag_name.starts_with("app-v")))
    {
        if release.tag_name.trim().is_empty()
            || release.assets.iter().any(|a| {
                package_format(&a.name).is_some()
                    && !a
                        .browser_download_url
                        .get(..prefix.len())
                        .is_some_and(|s| s.eq_ignore_ascii_case(&prefix))
            })
        {
            return Err(invalid());
        }
    }
    Ok(rows)
}

#[derive(Serialize)]
pub struct NotesPage {
    pub entries: Vec<ReleaseNote>,
    pub more: bool,
    pub stale: bool,
}
#[derive(Serialize)]
pub struct ReleaseNote {
    pub version: String,
    pub body: String,
    pub clipped: bool,
}

/// History never adds selectable releases or changes the primary feed cache.
pub fn release_notes_page(
    http: &dyn Http,
    dirs: &DataDirs,
    url: &str,
    page: u32,
    include_installer: bool,
) -> Result<NotesPage> {
    let project = Repo::source_page(url)
        .filter(|r| r.web() == url && (1..=1000).contains(&page))
        .ok_or_else(|| Error::Invalid("Check the release history request.".into()))?;
    let endpoints = [project.api(&format!("/releases?per_page=15&page={page}"))];
    let mut endpoint = repository_endpoint(dirs, &project, "history", "notes", &endpoints, HOUR);
    endpoint.legacy = None;
    // The initial page already exists in the release feed. Include its
    // assetless notes as well, without a network request on drawer open.
    let (rows, err) = if page == 1 {
        cached_releases(http, dirs, &project, RefreshMode::Snapshot)?
    } else {
        endpoint
            .read(http, Policy::Due, |r| parse_releases(&project, r))
            .result()?
    };
    let more = rows.len() >= 15;
    let entries = rows
        .into_iter()
        .filter(|row| {
            !row.draft
                && !row.tag_name.trim().is_empty()
                && (include_installer == row.tag_name.to_lowercase().starts_with("app-v"))
        })
        .map(|row| {
            let body = row.body.unwrap_or_default();
            ReleaseNote {
                version: row.tag_name,
                clipped: body.chars().nth(4000).is_some(),
                body: body.chars().take(4000).collect(),
            }
        })
        .collect();
    Ok(NotesPage {
        entries,
        more,
        stale: err.is_some(),
    })
}

fn release_feed(
    http: &dyn Http,
    dirs: &DataDirs,
    project: &Repo,
    source_id: &str,
    policy: Policy,
) -> Response<Vec<GhRelease>> {
    let url = project.api("/releases?per_page=15");
    let mut feed = repository_endpoint(
        dirs,
        project,
        source_id,
        "releases",
        std::slice::from_ref(&url),
        HOUR,
    )
    .read(http, policy, |r| parse_releases(project, r));
    review::order(http, dirs, project, source_id, &mut feed);
    feed
}

/// Project previews, Discover and framework checks all read the same release
/// feed. The optional error indicates that only older, validated data was usable.
pub fn cached_releases(
    http: &dyn Http,
    dirs: &DataDirs,
    project: &Repo,
    mode: RefreshMode,
) -> Result<(Vec<GhRelease>, Option<Error>)> {
    let id = source_from_url(&project.web(), None)?.id;
    release_feed(http, dirs, project, &id, mode.policy(&id)).result()
}

pub fn releases_checked_at(dirs: &DataDirs, project: &Repo) -> Option<i64> {
    let id = source_from_url(&project.web(), None).ok()?.id;
    let url = project.api("/releases?per_page=15");
    let endpoint = repository_endpoint(
        dirs,
        project,
        &id,
        "releases",
        std::slice::from_ref(&url),
        HOUR,
    );
    let record = Record::read(&endpoint.path, endpoint.legacy.as_deref()).ok()??;
    parse_releases(project, &record).ok()?;
    record.checked_at
}

fn repository_entry(
    http: &dyn Http,
    dirs: &DataDirs,
    source_id: &str,
    project: &Repo,
    preferred_build: Option<&str>,
    policy: Policy,
) -> Response<ModEntry> {
    let url = project.api("");
    let metadata = repository_endpoint(
        dirs,
        project,
        source_id,
        "repo",
        std::slice::from_ref(&url),
        DAY,
    )
    .read(
        http,
        if policy == Policy::Snapshot {
            policy
        } else {
            Policy::Due
        },
        |r| {
            let repo: GhRepo =
                serde_json::from_str(&r.body).map_err(|_| Error::invalid_response(&url))?;
            if repo.name.trim().is_empty() || repo.owner.login.trim().is_empty() {
                return Err(Error::invalid_response(&url));
            }
            Ok(repo)
        },
    );
    // A source that was just rejected should not make a second request.
    let release_policy = if metadata.state.error.is_some() || metadata.data.is_none() {
        Policy::Snapshot
    } else {
        policy
    };
    if release_policy != Policy::Snapshot
        && !review::has_record(dirs, source_id)
        && let Some(previous) = release_feed(http, dirs, project, source_id, Policy::Snapshot).data
        && let Some(row) = previous.iter().find(|r| {
            !r.draft
                && crate::framework_online::select_release(project, r, preferred_build).is_some()
        })
    {
        review::migrate(dirs, source_id, row);
    }
    let releases = release_feed(http, dirs, project, source_id, release_policy);
    let mut state = releases.state.combine(metadata.state);
    if state.checked
        && state.error.is_none()
        && let Some(rows) = releases.data.as_ref()
        && let Some(tag) = review::prior(dirs, source_id)
    {
        state.absent = review::absent(http, dirs, project, source_id, &tag, rows, preferred_build);
    }
    let data = metadata.data.zip(releases.data).and_then(|(repo, rows)| {
        match make_entry(project, repo, &rows, preferred_build) {
            Ok(entry) => {
                if entry.versions.is_empty() && state.error.is_none() {
                    state.info = Some(if rows.iter().all(|r| r.draft) {
                        "no_releases"
                    } else {
                        "unsupported_download"
                    });
                }
                Some(entry)
            }
            Err(e) => {
                state.error.get_or_insert(e);
                None
            }
        }
    });
    Response { state, data }
}

/// A framework update check caches releases even when the repository was never
/// added to Mod Library. Reuse the same source key and asset selector offline.
pub(crate) fn cached_runner(
    http: &dyn Http,
    dirs: &DataDirs,
    project: &Repo,
    build: &str,
    version: &str,
) -> Result<CatalogMod> {
    let source = source_from_url(&project.web(), None)?;
    let (rows, _) = cached_releases(http, dirs, project, RefreshMode::Snapshot)?;
    let mut releases = rows
        .into_iter()
        .filter(|r| !r.draft && r.tag_name == version);
    let release = releases
        .next()
        .ok_or_else(|| Error::NotFound(version.into()))?;
    if releases.next().is_some() {
        return Err(Error::Invalid("Ambiguous cached framework release.".into()));
    }
    let repo = GhRepo {
        name: project.name.clone(),
        owner: GhOwner {
            login: project.owner.clone(),
        },
        html_url: project.web(),
        description: None,
        license: None,
        created_at: None,
    };
    let entry = make_entry(project, repo, &[release], Some(build))?;
    if entry.versions.is_empty() {
        return Err(Error::NotFound(version.into()));
    }
    Ok(CatalogMod {
        key: key_for(&source.id, &entry.id),
        source_id: source.id,
        source_name: project.label(),
        trust: Trust::Unverified,
        fit: BTreeMap::new(),
        entry,
    })
}

/// Recompute asset selection locally whenever the active game changes.
fn make_entry(
    project: &Repo,
    r: GhRepo,
    releases: &[GhRelease],
    preferred_build: Option<&str>,
) -> Result<ModEntry> {
    let repo = &project.name;
    let host = &project.host;
    let mut versions = vec![];
    let mut downloads = 0_u64;
    // Retain installer-only projects. Skip their historical app-v* releases
    // when the same repository also publishes mod versions.
    let mixed = releases
        .iter()
        .any(|r| !r.draft && !r.tag_name.starts_with("app-v"));
    for rel in releases
        .iter()
        .filter(|r| !r.draft && !(mixed && r.tag_name.starts_with("app-v")))
    {
        downloads = rel
            .assets
            .iter()
            .fold(downloads, |n, a| n.saturating_add(a.download_count));
        let Some(a) = crate::framework_online::select_release(project, rel, preferred_build) else {
            continue;
        };
        let prefix = project.release_downloads();
        if !a
            .browser_download_url
            .get(..prefix.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(&prefix))
        {
            return Err(Error::Invalid(format!(
                "unexpected release link from {host}"
            )));
        }
        let sha = a
            .digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
            .unwrap_or("")
            .to_string();
        let mut changelog = Text::new();
        if let Some(b) = rel.body.as_ref().filter(|b| !b.trim().is_empty()) {
            changelog.insert("en".into(), b.chars().take(4000).collect());
        }
        versions.push(ModVersion {
            identity: Some(crate::model::ReleaseIdentity {
                asset_id: a.id,
                uploaded: a.created_at.clone(),
                published: rel.published_at.clone(),
                designated: rel.designated,
            }),
            version: rel.tag_name.clone(),
            released: rel
                .published_at
                .clone()
                .unwrap_or_default()
                .chars()
                .take(10)
                .collect(),
            asset: Asset {
                url: a.browser_download_url.clone(),
                sha256: sha,
                size: a.size,
            },
            builds: Default::default(),
            install: vec![],
            keep_on_update: vec![],
            launch: vec![],
            installer: None,
            ini: vec![],
            extras: vec![],
            reviewed: None,
            changelog: (!changelog.is_empty()).then_some(changelog),
            provides: vec![],
            available: true,
        });
    }
    let mut summary = Text::new();
    summary.insert(
        "en".into(),
        r.description
            .clone()
            .unwrap_or_else(|| format!("Mod from {}.", project.label())),
    );
    Ok(ModEntry {
        schema: 1,
        id: repo.to_lowercase(),
        name: r.name.clone(),
        author: r.owner.login.clone(),
        homepage: if r.html_url.is_empty() || !project.is_github() {
            project.web()
        } else {
            r.html_url.clone()
        },
        license: r.license.and_then(|l| l.spdx_id).unwrap_or_default(),
        kind: ModKind::Mod,
        category: vec![],
        summary,
        description: Text::new(),
        how_to_use: Text::new(),
        images: vec![],
        claims: Default::default(),
        requires: vec![],
        conflicts: vec![],
        versions,
        downloads: Some(downloads),
        repo_created: r.created_at,
        stars: None,
        forks: None,
        external_stats: None,
    })
}

/// Shared by Add Source and the CLI. Treat signed URLs and JSON paths as indexes even
/// on a repository host. Keep the original URL source ID for existing GTA Hub links.
pub fn source_from_url(url: &str, public_key: Option<String>) -> Result<SourceConfig> {
    let url = url.trim();
    let key = public_key.filter(|k| !k.trim().is_empty());
    let url = if url.starts_with("github.com/") || url.starts_with("git.gtahub.st/") {
        format!("https://{url}")
    } else {
        url.to_string()
    };
    let project = if key.is_none() {
        Repo::source_page(&url)
    } else {
        None
    };
    if let Some(repo) = project.as_ref().filter(|p| p.is_github()) {
        return Ok(SourceConfig {
            id: format!(
                "gh-{}-{}",
                repo.owner.to_lowercase(),
                repo.name.to_lowercase()
            )
            .replace('.', "-"),
            name: repo.label(),
            kind: SourceKind::Github {
                owner: repo.owner.clone(),
                repo: repo.name.clone(),
            },
            enabled: true,
            added_at: None,
        });
    }
    let location = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("file://"))
        .ok_or_else(|| Error::Invalid("expected an HTTPS source URL".into()))?;
    let host = location.split(['/', '?', '#']).next().unwrap_or_default();
    if url.starts_with("https://") && (host.is_empty() || host.contains('@')) {
        return Err(Error::Invalid("expected a public source URL".into()));
    }
    if key.is_none()
        && project.is_none()
        && (host.eq_ignore_ascii_case("github.com")
            || crate::forge::GITEA_HOSTS
                .iter()
                .any(|h| host.eq_ignore_ascii_case(h)))
        && !url
            .split(['?', '#'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .ends_with(".json")
    {
        return Err(Error::Invalid(
            "expected a repository page or a catalog index.json URL".into(),
        ));
    }
    let name = project
        .as_ref()
        .map(Repo::label)
        .unwrap_or_else(|| host.to_string());
    let url = project.as_ref().map(Repo::web).unwrap_or(url);
    Ok(SourceConfig {
        id: format!("list-{}", &crypto::sha256_bytes(url.as_bytes())[..8]),
        name,
        kind: SourceKind::Registry {
            url,
            public_key: key,
        },
        enabled: true,
        added_at: None,
    })
}

/// Writes an index and its signature next to each other (used by registry-tools and tests).
pub fn write_signed_index(index: &Index, secret_key: &str, out_dir: &Path) -> Result<()> {
    std::fs::create_dir_all(out_dir).map_err(|e| Error::Other(e.to_string()))?;
    let bytes = serde_json::to_vec_pretty(index).map_err(|e| Error::Other(e.to_string()))?;
    let sig = crypto::sign(secret_key, &bytes)?;
    std::fs::write(out_dir.join("index.json"), &bytes).map_err(|e| Error::Other(e.to_string()))?;
    std::fs::write(out_dir.join("index.json.sig"), sig).map_err(|e| Error::Other(e.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_catalog_is_valid_and_a_failed_refresh_preserves_the_verified_pair() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("registry");
        let dirs = DataDirs::new(tmp.path());
        let cache = dirs.cache().join("cached.signed.json");
        let (secret, public) = crypto::generate_keypair();
        let index = Index {
            schema: crate::model::SCHEMA,
            generated: "2026-12-20T00:00:00Z".into(),
            builds: default_builds(),
            mods: vec![],
            framework_rules: None,
        };
        write_signed_index(&index, &secret, &source).unwrap();
        let url = crate::net::file_url(&source.join("index.json"));
        let http = crate::net::Net::new().unwrap();
        let fetch = || {
            load_index(
                &http,
                &dirs,
                "cached",
                std::slice::from_ref(&url),
                Some(&public),
                Policy::Force,
            )
            .result()
        };
        let (loaded, stale) = fetch().unwrap();
        assert!(stale.is_none() && loaded.mods.is_empty());
        assert!(loaded.builds.iter().any(|b| b.id == "vodka"));
        let original = std::fs::read(&cache).unwrap();
        std::fs::write(source.join("index.json.sig"), "invalid").unwrap();
        assert!(matches!(fetch(), Ok((_, Some(Error::BadSignature)))));
        assert_eq!(std::fs::read(&cache).unwrap(), original);
        let restored = cached_index(&cache, &public).unwrap();
        assert_eq!(restored.builds, index.builds);
        let (_, unrelated_key) = crypto::generate_keypair();
        assert!(cached_index(&cache, &unrelated_key).is_none());
    }

    #[test]
    fn offline_detection_ignores_unsigned_or_damaged_cache() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path());
        std::fs::create_dir_all(dirs.cache()).unwrap();
        for name in ["official-index.json", "official-index.signed.json"] {
            std::fs::write(dirs.cache().join(name), b"{}").unwrap();
        }
        assert_eq!(verified_offline_builds(&dirs), default_builds());
    }

    #[test]
    fn sig_url_keeps_query() {
        assert_eq!(sig_url("https://x/index.json"), "https://x/index.json.sig");
        assert_eq!(
            sig_url("https://x/index.json?ref=published"),
            "https://x/index.json.sig?ref=published"
        );
    }

    #[test]
    fn parses_github_links() {
        let s = source_from_url("https://github.com/ACDevkit/Kerosene/", None).unwrap();
        assert_eq!(s.id, "gh-acdevkit-kerosene");
        assert!(source_from_url("github.com/a/b", None).is_ok());
        assert!(
            source_from_url("https://gitlab.com/a/b", None)
                .unwrap()
                .repository()
                .is_none()
        );
        assert!(source_from_url("https://github.com/a", None).is_err());
    }

    #[test]
    fn gta_hub_projects_keep_their_ids_and_do_not_bypass_signed_catalogs() {
        let url = "https://git.gtahub.st/seven/homestead";
        let source = source_from_url(url, None).unwrap();
        assert_eq!(source.id, "list-337cfa3d");
        assert_eq!(source.repository().unwrap().web(), url);
        for suffix in ["/", ".git", "/releases", "/releases/tag/v1?tab=files#top"] {
            let other = source_from_url(&format!("{url}{suffix}"), None).unwrap();
            assert!(source.matches(&other));
        }
        let github = source_from_url("github.com/seven/homestead", None).unwrap();
        assert!(!source.matches(&github));
        for index in [
            "https://git.gtahub.st/seven/homestead/raw/branch/main/index.json?ref=release",
            "https://github.com/seven/homestead/raw/main/index.json?ref=release",
            "https://git.gtahub.st.example.org/seven/homestead",
        ] {
            assert!(source_from_url(index, None).unwrap().repository().is_none());
        }
        assert!(
            source_from_url(url, Some("signed".into()))
                .unwrap()
                .repository()
                .is_none()
        );
        assert!(source_from_url("https://git.gtahub.st/seven/..", None).is_err());
    }

    #[test]
    fn legacy_homestead_url_loads_release_metadata_instead_of_cached_html() {
        struct Fixture;
        impl Http for Fixture {
            fn get(&self, url: &str, headers: &[(&str, &str)], _: Option<&str>) -> Result<Fetched> {
                assert_eq!(headers, &[("Accept", "application/json")]);
                let body = match url
                    .strip_prefix("https://git.gtahub.st/api/v1/repos/seven/homestead")
                    .unwrap()
                {
                    "" => serde_json::json!({"name":"homestead","owner":{"login":"seven"}}),
                    "/releases?limit=15" => serde_json::json!([
                        {"tag_name":"app-v1.1.0","assets":[
                            {"id":1,"name":"Homestead.exe","size":200,"browser_download_url":"https://example.org/app.exe"}
                        ]},
                        {"tag_name":"v0.2.0-rc.23","assets":[
                            {"id":2,"name":"Homestead-pengvin.zip","size":500,"browser_download_url":"https://git.gtahub.st/seven/homestead/releases/download/v0.2.0-rc.23/Homestead-pengvin.zip"},
                            {"id":3,"name":"Homestead.zip","size":400,"browser_download_url":"https://git.gtahub.st/seven/homestead/releases/download/v0.2.0-rc.23/Homestead.zip"}
                        ]}
                    ]),
                    other => panic!("unexpected endpoint {other}"),
                };
                Ok(Fetched::Body {
                    bytes: serde_json::to_vec(&body).unwrap(),
                    etag: None,
                })
            }
            fn download(
                &self,
                _: &str,
                _: &[(&str, &str)],
                _: &Path,
                _: u64,
                _: crate::net::Progress,
            ) -> Result<()> {
                panic!("browsing should never download the ZIP");
            }
        }
        let source: SourceConfig = serde_json::from_value(serde_json::json!({
            "name":"git.gtahub.st", "id":"list-337cfa3d", "kind":"registry",
            "url":"https://git.gtahub.st/seven/homestead", "enabled":true
        }))
        .unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path());
        std::fs::create_dir_all(dirs.cache()).unwrap();
        std::fs::write(
            dirs.cache().join("src-list-337cfa3d.json"),
            "<!DOCTYPE html>",
        )
        .unwrap();
        for build in [None, Some("vodka")] {
            let result = load_source(&Fixture, &dirs, &source, build).unwrap();
            let entry = &result[0];
            assert_eq!(entry.key, "list-337cfa3d/homestead");
            assert_eq!(entry.trust, Trust::Unverified);
            assert_eq!(entry.entry.versions.len(), 1);
            let latest = entry.entry.latest().unwrap();
            assert_eq!(latest.version, "v0.2.0-rc.23");
            assert!(latest.asset.url.ends_with("/Homestead.zip"));
        }
    }

    #[test]
    fn picks_asset_for_build() {
        let a = |n: &str| GhAsset {
            created_at: None,
            id: 1,
            name: n.into(),
            size: 1,
            browser_download_url: String::new(),
            digest: None,
            download_count: 0,
        };
        let assets = vec![a("K-larp.zip"), a("K-victory-darner.zip"), a("src.tar.gz")];
        assert_eq!(
            pick_asset(&assets, Some("darner")).unwrap().name,
            "K-victory-darner.zip"
        );
        assert_eq!(
            pick_asset(&assets, Some("larpcity")).unwrap().name,
            "K-larp.zip"
        );
        assert_eq!(
            pick_asset(&assets, Some("vodka")).unwrap().name,
            "K-larp.zip"
        );
    }

    #[test]
    fn selects_windows_packages_without_treating_installers_as_zip_mods() {
        let asset = |name: &str| GhAsset {
            created_at: None,
            id: 1,
            name: name.into(),
            size: 1,
            browser_download_url: String::new(),
            digest: None,
            download_count: 0,
        };
        let unsuitable = [
            "Homestead-PengVIn.zip",
            "linux-x86_64.7z",
            "macos.tgz",
            "Windows-arm64.zip",
            "win32.dll",
            "mod-debug.zip",
            "src.tar.gz",
            "source-code.tar",
            "symbols.rar",
            "build.pdb",
            "../other.dll",
            "update.rpf",
            "SHA256SUMS.txt",
        ]
        .map(asset);
        assert!(pick_package(&unsuitable, None).is_none());
        for name in [
            "mod.7z",
            "mod.rar",
            "mod.tar.gz",
            "mod.tgz",
            "mod.tar",
            "mod.asi",
            "mod.DLL",
            "mod.luau",
            "setup.exe",
            "setup.BAT",
            "setup.cmd",
            "setup.msi",
        ] {
            let files = [asset(name)];
            assert_eq!(pick_package(&files, None).unwrap().name, name);
            assert!(pick_asset(&files, None).is_none());
        }
        let files = [
            "installer.exe",
            "mod.asi",
            "mod-larp.rar",
            "mod-windows-x86_64.7z",
            "mod-vodka.zip",
        ]
        .map(asset);
        assert_eq!(
            pick_package(&files, Some("vodka")).unwrap().name,
            "mod-vodka.zip"
        );
        assert_eq!(
            pick_package(&files, Some("larpcity")).unwrap().name,
            "mod-larp.rar"
        );
        assert_eq!(
            pick_package(&files, Some("darner")).unwrap().name,
            "mod-windows-x86_64.7z"
        );
        let mixed = ["Homestead.exe", "Homestead-pengvin.zip", "Homestead.zip"].map(asset);
        assert_eq!(pick_package(&mixed, None).unwrap().name, "Homestead.zip");
    }

    #[test]
    fn installer_only_repository_keeps_its_app_tag_and_rejects_unrelated_download_hosts() {
        struct Feed(&'static str);
        impl Http for Feed {
            fn get(&self, url: &str, _: &[(&str, &str)], _: Option<&str>) -> Result<Fetched> {
                let body = match url
                    .strip_prefix("https://api.github.com/repos/example/installer")
                    .unwrap()
                {
                    "" => serde_json::json!({"name":"installer","owner":{"login":"example"}}),
                    "/releases?per_page=15" => serde_json::json!([{
                        "tag_name":"app-v1.1.0","assets":[
                            {"id":1,"name":"Mod.exe","size":100,"browser_download_url":self.0}
                        ]
                    }]),
                    other => panic!("unexpected endpoint {other}"),
                };
                Ok(Fetched::Body {
                    bytes: body.to_string().into_bytes(),
                    etag: None,
                })
            }
            fn download(
                &self,
                _: &str,
                _: &[(&str, &str)],
                _: &Path,
                _: u64,
                _: crate::net::Progress,
            ) -> Result<()> {
                panic!("catalog lookup should never download an asset")
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path());
        let project = Repo::source_page("https://github.com/example/installer").unwrap();
        let load = |url| {
            repository_entry(&Feed(url), &dirs, "test", &project, None, Policy::Force).result()
        };
        let entry =
            load("https://github.com/example/installer/releases/download/app-v1.1.0/Mod.exe")
                .unwrap();
        assert_eq!(entry.0.latest().unwrap().version, "app-v1.1.0");
        let (previous, error) = load("https://example.org/mod.exe").unwrap();
        assert_eq!(error.unwrap().kind(), "invalid_response");
        assert_eq!(previous.latest().unwrap().version, "app-v1.1.0");
    }
}
