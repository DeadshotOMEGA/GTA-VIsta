//! The catalog: every mod from every source, merged.
//!
//! Sources:
//! - **official**: GTA VIsta's own list, signed; refused when the signature is wrong.
//! - **registry**: another list in GTA VIsta's format. Verified when it comes with a public key.
//! - **github**: a mod author's repo the user added; GTA VIsta follows its releases. Not checked by anyone,
//!   so the UI shows a clear warning and install rules are guessed from the zip.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::compat::{self, Fit};
use crate::config::{AppConfig, SourceConfig, SourceKind};
use crate::crypto;
use crate::error::{Error, Result};
use crate::model::{Asset, BuildDef, BuildsFile, Index, ModEntry, ModKind, ModVersion, Text};
use crate::net::{Fetched, Http};
use crate::paths::DataDirs;
use crate::validate::github_owner_repo;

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

/// Fetches a URL with an ETag cache in `cache_name`; on a network failure the cached copy is returned with
/// `stale = true`.
fn fetch_cached(
    http: &dyn Http,
    dirs: &DataDirs,
    cache_name: &str,
    url: &str,
    headers: &[(&str, &str)],
) -> Result<(Vec<u8>, bool)> {
    let body = dirs.cache().join(cache_name);
    let tag_file = dirs.cache().join(format!("{cache_name}.etag"));
    let etag = std::fs::read_to_string(&tag_file).ok();
    let cached = std::fs::read(&body).ok();
    match http.get(url, headers, etag.as_deref().filter(|_| cached.is_some())) {
        Ok(Fetched::Body { bytes, etag }) => {
            let _ = std::fs::create_dir_all(dirs.cache());
            let _ = std::fs::write(&body, &bytes);
            match etag {
                Some(t) => {
                    let _ = std::fs::write(&tag_file, t);
                }
                None => {
                    let _ = std::fs::remove_file(&tag_file);
                }
            }
            Ok((bytes, false))
        }
        Ok(Fetched::NotModified) => cached
            .map(|c| (c, false))
            .ok_or_else(|| Error::Network("empty cache".into())),
        Err(e @ Error::Network(_)) => cached.map(|c| (c, true)).ok_or(e),
        Err(e) => Err(e),
    }
}

/// Persist both parts in one atomic write. Preserve exact JSON bytes for later verification.
#[derive(Serialize, Deserialize)]
struct SignedIndex {
    body: String,
    signature: String,
    etag: Option<String>,
}

impl SignedIndex {
    fn verify(&self, key: &str) -> Result<Index> {
        crypto::verify(key, self.body.as_bytes(), &self.signature)?;
        let index: Index =
            serde_json::from_str(&self.body).map_err(|e| Error::Invalid(format!("index: {e}")))?;
        if index.schema != crate::model::SCHEMA {
            return Err(Error::Invalid("unsupported catalog schema".into()));
        }
        Ok(index)
    }
}

fn official_key() -> String {
    std::env::var("GTAVISTA_OFFICIAL_KEY")
        .ok()
        .filter(|_| cfg!(debug_assertions))
        .unwrap_or_else(|| crypto::OFFICIAL_PUBLIC_KEY.to_string())
}

fn cached_index(path: &Path, key: &str) -> Option<(Index, Option<String>)> {
    let data: SignedIndex = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    Some((data.verify(key).ok()?, data.etag))
}

/// Detection and repair must never use an unverified build definition.
pub(crate) fn verified_offline_builds(dirs: &DataDirs) -> Vec<BuildDef> {
    let mut builds = default_builds();
    if let Some((cached, _)) = cached_index(
        &dirs.cache().join("official-index.signed.json"),
        &official_key(),
    ) {
        merge_builds(&mut builds, cached.builds);
    }
    builds
}

fn signed_index(
    http: &dyn Http,
    path: &Path,
    url: &str,
    headers: &[(&str, &str)],
    key: &str,
) -> Result<(Index, bool)> {
    let cached = cached_index(path, key);
    let etag = cached.as_ref().and_then(|(_, tag)| tag.as_deref());
    let fresh = (|| {
        let Fetched::Body { bytes, etag } = http.get(url, headers, etag)? else {
            return Ok(None);
        };
        let Fetched::Body { bytes: sig, .. } = http.get(&sig_url(url), headers, None)? else {
            return Err(Error::Invalid("missing registry signature".into()));
        };
        let pair = SignedIndex {
            body: String::from_utf8(bytes)
                .map_err(|_| Error::Invalid("invalid index encoding".into()))?,
            signature: String::from_utf8(sig)
                .map_err(|_| Error::Invalid("invalid signature encoding".into()))?,
            etag,
        };
        let index = pair.verify(key)?;
        if let Err(e) = crate::config::write_json_atomic(path, &pair) {
            tracing::warn!("Cannot persist verified catalog: {e}");
        }
        Ok(Some(index))
    })();
    match fresh {
        Ok(Some(index)) => Ok((index, false)),
        Ok(None) => cached
            .map(|(index, _)| (index, false))
            .ok_or_else(|| Error::Network("empty cache".into())),
        Err(e @ Error::Network(_)) => cached.map(|(index, _)| (index, true)).ok_or(e),
        Err(e) => Err(e),
    }
}

fn load_index(
    http: &dyn Http,
    dirs: &DataDirs,
    cache_name: &str,
    urls: &[String],
    public_key: Option<&str>,
) -> Result<(Index, bool)> {
    let mut last = Error::Network("no URL".into());
    for url in urls {
        let raw_header: &[(&str, &str)] = if url.starts_with("https://api.github.com/") {
            &[("Accept", "application/vnd.github.raw")]
        } else {
            &[]
        };
        let fetched = if let Some(key) = public_key {
            signed_index(
                http,
                &dirs.cache().join(format!("{cache_name}.signed.json")),
                url,
                raw_header,
                key,
            )
        } else {
            fetch_cached(http, dirs, &format!("{cache_name}.json"), url, raw_header).and_then(
                |(body, stale)| {
                    let index = serde_json::from_slice(&body)
                        .map_err(|e| Error::Invalid(format!("index: {e}")))?;
                    Ok((index, stale))
                },
            )
        };
        match fetched {
            Ok(result) => return Ok(result),
            Err(e @ Error::Network(_)) => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// `index.json` -> `index.json.sig`, keeping a query string (`?ref=...`) at the end.
fn sig_url(url: &str) -> String {
    match url.split_once('?') {
        Some((path, query)) => format!("{path}.sig?{query}"),
        None => format!("{url}.sig"),
    }
}

/// Loads every enabled source. Problems with one source never stop the others.
pub fn load(
    http: &dyn Http,
    dirs: &DataDirs,
    config: &AppConfig,
    preferred_build: Option<&str>,
) -> Catalog {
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
    match load_index(
        http,
        dirs,
        "official-index",
        &official_urls,
        Some(&official_key),
    ) {
        Ok((index, stale)) => {
            cat.offline = stale;
            cat.generated = Some(index.generated.clone());
            if !index.builds.is_empty() {
                merge_builds(&mut cat.builds, index.builds);
            }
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
        Err(e) => {
            cat.offline = matches!(e, Error::Network(_));
            cat.problems.push(problem(OFFICIAL_ID, "GTA VIsta", &e));
        }
    }

    for s in config.sources.iter().filter(|s| s.enabled) {
        match load_source(http, dirs, s, preferred_build) {
            Ok(mods) => cat.mods.extend(mods),
            Err(e) => cat.problems.push(problem(&s.id, &s.name, &e)),
        }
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
    cat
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

fn problem(id: &str, name: &str, e: &Error) -> SourceProblem {
    SourceProblem {
        source_id: id.into(),
        source_name: name.into(),
        kind: e.kind().into(),
        detail: e.to_string(),
    }
}

fn load_source(
    http: &dyn Http,
    dirs: &DataDirs,
    s: &SourceConfig,
    preferred_build: Option<&str>,
) -> Result<Vec<CatalogMod>> {
    match &s.kind {
        SourceKind::Registry { url, public_key } => {
            let (index, _) = load_index(
                http,
                dirs,
                &format!("src-{}", s.id),
                std::slice::from_ref(url),
                public_key.as_deref(),
            )?;
            let trust = if public_key.is_some() {
                Trust::Signed
            } else {
                Trust::Unverified
            };
            Ok(index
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
                .collect())
        }
        SourceKind::Github { owner, repo } => {
            let entry = github_entry(http, dirs, &s.id, owner, repo, preferred_build)?;
            Ok(vec![CatalogMod {
                key: key_for(&s.id, &entry.id),
                fit: BTreeMap::new(),
                source_id: s.id.clone(),
                source_name: s.name.clone(),
                trust: Trust::Unverified,
                entry,
            }])
        }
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

/// Picks the zip that fits the build best: one whose name mentions the build, else the first zip.
pub fn pick_asset<'a>(assets: &'a [GhAsset], preferred_build: Option<&str>) -> Option<&'a GhAsset> {
    let zips: Vec<&GhAsset> = assets
        .iter()
        .filter(|a| a.name.to_lowercase().ends_with(".zip"))
        .collect();
    if let Some(b) = preferred_build {
        let b = b.to_lowercase();
        let alias = match b.as_str() {
            "larpcity" | "larp-more-better" => "larp",
            other => other,
        };
        if let Some(a) = zips.iter().find(|a| a.name.to_lowercase().contains(alias)) {
            return Some(a);
        }
    }
    zips.into_iter().next()
}

/// Turns a GitHub repo's releases into a catalog entry. Install rules stay empty: they are guessed from
/// the zip at install time.
pub fn github_entry(
    http: &dyn Http,
    dirs: &DataDirs,
    source_id: &str,
    owner: &str,
    repo: &str,
    preferred_build: Option<&str>,
) -> Result<ModEntry> {
    let (repo_json, _) = fetch_cached(
        http,
        dirs,
        &format!("gh-{source_id}-repo.json"),
        &format!("https://api.github.com/repos/{owner}/{repo}"),
        &GH_HEADERS,
    )?;
    let r: GhRepo = serde_json::from_slice(&repo_json)
        .map_err(|e| Error::Invalid(format!("GitHub repo: {e}")))?;
    let (rel_json, _) = fetch_cached(
        http,
        dirs,
        &format!("gh-{source_id}-releases.json"),
        &format!("https://api.github.com/repos/{owner}/{repo}/releases?per_page=15"),
        &GH_HEADERS,
    )?;
    let releases: Vec<GhRelease> = serde_json::from_slice(&rel_json)
        .map_err(|e| Error::Invalid(format!("GitHub releases: {e}")))?;
    let mut versions = vec![];
    let mut downloads = 0;
    for rel in releases.iter().filter(|r| !r.draft) {
        downloads += rel.assets.iter().map(|a| a.download_count).sum::<u64>();
        let Some(a) = pick_asset(&rel.assets, preferred_build) else {
            continue;
        };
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
    if versions.is_empty() {
        return Err(Error::NotFound(format!(
            "{owner}/{repo} has no release with a .zip file"
        )));
    }
    let mut summary = Text::new();
    summary.insert(
        "en".into(),
        r.description
            .clone()
            .unwrap_or_else(|| format!("Mod from {owner}/{repo} on GitHub.")),
    );
    Ok(ModEntry {
        schema: 1,
        id: repo.to_lowercase(),
        name: r.name.clone(),
        author: r.owner.login.clone(),
        homepage: if r.html_url.is_empty() {
            format!("https://github.com/{owner}/{repo}")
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

/// Checks a GitHub link the user pasted and returns a source for it.
pub fn github_source_from_url(url: &str) -> Result<SourceConfig> {
    let url = url.trim().trim_end_matches('/');
    let url = if url.starts_with("github.com/") {
        format!("https://{url}")
    } else {
        url.to_string()
    };
    let (owner, repo) = github_owner_repo(&url)
        .ok_or_else(|| Error::Invalid("not a https://github.com/<owner>/<repo> link".into()))?;
    let ok = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    if !ok(&owner) || !ok(&repo) {
        return Err(Error::Invalid("not a valid GitHub repo name".into()));
    }
    Ok(SourceConfig {
        id: format!("gh-{}-{}", owner.to_lowercase(), repo.to_lowercase()).replace('.', "-"),
        name: format!("{owner}/{repo}"),
        kind: SourceKind::Github { owner, repo },
        enabled: true,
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
        let cache = tmp.path().join("cached.signed.json");
        let (secret, public) = crypto::generate_keypair();
        let index = Index {
            schema: crate::model::SCHEMA,
            generated: "2026-12-20T00:00:00Z".into(),
            builds: default_builds(),
            mods: vec![],
        };
        write_signed_index(&index, &secret, &source).unwrap();
        let url = crate::net::file_url(&source.join("index.json"));
        let http = crate::net::Net::new().unwrap();
        let fetch = || signed_index(&http, &cache, &url, &[], &public);
        let (loaded, stale) = fetch().unwrap();
        assert!(!stale && loaded.mods.is_empty());
        assert!(loaded.builds.iter().any(|b| b.id == "vodka"));
        let original = std::fs::read(&cache).unwrap();
        std::fs::write(source.join("index.json.sig"), "invalid").unwrap();
        assert!(matches!(fetch(), Err(Error::BadSignature)));
        assert_eq!(std::fs::read(&cache).unwrap(), original);
        let (restored, _) = cached_index(&cache, &public).unwrap();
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
        let s = github_source_from_url("https://github.com/ACDevkit/Kerosene/").unwrap();
        assert_eq!(s.id, "gh-acdevkit-kerosene");
        assert!(github_source_from_url("github.com/a/b").is_ok());
        assert!(github_source_from_url("https://gitlab.com/a/b").is_err());
        assert!(github_source_from_url("https://github.com/a").is_err());
    }

    #[test]
    fn picks_asset_for_build() {
        let a = |n: &str| GhAsset {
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
}
