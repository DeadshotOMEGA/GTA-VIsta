//! Links for files installed outside GTA VIsta. Linking a file never puts it in the
//! deployment state or gives GTA VIsta permission to replace or uninstall it.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

pub mod recovery;
use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::config::{Install, write_json_atomic};
use crate::crypto::sha256_file;
use crate::engine::{ForeignFile, Target};
use crate::error::{Error, IoContext, Result};
use crate::forge::Repo;
use crate::model::BuildDef;
use crate::packages::{PayloadMatch, payload_matches};
use crate::paths::{DataDirs, Roots, TokenPath};
use crate::project::installer_link;
use crate::repositories::RepositoryLinks;
use crate::session::Session;
use crate::state::off_path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    Unknown,
    Manual,
    Exe,
    Bat,
    Cmd,
    Msi,
    Ps1,
    Script,
    Archive,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModLink {
    pub url: String,
    pub installer_url: Option<String>,
    pub method: Method,
    /// Optional version entered by the user or established at confirmation.
    pub version: Option<String>,
}

fn validated_version(version: Option<&str>) -> Result<Option<String>> {
    let version = version.map(str::trim).filter(|s| !s.is_empty());
    if version.is_some_and(|v| v.len() > 100 || v.chars().any(char::is_control)) {
        return Err(Error::Invalid("Invalid version".into()));
    }
    Ok(version.map(str::to_owned))
}

impl ModLink {
    fn validated(mut self) -> Result<Self> {
        let project = |s: &str| {
            Repo::source_page(s)
                .map(|r| r.web())
                .ok_or_else(|| Error::Invalid("Expected a GitHub or GTA Hub project link".into()))
        };
        self.url = project(&self.url)?;
        self.installer_url = self
            .installer_url
            .as_deref()
            .map(project)
            .transpose()?
            .map(|base| format!("{base}/releases"));
        self.version = validated_version(self.version.as_deref())?;
        Ok(self)
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Record {
    path: TokenPath,
    sha256: String,
    link: ModLink,
}

/// Paths and digests as reviewed together in Manage. Only the scan supplies disk paths.
#[derive(Debug, Clone, Deserialize)]
pub struct ProjectFile {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct ProjectRecord {
    link: ModLink,
    /// Without a current overlay, Manage groups components by their original project again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    original_url: Option<String>,
    /// Case-folded token path to the digest of the reviewed file, including disabled files.
    files: BTreeMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Matches {
    schema: u32,
    install_id: String,
    links: BTreeMap<String, Record>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    projects: Vec<ProjectRecord>,
    /// Explicit file annotations are independent of links. Each version belongs only to
    /// these bytes at this token path in this game, including while the file is disabled.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    versions: BTreeMap<String, BTreeMap<String, String>>,
    /// Installer-only packages may have no discoverable primary file. A subsequent
    /// download for the same catalog entry says nothing about what the user installed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    package_versions: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MatchCandidate {
    pub url: String,
    pub reason: &'static str,
    pub version: Option<String>,
    pub installer_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ManagedItem {
    pub path: String,
    pub name: String,
    pub enabled: bool,
    pub installed_version: Option<String>,
    pub evidence: Option<&'static str>,
    pub link: Option<ModLink>,
    /// A confirmed release and method for this group, independent of this component's version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_link: Option<ModLink>,
    pub candidates: Vec<MatchCandidate>,
    pub changed: bool,
    /// A locked or disappearing file stays visible, without a usable confirmation token.
    pub sha256: Option<String>,
}

fn matches_path(dirs: &DataDirs, install: &Install) -> Result<PathBuf> {
    if install.id != Install::id_for(&install.exe) {
        return Err(Error::Invalid("unexpected game identifier".into()));
    }
    Ok(dirs
        .home
        .join("matches")
        .join(format!("{}.json", install.id)))
}

fn read_matches(path: &Path, id: &str) -> Result<Matches> {
    let data = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Ok(Matches {
                schema: 1,
                install_id: id.into(),
                links: BTreeMap::new(),
                projects: Vec::new(),
                versions: BTreeMap::new(),
                package_versions: BTreeMap::new(),
            });
        }
        Err(e) => return Err(e).ctx(|| format!("reading {}", path.display())),
    };
    let m: Matches = serde_json::from_slice(&data).ctx(|| path.display().to_string())?;
    if m.schema != 1 || m.install_id != id {
        return Err(Error::Invalid(
            "unrecognised match file for this installation".into(),
        ));
    }
    Ok(m)
}

fn normal(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn on_disk(f: &ForeignFile, roots: &Roots) -> Result<PathBuf> {
    let p = TokenPath::parse(&f.path)?.resolve(roots);
    Ok(if f.enabled { p } else { off_path(&p) })
}

impl Matches {
    fn has_key(&self, key: &str) -> bool {
        self.links.contains_key(key)
            || self.versions.contains_key(key)
            || self.projects.iter().any(|p| p.files.contains_key(key))
    }

    /// A loader may relocate an ASI between mods and plugins. Only pair an
    /// absent original with a single, same-named copy of the reviewed bytes.
    /// The scan's Matches is disposable. During an explicit edit the caller
    /// limits reconciliation to the exact files being reviewed.
    fn follow_asi_moves(
        &mut self,
        listed: &[(ForeignFile, Option<String>)],
        roots: &Roots,
        reviewing: impl Fn(&str) -> bool,
    ) {
        for (f, digest) in listed {
            let key = f.path.to_lowercase();
            if !key.ends_with(".asi") || !reviewing(&key) || self.has_key(&key) {
                continue;
            }
            let Some((folder, name)) = key.rsplit_once('/') else {
                continue;
            };
            let other = match folder {
                "{mods}" => "{exe}/plugins",
                "{exe}/plugins" => "{mods}",
                _ => continue,
            };
            let old = format!("{other}/{name}");
            if !self.has_key(&old) {
                continue;
            }
            let Ok(original) = TokenPath::parse(&format!("{other}/{}", f.name)) else {
                continue;
            };
            let Ok(destination) = TokenPath::parse(&f.path) else {
                continue;
            };
            let disk = original.resolve(roots);
            // Foreign discovery omits collisions, managed files and links.
            // Inaccessible files and disabled originals are not absent.
            if ![&disk, &off_path(&disk)].iter().all(|p| {
                p.symlink_metadata()
                    .is_err_and(|e| e.kind() == ErrorKind::NotFound)
            }) {
                continue;
            }
            let Some(hash) = digest.clone() else {
                continue;
            };
            if listed.iter().any(|(candidate, other)| {
                candidate.path != f.path
                    && (candidate.name.eq_ignore_ascii_case(&f.name)
                        || (candidate.size == f.size
                            && candidate.name.to_ascii_lowercase().ends_with(".asi")
                            && other.as_ref().is_none_or(|other| *other == hash)))
            }) {
                continue;
            }
            if self.links.get(&old).is_some_and(|r| r.sha256 == hash)
                && let Some(mut record) = self.links.remove(&old)
            {
                record.path = destination;
                self.links.insert(key.clone(), record);
            }
            if let Some(versions) = self.versions.get_mut(&old)
                && let Some(v) = versions.remove(&hash)
            {
                if versions.is_empty() {
                    self.versions.remove(&old);
                }
                self.versions
                    .entry(key.clone())
                    .or_default()
                    .insert(hash.clone(), v);
            }
            for p in &mut self.projects {
                if p.files.get(&old) == Some(&hash) {
                    p.files.remove(&old);
                    p.files.insert(key.clone(), hash.clone());
                }
            }
        }
    }
}

fn reviewed_file(
    listed: Option<&(ForeignFile, Option<String>)>,
    roots: &Roots,
    expected_sha: &str,
) -> Result<PathBuf> {
    let (listed, observed) = listed.ok_or_else(|| {
        Error::Other("The file is no longer in this game. Rescan before saving.".into())
    })?;
    let disk = on_disk(listed, roots)?;
    if observed.as_deref() != Some(expected_sha) || sha256_file(&disk)? != expected_sha {
        return Err(Error::Other(
            "This file changed. Rescan before saving.".into(),
        ));
    }
    Ok(disk)
}

// Only read small metadata files under the companion directory. No manifest paths
// are followed, no scripts are run, and package data never leaves this PC.
fn metadata(dir: &Path, name: &str) -> Option<String> {
    let path = dir.join(name);
    for p in [dir, path.as_path()] {
        let meta = fs::symlink_metadata(p).ok()?;
        if meta.is_symlink() {
            return None;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return None;
            }
        }
    }
    if !path.is_file() {
        return None;
    }
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(1024 * 1024 + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() <= 1024 * 1024).then_some(text)
}

fn companion(bin: &Path, stem: &str) -> Option<PathBuf> {
    if matches!(stem, "" | "." | "..") {
        return None;
    }
    let parent = bin.parent()?;
    let dir = parent.join(stem);
    if dir.is_dir() {
        return Some(dir);
    }
    #[cfg(not(windows))]
    for e in fs::read_dir(parent).ok()?.flatten() {
        if e.file_name().eq_ignore_ascii_case(stem) && e.file_type().ok()?.is_dir() {
            return Some(e.path());
        }
    }
    None
}

/// A package manifest is evidence of a local version only if its entry for this
/// exact primary file matches its contents. A name alone is only a suggestion.
fn manifest_version(
    manifest: &str,
    name: &str,
    stem: &str,
    hash: &str,
) -> Option<(&'static str, Option<String>)> {
    let mut lines = manifest.trim_start_matches('\u{feff}').lines();
    let title = lines.next()?.split('|').next()?.trim();
    let (mod_name, version) = title.rsplit_once(' ')?;
    if normal(mod_name) != normal(stem)
        || version.len() > 100
        || (name.eq_ignore_ascii_case("homestead.dll")
            && semver::Version::parse(version.strip_prefix('v').unwrap_or(version)).is_err())
        || !version
            .trim_start_matches(['v', 'V'])
            .starts_with(|c: char| c.is_ascii_digit())
    {
        return None;
    }
    let mut primary = None;
    for line in lines {
        let mut fields = line.split_whitespace();
        let Some(expected) = fields.next() else {
            continue;
        };
        if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let path = fields
            .skip_while(|s| s.parse::<u64>().is_ok())
            .collect::<Vec<_>>()
            .join(" ");
        if path.trim_start_matches('*').eq_ignore_ascii_case(name)
            && primary.replace(expected).is_some()
        {
            return Some(("manifest_mismatch", None));
        }
    }
    Some(if primary?.eq_ignore_ascii_case(hash) {
        ("manifest", Some(version.to_owned()))
    } else {
        ("manifest_mismatch", None)
    })
}

fn readme_projects(text: &str, name: &str) -> Vec<Repo> {
    text.split("https://")
        .skip(1)
        .filter_map(|part| {
            let link = part
                .split(|c: char| c.is_whitespace() || ")]>\"'".contains(c))
                .next()?;
            let repo = Repo::source_page(&format!("https://{link}"))?;
            (normal(&repo.name) == name).then_some(repo)
        })
        .take(10)
        .collect()
}

/// The same DLL can ship in multiple releases, or even in unrelated projects.
/// Keep all suggestions but infer a version only when the exact matches agree.
#[derive(Default)]
struct HashMatches {
    versions: BTreeSet<String>,
    projects: BTreeMap<String, Repo>,
    installers: BTreeMap<String, BTreeSet<String>>,
}

impl HashMatches {
    fn for_file(name: &str, sha: &str, payloads: &[PayloadMatch]) -> Self {
        let mut hits = Self::default();
        for payload in payloads {
            if !payload.filename.eq_ignore_ascii_case(name)
                || !payload.sha256.eq_ignore_ascii_case(sha)
            {
                continue;
            }
            let repo = payload.project.as_deref().and_then(Repo::source_page);
            if let Some(repo) = &repo {
                hits.add_installer(repo, payload.installer_url.as_deref());
            }
            hits.add(repo.as_ref(), &payload.version);
        }
        hits
    }

    fn add(&mut self, repo: Option<&Repo>, version: &str) {
        if let Ok(Some(version)) = validated_version(Some(version)) {
            self.versions.insert(version);
        }
        if let Some(repo) = repo {
            self.projects
                .insert(repo.web().to_ascii_lowercase(), repo.clone());
        }
    }

    fn version(&self, link: Option<&ModLink>, links: &[RepositoryLinks]) -> Option<String> {
        if self.versions.len() != 1 {
            return None;
        }
        // Two hosts count as one project only when explicitly associated.
        let mut projects = self
            .projects
            .keys()
            .map(String::as_str)
            .chain(link.map(|l| l.url.as_str()))
            .map(|url| RepositoryLinks::primary_for(links, url));
        if let Some(first) = projects.next()
            && projects.any(|url| !first.eq_ignore_ascii_case(url))
        {
            return None;
        }
        self.versions.first().cloned()
    }

    fn add_installer(&mut self, repo: &Repo, url: Option<&str>) {
        if let Some(installer) = url.and_then(Repo::source_page) {
            self.installers
                .entry(repo.web().to_ascii_lowercase())
                .or_default()
                .insert(format!("{}/releases", installer.web()));
        }
    }

    fn installer(&self, repo: &Repo) -> Option<String> {
        let links = self.installers.get(&repo.web().to_ascii_lowercase())?;
        links.first().filter(|_| links.len() == 1).cloned()
    }
}

fn inspect(
    file: (ForeignFile, Option<String>),
    roots: &Roots,
    saved: &Matches,
    catalog: &Catalog,
    sources: &[Repo],
    payloads: &[PayloadMatch],
    links: &[RepositoryLinks],
) -> Result<ManagedItem> {
    let (f, hash) = file;
    let disk = on_disk(&f, roots)?;
    let Some(sha256) = hash else {
        return Ok(ManagedItem {
            path: f.path,
            name: f.name,
            enabled: f.enabled,
            installed_version: None,
            evidence: None,
            link: None,
            project_link: None,
            candidates: vec![],
            changed: false,
            sha256: None,
        });
    };
    let key = f.path.to_lowercase();
    let annotation = saved.versions.get(&key).and_then(|v| v.get(&sha256));
    let record = saved.links.get(&key);
    let changed = record.is_some_and(|r| r.sha256 != sha256);
    let mut link = record.map(|r| r.link.clone().validated()).transpose()?;
    if changed && let Some(link) = &mut link {
        link.version = None;
    }
    let stem = f.name.rsplit_once('.').map(|(s, _)| s).unwrap_or(&f.name);
    let normalized = normal(stem);
    let dir = companion(&disk, stem);
    let local = |file| dir.as_deref().and_then(|d| metadata(d, file));
    let version = local("MANIFEST.txt").and_then(|m| manifest_version(&m, &f.name, stem, &sha256));
    let (mut evidence, mut installed_version) = match version {
        Some((kind, v)) => (Some(kind), v),
        None => (None, None),
    };
    let mut candidates = BTreeMap::new();
    let mut suggest = |repo: &Repo, reason, version, installer_url| {
        let url = repo.web();
        candidates.insert(
            url.to_ascii_lowercase(),
            MatchCandidate {
                url,
                reason,
                version,
                installer_url,
            },
        );
    };
    for r in sources {
        if !normalized.is_empty() && normal(&r.name) == normalized {
            suggest(r, "name", None, None);
        }
    }
    let mut readme_urls = Vec::new();
    if let Some(text) = local("README.md").or_else(|| local("README.txt")) {
        for r in readme_projects(&text, &normalized) {
            readme_urls.push(r.web().to_lowercase());
            suggest(&r, "readme", None, None);
        }
    }
    let mut hits = HashMatches::for_file(&f.name, &sha256, payloads);
    for repo in hits.projects.values() {
        // A staged version identifies local bytes, not the latest available release.
        suggest(repo, "hash", None, hits.installer(repo));
    }
    for cm in &catalog.mods {
        let Some(repo) = Repo::source_page(&cm.entry.homepage) else {
            continue;
        };
        let Some(latest) = cm.entry.latest() else {
            continue;
        };
        for v in cm.entry.versions.iter().filter(|v| {
            let url = v.asset.url.split(['?', '#']).next().unwrap_or_default();
            url.rsplit('/')
                .next()
                .is_some_and(|file| file.eq_ignore_ascii_case(&f.name))
                && v.asset.sha256.eq_ignore_ascii_case(&sha256)
        }) {
            hits.add(Some(&repo), &v.version);
        }
        let known = link.as_ref().is_some_and(|l| {
            RepositoryLinks::primary_for(links, &l.url)
                .eq_ignore_ascii_case(RepositoryLinks::primary_for(links, &repo.web()))
        });
        let named = !normalized.is_empty()
            && [&repo.name, &cm.entry.name, &cm.entry.id]
                .iter()
                .any(|s| normal(s) == normalized);
        let reason = if hits.projects.contains_key(&repo.web().to_ascii_lowercase()) {
            "hash"
        } else if known {
            "linked"
        } else if readme_urls.contains(&repo.web().to_ascii_lowercase()) {
            "readme"
        } else if named {
            if evidence == Some("manifest") {
                "manifest"
            } else {
                "name"
            }
        } else if latest
            .install
            .iter()
            .any(|rule| rule.to.eq_ignore_ascii_case(&f.path))
        {
            "file"
        } else {
            continue;
        };
        let installer = latest
            .changelog
            .as_ref()
            .and_then(|text| text.values().find_map(|s| installer_link(s)));
        hits.add_installer(&repo, installer.as_deref());
        suggest(
            &repo,
            reason,
            Some(latest.version.clone()),
            hits.installer(&repo),
        );
    }
    if installed_version.is_none()
        && let Some(v) = hits.version(link.as_ref(), links)
    {
        installed_version = Some(v);
        evidence = Some("hash");
    }
    if installed_version.is_none()
        && let Some(v) = link
            .as_ref()
            .and_then(|l| l.version.clone())
            .or_else(|| annotation.cloned())
    {
        installed_version = Some(v);
        // A stale local manifest remains a warning even after manual confirmation.
        evidence.get_or_insert("recorded");
    }
    Ok(ManagedItem {
        path: f.path,
        name: f.name,
        enabled: f.enabled,
        installed_version,
        evidence,
        link,
        project_link: None,
        candidates: candidates.into_values().collect(),
        changed,
        sha256: Some(sha256),
    })
}

impl Session {
    /// Only locally available evidence and the catalog the app has already loaded.
    /// No discovery calls, repairs, state migrations or filesystem writes.
    pub fn manage_scan(&self, t: Target<'_>, catalog: &Catalog) -> Result<Vec<ManagedItem>> {
        crate::ownership::check_target(t)?;
        let observed = crate::inventory::observe(self, t, &self.engine.state(t)?)?;
        self.manage_inventory(t, catalog, &observed)
    }

    fn matchable_files(&self, t: Target) -> Result<Vec<(ForeignFile, Option<String>)>> {
        crate::ownership::check_target(t)?;
        Ok(crate::inventory::observe(self, t, &self.engine.state(t)?)?.manual())
    }

    pub(crate) fn manage_inventory(
        &self,
        t: Target,
        catalog: &Catalog,
        observed: &crate::inventory::Inventory,
    ) -> Result<Vec<ManagedItem>> {
        let mut saved = read_matches(&matches_path(&self.dirs, t.install)?, &t.install.id)?;
        let roots = t.roots();
        let payloads = payload_matches(&self.dirs);
        let links = self.config.repositories();
        let sources: Vec<_> = self
            .config
            .sources
            .iter()
            .filter(|s| s.enabled)
            .filter_map(|s| s.repository())
            .collect();
        let listed = observed.manual();
        saved.follow_asi_moves(&listed, &roots, |_| true);
        let mut items = listed
            .into_iter()
            .map(|f| inspect(f, &roots, &saved, catalog, &sources, &payloads, &links))
            .collect::<Result<Vec<_>>>()?;
        if !saved.projects.is_empty() {
            let indices: BTreeMap<_, _> = items
                .iter()
                .enumerate()
                .map(|(i, item)| (item.path.to_lowercase(), i))
                .collect();
            for project in saved.projects {
                // A partial install or a replacement invalidates the whole release.
                // Keep the record intact in case the user restores the original files.
                let current = project.files.iter().all(|(path, hash)| {
                    indices
                        .get(path)
                        .is_some_and(|&i| items[i].sha256.as_ref() == Some(hash))
                });
                if current {
                    let link = project.link.validated()?;
                    for path in project.files.keys() {
                        let item = &mut items[indices[path]];
                        item.project_link = Some(link.clone());
                        // The project confirms these bytes. Keep the original file
                        // record so clearing the project restores its warning.
                        item.changed = false;
                    }
                }
            }
        }
        Ok(items)
    }

    fn match_target<'a>(&'a self, builds: &'a [BuildDef], install_id: &str) -> Result<Target<'a>> {
        let t = self.target(builds, None)?;
        if t.install.id != install_id {
            return Err(Error::Other(
                "The active game changed. Rescan before saving.".into(),
            ));
        }
        Ok(t)
    }

    /// A replaced member suppresses the entire project's version in a scan.
    /// Retain the last reviewed hashes here, including missing members, so the
    /// caller can require explicit review of anything that changed.
    pub(crate) fn installation_members(
        &self,
        id: &str,
        project: &str,
    ) -> Result<(Vec<ProjectFile>, Option<String>)> {
        let builds = self.builds_offline();
        let t = self.match_target(&builds, id)?;
        crate::ownership::check_target(t)?;
        let links = self.config.repositories();
        let owner = RepositoryLinks::primary_for(&links, project);
        let mut saved = read_matches(&matches_path(&self.dirs, t.install)?, id)?;
        if saved.projects.is_empty() {
            return Ok((Vec::new(), None));
        }
        let listed = self.matchable_files(t)?;
        saved.follow_asi_moves(&listed, &t.roots(), |_| true);
        let mut groups = saved.projects.into_iter().filter(|p| {
            RepositoryLinks::primary_for(&links, &p.link.url).eq_ignore_ascii_case(owner)
        });
        let Some(group) = groups.next() else {
            return Ok((Vec::new(), None));
        };
        if groups.next().is_some() {
            return Err(Error::Conflict(
                "Multiple saved groups match this project. Review them in Installations first."
                    .into(),
            ));
        }
        let names: BTreeMap<_, _> = listed
            .into_iter()
            .map(|(f, _)| (f.path.to_lowercase(), f.path))
            .collect();
        let files = group
            .files
            .into_iter()
            .map(|(key, sha256)| ProjectFile {
                path: names.get(&key).cloned().unwrap_or(key),
                sha256,
            })
            .collect();
        Ok((files, group.link.validated()?.installer_url))
    }

    pub fn package_versions(&self, install_id: &str) -> Result<BTreeMap<String, String>> {
        let builds = self.builds_offline();
        let t = self.match_target(&builds, install_id)?;
        self.package_versions_for_target(t)
    }

    pub(crate) fn package_versions_for_target(
        &self,
        t: Target<'_>,
    ) -> Result<BTreeMap<String, String>> {
        let file = matches_path(&self.dirs, t.install)?;
        Ok(read_matches(&file, &t.install.id)?.package_versions)
    }

    /// A player-confirmed version belongs to the project across downloads, never
    /// to a particular installer release or to the deployment engine.
    pub fn save_package_version(
        &self,
        install_id: &str,
        key: &str,
        version: Option<String>,
    ) -> Result<()> {
        let builds = self.builds_offline();
        let t = self.match_target(&builds, install_id)?;
        let version = validated_version(version.as_deref())?;
        let file = matches_path(&self.dirs, t.install)?;
        let mut saved = read_matches(&file, install_id)?;
        if !saved.package_versions.contains_key(key)
            && !self.packages().iter().any(|p| p.key == key)
        {
            return Err(Error::NotFound(key.into()));
        }
        if let Some(version) = version {
            saved.package_versions.insert(key.to_owned(), version);
        } else {
            saved.package_versions.remove(key);
        }
        write_json_atomic(&file, &saved)
    }

    /// Both edits must name a currently enumerated file in the still-active game,
    /// and the bytes must be identical to the file the player reviewed.
    fn checked_file(
        &self,
        install_id: &str,
        path: &str,
        expected_sha: &str,
    ) -> Result<(PathBuf, Matches, PathBuf)> {
        let builds = self.builds_offline();
        let t = self.match_target(&builds, install_id)?;
        let file = matches_path(&self.dirs, t.install)?;
        let mut saved = read_matches(&file, install_id)?;
        let listed = self.matchable_files(t)?;
        let key = path.to_lowercase();
        saved.follow_asi_moves(&listed, &t.roots(), |k| k == key);
        let disk = reviewed_file(
            listed.iter().find(|(f, _)| f.path == path),
            &t.roots(),
            expected_sha,
        )?;
        Ok((file, saved, disk))
    }

    /// Save a single project association after validating every reviewed file.
    /// Individual links and versions survive both editing and removing the project.
    pub fn save_project_match(
        &self,
        install_id: &str,
        project: &str,
        files: &[ProjectFile],
        link: Option<ModLink>,
    ) -> Result<()> {
        let builds = self.builds_offline();
        let t = self.match_target(&builds, install_id)?;
        crate::ownership::check_target(t)?;
        let repos = self.config.repositories();
        let canonical = |url: &str| RepositoryLinks::primary_for(&repos, url).to_ascii_lowercase();
        let original = Repo::source_page(project)
            .ok_or_else(|| Error::Invalid("Invalid project URL".into()))?;
        let original = canonical(&original.web());
        let link = link.map(ModLink::validated).transpose()?;
        let file = matches_path(&self.dirs, t.install)?;
        let mut saved = read_matches(&file, install_id)?;
        let listed = self.matchable_files(t)?;
        if files.is_empty() || files.len() > listed.len() {
            return Err(Error::Invalid(
                "Review the project files before saving.".into(),
            ));
        }
        let roots = t.roots();
        let mut reviewed = BTreeMap::new();
        for member in files {
            if reviewed
                .insert(member.path.to_lowercase(), member.sha256.clone())
                .is_some()
            {
                return Err(Error::Invalid("Duplicate project file.".into()));
            }
            let listed = listed.iter().find(|(f, _)| f.path == member.path);
            reviewed_file(listed, &roots, &member.sha256)?;
        }
        saved.follow_asi_moves(&listed, &roots, |k| reviewed.contains_key(k));

        // Only the current project can be replaced. Resolving configured aliases
        // here also works when the primary/fallback setting changed after a save.
        let previous = saved
            .projects
            .iter()
            .position(|p| canonical(&p.link.url) == original)
            .or_else(|| {
                // A rename followed by an update can hide the saved project. Its old
                // group may reclaim it only if it still shares files and is stale.
                saved.projects.iter().position(|p| {
                    p.original_url
                        .as_ref()
                        .is_some_and(|u| canonical(u) == original)
                        && p.files.keys().any(|path| reviewed.contains_key(path))
                        && p.files.iter().any(|(path, hash)| {
                            if let Some(current) = reviewed.get(path) {
                                return current != hash;
                            }
                            let item = listed.iter().find(|(f, _)| f.path.to_lowercase() == *path);
                            reviewed_file(item, &roots, hash).is_err()
                        })
                })
            })
            .map(|index| saved.projects.swap_remove(index));
        if let Some(link) = link {
            let target = canonical(&link.url);
            if saved.projects.iter().any(|p| {
                canonical(&p.link.url) == target
                    || p.files.keys().any(|path| reviewed.contains_key(path))
            }) {
                return Err(Error::Conflict(
                    "Another saved project already uses that repository or one of these files."
                        .into(),
                ));
            }
            for (path, hash) in &reviewed {
                if let Some(record) = saved.links.get(path) {
                    // An earlier group rename can mask the original per-file URL.
                    // A new per-file edit always detaches the file from that group.
                    let covered = previous
                        .as_ref()
                        .is_some_and(|p| p.files.get(path) == Some(hash));
                    let owner = canonical(&record.link.url);
                    // The displayed project's own files may have been updated since
                    // their per-file review. We have just verified the new bytes.
                    if !covered && owner != original && (record.sha256 != *hash || owner != target)
                    {
                        return Err(Error::Conflict("A file has a different link. Review the file before saving this project.".into()));
                    }
                }
            }
            let source = previous.and_then(|p| p.original_url).unwrap_or(original);
            saved.projects.push(ProjectRecord {
                link,
                original_url: (source != target).then_some(source),
                files: reviewed,
            });
        } else if !previous.is_some_and(|p| {
            p.files
                .iter()
                .all(|(path, hash)| reviewed.get(path) == Some(hash))
        }) {
            return Err(Error::Conflict(
                "The saved project changed. Rescan before removing it.".into(),
            ));
        }
        write_json_atomic(&file, &saved)
    }

    /// Record or clear a version without creating or confirming a project link.
    pub fn save_version(
        &self,
        install_id: &str,
        path: &str,
        expected_sha: &str,
        version: Option<String>,
    ) -> Result<()> {
        let version = validated_version(version.as_deref())?;
        let (file, mut saved, disk) = self.checked_file(install_id, path, expected_sha)?;
        let key = path.to_lowercase();
        let record = saved.links.get_mut(&key);
        let token = TokenPath::parse(path)?;
        let name = token.file_name();
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
        let manifest = companion(&disk, stem)
            .and_then(|dir| metadata(&dir, "MANIFEST.txt"))
            .and_then(|text| manifest_version(&text, name, stem, expected_sha));
        let hits = HashMatches::for_file(name, expected_sha, &payload_matches(&self.dirs));
        if matches!(manifest, Some(("manifest", Some(_))))
            || hits
                .version(
                    record.as_ref().map(|r| &r.link),
                    &self.config.repositories(),
                )
                .is_some()
        {
            return Err(Error::Invalid(
                "This file's version was verified automatically.".into(),
            ));
        }
        // A changed file still requires an explicit review of the old project association.
        if let Some(record) = record.filter(|r| r.sha256 == expected_sha) {
            record.link.version = version.clone();
        }
        if let Some(version) = version {
            saved
                .versions
                .entry(key)
                .or_default()
                .insert(expected_sha.into(), version);
        } else if let Some(versions) = saved.versions.get_mut(&key) {
            versions.remove(expected_sha);
            if versions.is_empty() {
                saved.versions.remove(&key);
            }
        }
        write_json_atomic(&file, &saved)
    }

    /// Only a sidecar under this game's GTA VIsta profile is written.
    pub fn save_match(
        &self,
        install_id: &str,
        path: &str,
        expected_sha: &str,
        link: Option<ModLink>,
    ) -> Result<()> {
        let (file, mut saved, _) = self.checked_file(install_id, path, expected_sha)?;
        let key = path.to_lowercase();
        if let Some(link) = link {
            let mut link = link.validated()?;
            if link.version.is_none() {
                link.version = saved
                    .versions
                    .get(&key)
                    .and_then(|v| v.get(expected_sha))
                    .cloned();
            }
            let record = Record {
                path: TokenPath::parse(path)?,
                sha256: expected_sha.into(),
                link,
            };
            saved.links.insert(key.clone(), record);
        } else {
            saved.links.remove(&key);
        }
        saved.projects.retain_mut(|p| {
            p.files.remove(&key);
            !p.files.is_empty()
        });
        write_json_atomic(&file, &saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_members_follow_moves_through_aliases_but_keep_the_reviewed_digests() {
        use crate::{config::Origin, crypto::sha256_bytes, engine::SystemProbe, net::Net};
        use std::sync::Arc;
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("runner");
        fs::create_dir_all(bin.join("mods")).unwrap();
        fs::create_dir_all(bin.join("plugins")).unwrap();
        let exe = bin.join("vodka.exe");
        fs::write(&exe, b"fixture").unwrap();
        fs::write(bin.join("mods/Menu.asi"), b"menu").unwrap();
        fs::write(bin.join("mods/Main.dll"), b"old").unwrap();
        let mut session = Session::open_at(
            tmp.path().join("home"),
            Arc::new(Net::new().unwrap()),
            Arc::new(SystemProbe),
        )
        .unwrap();
        let id = session.config.upsert_install(Install {
            id: Install::id_for(&exe),
            build_id: "vodka".into(),
            exe,
            label: "Fixture".into(),
            origin: Origin::Manual,
            mods_dir: Some(bin.join("mods")),
            version: None,
        });
        let links = session.config.repositories();
        let primary = &links[0].primary_url;
        let fallback = links[0].fallback_url.as_ref().unwrap();
        let files = [
            ProjectFile {
                path: "{mods}/Menu.asi".into(),
                sha256: sha256_bytes(b"menu"),
            },
            ProjectFile {
                path: "{mods}/Main.dll".into(),
                sha256: sha256_bytes(b"old"),
            },
        ];
        session
            .save_project_match(
                &id,
                primary,
                &files,
                Some(ModLink {
                    url: primary.clone(),
                    method: Method::Unknown,
                    installer_url: Some("https://github.com/o/installer/releases".into()),
                    version: None,
                }),
            )
            .unwrap();
        fs::rename(bin.join("mods/Menu.asi"), bin.join("plugins/Menu.asi")).unwrap();
        fs::write(bin.join("mods/Main.dll"), b"updated").unwrap();
        let (group, installer) = session.installation_members(&id, fallback).unwrap();
        assert_eq!(
            installer.as_deref(),
            Some("https://github.com/o/installer/releases")
        );
        assert_eq!(group.len(), 2);
        assert!(
            group
                .iter()
                .any(|f| f.path == "{exe}/plugins/Menu.asi" && f.sha256 == files[0].sha256)
        );
        assert!(
            group
                .iter()
                .any(|f| f.path == "{mods}/Main.dll" && f.sha256 == files[1].sha256)
        );
        assert!(
            session
                .installation_members(&id, "https://github.com/another/project")
                .unwrap()
                .0
                .is_empty()
        );
    }

    fn payload(version: &str, project: &str) -> PayloadMatch {
        PayloadMatch {
            entry: String::new(),
            filename: "Script.Luau".into(),
            sha256: "a".repeat(64),
            version: version.into(),
            project: Some(project.into()),
            installer_url: Some("https://git.gtahub.st/o/installer/releases".into()),
        }
    }

    #[test]
    fn competing_installers_and_a_different_saved_project_are_not_guessed() {
        let project = "https://github.com/o/project";
        let first = payload("v1", project);
        let mut second = payload("v1", project);
        second.installer_url = Some("https://github.com/o/setup/releases".into());
        let hits = HashMatches::for_file("script.luau", &"a".repeat(64), &[first, second]);
        assert!(
            hits.installer(&Repo::source_page(project).unwrap())
                .is_none()
        );
        assert_eq!(hits.version(None, &[]).as_deref(), Some("v1"));
        let link = ModLink {
            url: "https://github.com/other/project".into(),
            installer_url: None,
            method: Method::Manual,
            version: None,
        };
        assert!(hits.version(Some(&link), &[]).is_none());
    }

    #[test]
    fn linked_backup_recognizes_the_primary_payload_but_not_the_installer() {
        let links = crate::config::AppConfig::default().repositories();
        let project = &links[0];
        let backup = project.fallback_url.as_ref().unwrap();
        let mut link = ModLink {
            url: backup.clone(),
            installer_url: None,
            method: Method::Manual,
            version: None,
        };
        let primary = payload("v1", &project.primary_url);
        let hits = HashMatches::for_file(
            "script.luau",
            &"a".repeat(64),
            &[primary, payload("v1", backup)],
        );
        assert!(hits.version(Some(&link), &[]).is_none());
        assert_eq!(hits.version(Some(&link), &links).as_deref(), Some("v1"));
        link.url = project
            .installer_url
            .as_ref()
            .unwrap()
            .trim_end_matches("/releases")
            .into();
        assert!(hits.version(Some(&link), &links).is_none());
    }

    #[test]
    fn staged_files_require_an_exact_name_hash_and_unambiguous_version_and_project() {
        let project = "https://github.com/o/project";
        let other = "https://github.com/other/project";
        let hits =
            |rows: &[PayloadMatch]| HashMatches::for_file("script.luau", &"A".repeat(64), rows);
        let exact = hits(&[payload("v1", project), payload("v1", project)]);
        assert_eq!(exact.version(None, &[]).as_deref(), Some("v1"));
        assert_eq!(exact.projects.len(), 1);
        let repo = Repo::source_page(project).unwrap();
        assert_eq!(
            exact.installer(&repo).as_deref(),
            Some("https://git.gtahub.st/o/installer/releases")
        );
        assert!(
            hits(&[payload("v1", project), payload("v2", project)])
                .version(None, &[])
                .is_none()
        );
        assert!(
            hits(&[payload("v1", project), payload("v1", other)])
                .version(None, &[])
                .is_none()
        );
        let mut wrong_hash = payload("v1", project);
        wrong_hash.sha256 = "b".repeat(64);
        let mut wrong_name = payload("v1", project);
        wrong_name.filename = "other.luau".into();
        assert!(hits(&[wrong_hash, wrong_name]).version(None, &[]).is_none());
        let mut no_project = payload("v1", project);
        no_project.project = None;
        let standalone = hits(&[no_project]);
        assert_eq!(standalone.version(None, &[]).as_deref(), Some("v1"));
        assert!(standalone.projects.is_empty());
    }
}
