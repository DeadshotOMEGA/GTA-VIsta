//! Download receipts belong to this profile. They never grant deployment rights.
//! A successful transfer is durable before extraction, so a failed stage can be retried offline.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tempfile::Builder;

use crate::archive;
use crate::catalog::{Catalog, CatalogMod};
use crate::config::{AppConfig, write_json_atomic};
use crate::crypto::{sha256_bytes, sha256_file};
use crate::error::{Error, IoContext, Result};
use crate::forge::Repo;
use crate::library::download_with_fallback;
use crate::model::{Asset, ModVersion};
use crate::net::Progress;
use crate::ownership::{Protected, overlaps, path_key};
use crate::paths::{DataDirs, check_relative, redact};
use crate::project::installer_link;
use crate::session::Session;

mod guide;
mod inspection;
mod retention;
pub use guide::PackageGuidance;
pub use inspection::StageInspection;
pub(crate) use inspection::support_directory as stage_support_directory;
pub use retention::RetentionReport;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Folder {
    Downloads,
    Staging,
    Applications,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Downloaded,
    Staged,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    Exe,
    Bat,
    Manual,
    Mixed,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageInfo {
    #[serde(skip_deserializing, skip_serializing_if = "BTreeMap::is_empty")]
    pub payloads: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<crate::model::ReleaseIdentity>,
    pub id: String,
    pub key: String,
    pub name: String,
    pub project: Option<String>,
    pub version: String,
    pub url: String,
    pub status: Status,
    pub downloads: bool,
    pub filename: String,
    /// Actual transfer size, including for legacy receipts and assets with no published digest.
    #[serde(skip_deserializing)]
    pub size: u64,
    pub digest: String,
    pub method: Method,
    pub files: Vec<String>,
    /// Live, display-only findings. Never restore these from the receipt or
    /// expand the list of original files eligible for framework setup.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub inspection: Option<StageInspection>,
    /// Present only on the response that requires a one-time decision.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub stage_review: Option<archive::StageReview>,
    pub stage_error: Option<String>,
    pub installer_url: Option<String>,
    /// The alternate project that supplied verified bytes. The receipt URL stays the original.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_used: Option<String>,
    pub downloaded_at: String,
}

/// Approval is valid for exactly one attempt, bound to the checked download
/// and its destination. A digest alone does not constitute permission.
pub(crate) struct PendingStage {
    digest: String,
    file: PathBuf,
    root: PathBuf,
    fresh: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct Receipt {
    info: PackageInfo,
    download: PathBuf,
    size: u64,
    stage: Option<PathBuf>,
    // Keep relative paths and original checksums even if staged files are later moved.
    payloads: BTreeMap<String, String>,
    entries: Vec<archive::Entry>,
    #[serde(default)]
    tree: BTreeMap<String, String>,
}

pub struct PayloadMatch {
    pub entry: String,
    pub filename: String,
    pub sha256: String,
    pub version: String,
    pub project: Option<String>,
    pub installer_url: Option<String>,
}

pub fn payload_matches(dirs: &DataDirs) -> Vec<PayloadMatch> {
    let mut hits = Vec::new();
    for r in receipts(dirs) {
        for (path, sha256) in r.payloads {
            hits.push(PayloadMatch {
                entry: path.clone(),
                filename: path.rsplit('/').next().unwrap_or_default().into(),
                sha256,
                version: r.info.version.clone(),
                project: r.info.project.clone(),
                installer_url: r.info.installer_url.clone(),
            });
        }
    }
    hits
}

fn folder_path(dirs: &DataDirs, config: &AppConfig, folder: Folder) -> PathBuf {
    match folder {
        Folder::Downloads => config
            .downloads_dir
            .clone()
            .unwrap_or_else(|| dirs.downloads()),
        Folder::Staging => config
            .staging_dir
            .clone()
            .unwrap_or_else(|| dirs.home.join("staging")),
        Folder::Applications => config
            .applications_dir
            .clone()
            .unwrap_or_else(|| dirs.home.join("applications")),
    }
}

fn linked(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.is_symlink()
}

fn plain(path: &Path, directory: bool) -> bool {
    let Ok(m) = path.symlink_metadata() else {
        return false;
    };
    !linked(&m) && if directory { m.is_dir() } else { m.is_file() }
}

// Browsers append a counter if the original filename already exists.
// Never use a local filename as the destination or infer a release from it.
fn matches_download(name: &str, expected: &str) -> bool {
    if name.eq_ignore_ascii_case(expected) {
        return true;
    }
    let Some((stem, ext)) = expected.rsplit_once('.') else {
        return false;
    };
    let Some((base, number)) = name.rsplit_once(" (") else {
        return false;
    };
    let Some((n, suffix)) = number.split_once(").") else {
        return false;
    };
    ext.eq_ignore_ascii_case("zip")
        && suffix.eq_ignore_ascii_case(ext)
        && base.eq_ignore_ascii_case(stem)
        && !n.is_empty()
        && n.bytes().all(|b| b.is_ascii_digit())
}

pub(crate) fn validate_root(s: &Session, path: &Path) -> Result<PathBuf> {
    if !path.is_absolute()
        || path.parent().is_none()
        || path
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return Err(Error::Other(
            "Choose an absolute folder path below a drive root.".into(),
        ));
    }
    for p in path.ancestors() {
        if p.symlink_metadata().is_ok() && !plain(p, true) {
            return Err(Error::Other(
                "Storage cannot use a file, link or junction.".into(),
            ));
        }
    }
    let key = path_key(path)?;
    Protected::read()?.check(path)?;
    let home = path_key(&s.dirs.home)?;
    if overlaps(&home, &key)
        && key != home.join("downloads")
        && key != home.join("staging")
        && key != home.join("applications")
    {
        return Err(Error::Other(
            "Choose a folder outside GTA VIsta's private app data.".into(),
        ));
    }
    let builds = s.builds_offline();
    for game in &s.config.installs {
        let mods = builds
            .iter()
            .find(|b| b.id == game.build_id)
            .map(|b| game.roots(b).mods)
            .or_else(|| game.mods_dir.clone())
            .unwrap_or_else(|| game.exe_dir().join("mods"));
        if overlaps(&key, &path_key(&game.root())?) || overlaps(&key, &path_key(&mods)?) {
            return Err(Error::Other(
                "Choose a storage folder separate from all games and mods.".into(),
            ));
        }
        crate::locations::check_storage(s, game, &key)?;
    }
    Ok(key)
}

fn resolve_folder(s: &Session, config: &AppConfig, folder: Folder) -> Result<PathBuf> {
    let dir = folder_path(&s.dirs, config, folder);
    let key = validate_root(s, &dir)?;
    for other in [Folder::Downloads, Folder::Staging, Folder::Applications] {
        if std::mem::discriminant(&other) != std::mem::discriminant(&folder)
            && overlaps(&key, &path_key(&folder_path(&s.dirs, config, other))?)
        {
            return Err(Error::Other(
                "Downloads, Staging and Applications must be separate folders.".into(),
            ));
        }
    }
    fs::create_dir_all(&dir).ctx(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

fn records_dir(dirs: &DataDirs) -> PathBuf {
    dirs.home.join("packages")
}

fn read_receipt(dirs: &DataDirs, id: &str) -> Result<Receipt> {
    if id.len() != 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::Other("Invalid package ID.".into()));
    }
    let path = records_dir(dirs).join(format!("{id}.json"));
    let mut r: Receipt =
        serde_json::from_slice(&fs::read(&path).ctx(|| "reading download receipt".into())?)
            .ctx(|| "parsing download receipt".into())?;
    if r.info.id != id
        || archive::package_format(&r.info.filename)
            .is_none_or(|format| r.size > format.download_limit())
        || r.entries.len() > archive::MAX_ENTRIES
        || r.entries
            .iter()
            .any(|e| e.path.is_empty() || e.path.len() > 4096 || check_relative(&e.path).is_err())
    {
        return Err(Error::Other("Invalid download receipt.".into()));
    }
    r.info.size = r.size;
    Ok(r)
}

fn receipts(dirs: &DataDirs) -> Vec<Receipt> {
    let Ok(entries) = fs::read_dir(records_dir(dirs)) else {
        return vec![];
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension()? != "json" || !plain(&path, false) {
                return None;
            }
            read_receipt(dirs, path.file_stem()?.to_str()?).ok()
        })
        .collect()
}

fn present(file: &Path, size: u64) -> bool {
    plain(file, false) && file.metadata().is_ok_and(|m| m.len() == size)
}

impl Receipt {
    fn save(&self, dirs: &DataDirs) -> Result<()> {
        write_json_atomic(
            &records_dir(dirs).join(format!("{}.json", self.info.id)),
            self,
        )
    }

    fn download_file(&self) -> PathBuf {
        self.download.join(&self.info.filename)
    }

    fn available(&self) -> bool {
        plain(&self.download, true) && present(&self.download_file(), self.size)
    }

    fn staged(&self, valid_root: impl FnOnce(&Path) -> bool) -> Option<&Path> {
        let dir = self.stage.as_deref()?;
        if self.entries.is_empty()
            || !dir.file_name()?.to_str()?.starts_with("VIsta-")
            || !valid_root(dir.parent()?)
            || !plain(dir, true)
        {
            return None;
        }
        // Do not follow a replaced subfolder even when checking original files.
        let mut checked = BTreeSet::new();
        for entry in &self.entries {
            for (i, _) in entry.path.match_indices('/') {
                let parent = &entry.path[..i];
                if checked.insert(parent) && !plain(&dir.join(parent), true) {
                    return None;
                }
            }
            if !present(&dir.join(&entry.path), entry.size) {
                return None;
            }
        }
        Some(dir)
    }

    fn current(&self, valid_root: impl FnOnce(&Path) -> bool) -> Option<PackageInfo> {
        let mut info = self.info.clone();
        info.payloads.clone_from(&self.payloads);
        info.downloads = self.available();
        if let Some(stage) = self.staged(valid_root) {
            info.status = Status::Staged;
            info.inspection = Some(inspection::scan(stage));
        } else if info.downloads {
            info.status = Status::Downloaded;
            info.method = Method::Unknown;
            info.files.clear();
        } else {
            return None;
        }
        Some(info)
    }
}

// A unique directory per transfer prevents equal filenames across releases or sources
// from overwriting one another or touching any existing files in the chosen directory.
fn fresh_dir(root: &Path, info: &PackageInfo) -> Result<tempfile::TempDir> {
    let label = format!("{}-{}", info.name, info.version)
        .chars()
        .take(55)
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect::<String>();
    Builder::new()
        .prefix(&format!("VIsta-{label}-"))
        .tempdir_in(root)
        .ctx(|| format!("creating a package folder in {}", root.display()))
}

fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn classify(entries: &[archive::Entry]) -> (Method, Vec<String>) {
    let (mut exe, mut bat, mut payload) = (vec![], vec![], vec![]);
    for entry in entries {
        let path = &entry.path;
        let name = path.rsplit('/').next().unwrap_or_default().to_lowercase();
        let ext = extension(&name);
        if name.starts_with("uninstall")
            || name.starts_with("unins0")
            || inspection::french_uninstaller(&name)
        {
            continue;
        }
        match ext.as_str() {
            "exe" | "msi" => exe.push(path.clone()),
            "bat" | "cmd" => bat.push(path.clone()),
            "dll" | "asi" | "luau" => payload.push(path.clone()),
            _ => {}
        }
    }
    let method = match (!exe.is_empty(), !bat.is_empty(), !payload.is_empty()) {
        (true, false, false) => Method::Exe,
        (false, true, false) => Method::Bat,
        (false, false, true) => Method::Manual,
        (false, false, false) => Method::Unknown,
        _ => Method::Mixed,
    };
    exe.extend(bat);
    exe.extend(payload);
    (method, exe)
}

impl Session {
    pub fn storage_path(&self, folder: Folder) -> PathBuf {
        folder_path(&self.dirs, &self.config, folder)
    }

    pub fn storage_folder(&self, folder: Folder) -> Result<PathBuf> {
        resolve_folder(self, &self.config, folder)
    }

    pub fn set_storage(&mut self, folder: Folder, path: Option<PathBuf>) -> Result<()> {
        let mut config = self.config.clone();
        match folder {
            Folder::Downloads => config.downloads_dir = path,
            Folder::Staging => config.staging_dir = path,
            Folder::Applications => config.applications_dir = path,
        }
        crate::applications::check_location(
            self,
            &folder_path(&self.dirs, &config, folder),
            matches!(folder, Folder::Applications),
        )?;
        let dir = resolve_folder(self, &config, folder)?;
        // Test write access without ever opening an existing file.
        tempfile::tempfile_in(&dir)
            .ctx(|| format!("checking write access to {}", dir.display()))?;
        config.save(&self.dirs.config_file())?;
        self.config = config;
        Ok(())
    }

    fn with_installer(&self, mut info: PackageInfo) -> PackageInfo {
        if let Some(project) = &info.project
            && let Some(links) = self.config.repositories_for(project)
        {
            info.installer_url = links.installer_url;
        }
        info
    }

    pub fn packages(&self) -> Vec<PackageInfo> {
        // Storage settings can change. Check each historical staging root once.
        let mut roots = BTreeMap::new();
        let preferences = guide::Preferences::load(self).ok();
        let mut list: Vec<_> = receipts(&self.dirs)
            .into_iter()
            .filter_map(|r| {
                r.current(|root| {
                    *roots
                        .entry(root.to_owned())
                        .or_insert_with(|| validate_root(self, root).is_ok())
                })
            })
            .map(|mut info| {
                if let Some(p) = &preferences {
                    p.apply(&mut info)
                }
                self.with_installer(info)
            })
            .collect();
        list.sort_by(|a, b| b.downloaded_at.cmp(&a.downloaded_at));
        list
    }

    pub fn package_folder(&self, id: &str, folder: Folder) -> Result<PathBuf> {
        let r = read_receipt(&self.dirs, id)?;
        let dir = match folder {
            Folder::Downloads => Some(r.download),
            Folder::Staging => r.stage,
            Folder::Applications => None,
        }
        .filter(|p| {
            plain(p, true)
                && p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("VIsta-"))
        })
        .ok_or_else(|| Error::Other("The package folder is no longer available.".into()))?;
        validate_root(
            self,
            dir.parent()
                .ok_or_else(|| Error::Other("Invalid package path.".into()))?,
        )?;
        Ok(dir)
    }

    /// Read the receipt and verify the current stage without extracting anything.
    pub(crate) fn package_stage(&self, id: &str) -> Result<(PackageInfo, PathBuf)> {
        let receipt = read_receipt(&self.dirs, id)?;
        let root = receipt
            .staged(|p| validate_root(self, p).is_ok())
            .ok_or_else(|| Error::Invalid("Stage the complete package first.".into()))?
            .to_owned();
        Ok((receipt.info, root))
    }

    pub(crate) fn app_stage(
        &self,
        id: &str,
    ) -> Result<(PackageInfo, PathBuf, BTreeMap<String, String>)> {
        let r = read_receipt(&self.dirs, id)?;
        let stage = r
            .staged(|p| validate_root(self, p).is_ok())
            .ok_or_else(|| Error::Invalid("Stage the complete package first.".into()))?
            .to_owned();
        let mut tree = r.tree.clone();
        if tree.is_empty() {
            // Reconstruct legacy evidence from the verified original, never from a mutable stage.
            let file = r.download_file();
            if !r.available() || sha256_file(&file)? != r.info.digest {
                return Err(Error::Invalid(
                    "Download the original archive again to verify this older stage.".into(),
                ));
            }
            let tmp = tempfile::tempdir().ctx(|| "Checking original archive".into())?;
            let entries =
                archive::extract_package_checked(&file, tmp.path(), &r.info.filename, false)?;
            for e in entries {
                tree.insert(e.path.clone(), sha256_file(&tmp.path().join(e.path))?);
            }
        }
        Ok((r.info, stage, tree))
    }

    /// Accept only a release chosen by the loaded catalog. The webview cannot supply
    /// its own download URL, output path, launch command or expected digest.
    pub fn download_mod(
        &self,
        catalog: &Catalog,
        key: &str,
        version: &str,
        progress: Progress,
    ) -> Result<PackageInfo> {
        self.store_release(catalog, key, version, None, progress)
    }

    /// Read a browser download picked in a native file dialog. Preserve the original
    /// and use exactly the same release constraints and archive checks as network transfers.
    pub fn stage_local_release(
        &self,
        catalog: &Catalog,
        key: &str,
        version: &str,
        file: &Path,
    ) -> Result<PackageInfo> {
        self.store_release(catalog, key, version, Some(file), &|_, _| {})
    }

    /// A project ZIP selected by the user has local evidence only.
    pub fn import_project_zip(
        &self,
        catalog: &Catalog,
        key: &str,
        file: &Path,
    ) -> Result<PackageInfo> {
        let cm = catalog
            .get(key)
            .ok_or_else(|| Error::NotFound(key.into()))?;
        let project = self
            .config
            .sources
            .iter()
            .find(|s| s.enabled && s.id == cm.source_id)
            .and_then(|s| s.repository())
            .filter(|repo| {
                Repo::source_page(&cm.entry.homepage)
                    .is_some_and(|p| p.web().eq_ignore_ascii_case(&repo.web()))
            })
            .ok_or_else(|| Error::Invalid("Choose an enabled repository source.".into()))?;
        if cm.entry.latest().is_some() {
            return Err(Error::Invalid(
                "Use the ZIP import for the published release.".into(),
            ));
        }
        let asset = Asset {
            url: project.web(),
            sha256: String::new(),
            size: 0,
        };
        let receipt = self.save_asset(cm, "Local ZIP", &asset, None, Some(file), &|_, _| {})?;
        self.finish_transfer(receipt)
    }

    /// Only the native picker can request a move. Save the receipt first, then
    /// recheck both files so a failed transfer never costs the user their ZIP.
    pub fn finish_zip_move(&self, original: &Path, pkg: &PackageInfo) -> Result<()> {
        let keep = || Error::Invalid("The original ZIP was kept in place.".into());
        if pkg.stage_error.is_some()
            || !pkg.filename.to_ascii_lowercase().ends_with(".zip")
            || !plain(original, false)
            || !original
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| matches_download(s, &pkg.filename))
        {
            return Err(keep());
        }
        let parent = original.parent().ok_or_else(keep)?;
        validate_root(self, parent)?;
        crate::applications::check_location(self, original, false)?;
        let source = path_key(original)?;
        for root in [
            self.dirs.home.clone(),
            self.storage_path(Folder::Applications),
            self.storage_path(Folder::Staging),
            self.storage_path(Folder::Downloads),
        ] {
            if source.starts_with(path_key(&root)?) {
                return Err(keep());
            }
        }
        let receipt = read_receipt(&self.dirs, &pkg.id)?;
        let saved = self
            .package_folder(&pkg.id, Folder::Downloads)?
            .join(&receipt.info.filename);
        if receipt.info.filename != pkg.filename
            || receipt.info.digest != pkg.digest
            || path_key(&saved)? == source
            || !plain(&saved, false)
            || sha256_file(&saved)? != pkg.digest
            || !present(original, receipt.size)
            || sha256_file(original)? != pkg.digest
        {
            return Err(keep());
        }
        fs::remove_file(original).ctx(|| "Finishing ZIP move".into())
    }

    fn store_release(
        &self,
        catalog: &Catalog,
        key: &str,
        version: &str,
        local: Option<&Path>,
        progress: Progress,
    ) -> Result<PackageInfo> {
        let receipt = self.save_release(catalog, key, version, local, progress)?;
        self.finish_transfer(receipt)
    }

    fn finish_transfer(&self, receipt: Receipt) -> Result<PackageInfo> {
        if self.config.auto_stage_downloads {
            return self.stage_download(&receipt.info.id);
        }
        receipt
            .current(|dir| validate_root(self, dir).is_ok())
            .map(|info| self.with_installer(info))
            .ok_or_else(|| Error::Other("The original download is no longer available.".into()))
    }

    /// Transfer only. Saving a receipt must work even when staging is unavailable.
    fn save_release(
        &self,
        catalog: &Catalog,
        key: &str,
        version: &str,
        local: Option<&Path>,
        progress: Progress,
    ) -> Result<Receipt> {
        let cm = catalog
            .get(key)
            .ok_or_else(|| Error::NotFound(key.into()))?;
        let release = cm
            .entry
            .version(version)
            .filter(|v| v.available)
            .ok_or_else(|| Error::NotFound(version.into()))?;
        self.save_asset(cm, version, &release.asset, Some(release), local, progress)
    }

    fn save_asset(
        &self,
        cm: &CatalogMod,
        version: &str,
        asset: &Asset,
        release: Option<&ModVersion>,
        local: Option<&Path>,
        progress: Progress,
    ) -> Result<Receipt> {
        let key = &cm.key;
        let identity = release.and_then(|r| r.identity.as_ref());
        let url = reqwest::Url::parse(&asset.url)
            .map_err(|_| Error::Invalid("invalid download link".into()))?;
        if url.scheme() != "https"
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(Error::Invalid("release downloads require HTTPS".into()));
        }
        let filename = if release.is_none() {
            let name = local
                .and_then(Path::file_name)
                .and_then(|n| n.to_str())
                .filter(|n| archive::package_format(n) == Some(archive::PackageFormat::Zip))
                .ok_or_else(|| Error::Invalid("Choose a ZIP file.".into()))?;
            check_relative(name).map_err(Error::Invalid)?;
            name.to_owned()
        } else {
            archive::single_name(&asset.url)?
        };
        let format = archive::package_format(&filename).ok_or_else(|| {
            Error::UnsafeArchive(format!("unsupported package name '{filename}'"))
        })?;
        let limit = format.download_limit();
        if asset.size > limit {
            return Err(Error::DownloadTooLarge {
                limit_mib: limit >> 20,
            });
        }
        // Older releases may reuse a tag, URL or filename. Compare all the
        // publisher's evidence, and retain the old ID when the bytes agree.
        let mut matches: Vec<_> = receipts(&self.dirs)
            .into_iter()
            .filter(|r| {
                r.info.key == *key
                    && r.info.version == version
                    && r.info.url == asset.url
                    && r.info.filename == filename
                    && (asset.size == 0 || asset.size == r.size)
                    && (asset.sha256.is_empty()
                        || asset.sha256.eq_ignore_ascii_case(&r.info.digest))
            })
            .collect();
        matches.sort_by(|a, b| b.info.downloaded_at.cmp(&a.info.downloaded_at));
        if local.is_none()
            && let Some(prev) = matches.first()
            && (!asset.sha256.is_empty()
                || identity.is_none_or(|a| {
                    prev.info
                        .identity
                        .as_ref()
                        .is_some_and(|b| a.asset_id != 0 && a.same_asset(b))
                }))
            && prev.available()
            && self
                .package_folder(&prev.info.id, Folder::Downloads)
                .is_ok()
            && sha256_file(&prev.download_file())? == prev.info.digest
        {
            return Ok(matches.swap_remove(0));
        }
        let mut info = PackageInfo {
            payloads: BTreeMap::new(),
            identity: identity.cloned(),
            id: String::new(),
            key: key.clone(),
            name: cm.entry.name.clone(),
            version: version.into(),
            project: Repo::source_page(&cm.entry.homepage).map(|p| p.web()),
            filename,
            size: 0,
            digest: String::new(),
            url: asset.url.clone(),
            downloads: true,
            status: Status::Downloaded,
            method: Method::Unknown,
            inspection: None,
            stage_review: None,
            stage_error: None,
            files: vec![],
            installer_url: release
                .and_then(|r| r.changelog.as_ref())
                .and_then(|notes| notes.values().find_map(|n| installer_link(n))),
            fallback_used: None,
            downloaded_at: String::new(),
        };
        let root = self.storage_folder(Folder::Downloads)?;
        let temp = fresh_dir(&root, &info)?;
        let part = temp.path().join(".transfer.part");
        let max = if asset.size == 0 { limit } else { asset.size };
        let mut expected = asset.sha256.clone();
        if let Some(file) = local {
            if !plain(file, false)
                || !file
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| matches_download(n, &info.filename))
            {
                return Err(Error::Other(format!(
                    "Choose the original file named {}.",
                    info.filename
                )));
            }
            let size = file
                .metadata()
                .ctx(|| "checking local release".into())?
                .len();
            if asset.size != 0 && size != asset.size {
                return Err(Error::SizeMismatch {
                    expected: asset.size,
                    actual: size,
                });
            }
            if size > limit {
                return Err(Error::DownloadTooLarge {
                    limit_mib: limit >> 20,
                });
            }
            fs::copy(file, &part).ctx(|| "copying local release".into())?;
        } else if let Err(first) =
            download_with_fallback(self.engine.http.as_ref(), &asset.url, &part, max, progress)
        {
            if !matches!(
                first.kind(),
                "network" | "not_found" | "timeout" | "server" | "rate_limited" | "forbidden"
            ) {
                return Err(first);
            }
            let Some(primary) = info.project.as_deref().and_then(Repo::source_page) else {
                return Err(first);
            };
            let Some(fallback) = self
                .config
                .repositories_for(&primary.web())
                .and_then(|links| links.alternate(&primary))
            else {
                return Err(first);
            };
            expected = crate::fallback::download(
                self.engine.http.as_ref(),
                crate::fallback::Request {
                    primary: &primary,
                    fallback: &fallback,
                    version,
                    asset,
                    filename: &info.filename,
                },
                &part,
                progress,
            )
            .map_err(|second| match second {
                _ if first.network_info().is_some()
                    && second.network_info().is_none()
                    && matches!(second.kind(), "other" | "network" | "not_found") =>
                {
                    first
                }
                Error::Network(_) | Error::NotFound(_) | Error::Other(_) => {
                    Error::Network(format!(
                        "{} ({first}). Fallback {} ({second})",
                        primary.label(),
                        fallback.label()
                    ))
                }
                other => other,
            })?;
            info.fallback_used = Some(fallback.web());
        }
        let size = part
            .metadata()
            .ctx(|| "checking download size".into())?
            .len();
        if size == 0 || size > max || (asset.size > 0 && size != asset.size) {
            return Err(Error::SizeMismatch {
                expected: asset.size,
                actual: size,
            });
        }
        let digest = sha256_file(&part)?;
        if !expected.is_empty() && !digest.eq_ignore_ascii_case(&expected) {
            return Err(Error::HashMismatch {
                expected,
                actual: digest,
            });
        }
        if local.is_some() && format == archive::PackageFormat::Zip {
            archive::check_download_zip(&part)?;
        }
        if let Some(index) = matches.iter().position(|r| {
            r.info.digest == digest
                && r.available()
                && self.package_folder(&r.info.id, Folder::Downloads).is_ok()
                && sha256_file(&r.download_file()).is_ok_and(|h| h == digest)
        }) {
            let mut identical = matches.swap_remove(index);
            if identical.info.identity.as_ref() != identity {
                identical.info.identity = identity.cloned();
                identical.save(&self.dirs)?;
            }
            return Ok(identical);
        }
        fs::rename(&part, temp.path().join(&info.filename)).ctx(|| "saving download".into())?;
        info.downloaded_at = chrono::Utc::now().to_rfc3339();
        info.size = size;
        let mut receipt_key = format!("{key}\0{version}\0{}\0{digest}", asset.url);
        if release.is_none() {
            receipt_key.push('\0');
            receipt_key.push_str(&info.filename);
        }
        info.id = sha256_bytes(receipt_key.as_bytes());
        info.digest = digest;
        let previous = matches
            .into_iter()
            .find(|old| old.info.digest == info.digest);
        let mut receipt = Receipt {
            info,
            download: temp.path().to_owned(),
            size,
            stage: None,
            payloads: BTreeMap::new(),
            entries: vec![],
            tree: BTreeMap::new(),
        };
        // Replacing a lost archive must not orphan its valid stage or the
        // original payload evidence used to recognize installed files.
        if let Some(old) = previous {
            receipt.info.id = old.info.id;
            receipt.info.status = old.info.status;
            receipt.info.method = old.info.method;
            receipt.info.files = old.info.files;
            receipt.payloads = old.payloads;
            receipt.entries = old.entries;
            receipt.tree = old.tree;
            receipt.stage = old.stage;
        }
        receipt.save(&self.dirs)?;
        let _ = temp.keep();
        self.pending_stage().remove(&receipt.info.id);
        Ok(receipt)
    }

    pub fn stage_download(&self, id: &str) -> Result<PackageInfo> {
        self.extract_download(id, false)
    }

    fn pending_stage(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, PendingStage>> {
        self.engine
            .pending_stage
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    pub fn dismiss_large_stage(&self, id: &str, digest: &str) {
        let mut pending = self.pending_stage();
        if pending.get(id).is_some_and(|p| p.digest == digest) {
            pending.remove(id);
        }
    }

    pub fn confirm_large_stage(&self, id: &str, digest: &str) -> Result<PackageInfo> {
        let pending = self
            .pending_stage()
            .remove(id)
            .filter(|p| p.digest == digest)
            .ok_or_else(|| Error::Invalid("Staging request expired. Retry staging.".into()))?;
        self.stage_attempt(id, pending.fresh, Some(pending))
    }

    pub(crate) fn extract_download(&self, id: &str, fresh: bool) -> Result<PackageInfo> {
        // A retry always starts from the ordinary limits.
        self.pending_stage().remove(id);
        self.stage_attempt(id, fresh, None)
    }

    fn stage_attempt(
        &self,
        id: &str,
        fresh: bool,
        approval: Option<PendingStage>,
    ) -> Result<PackageInfo> {
        let mut receipt = read_receipt(&self.dirs, id)?;
        if let Some(p) = &approval
            && (p.digest != receipt.info.digest
                || p.file != receipt.download_file()
                || p.root != self.storage_path(Folder::Staging))
        {
            return Err(Error::Invalid(
                "Download or staging folder changed. Retry staging.".into(),
            ));
        }
        if !fresh
            && let Some(info) = receipt.current(|dir| validate_root(self, dir).is_ok())
            && info.status == Status::Staged
        {
            return Ok(self.with_installer(info));
        }
        if !receipt.available() {
            return Err(Error::Other(
                "The original download is no longer available.".into(),
            ));
        }
        let file = self
            .package_folder(id, Folder::Downloads)?
            .join(&receipt.info.filename);
        let digest = sha256_file(&file)?;
        if digest != receipt.info.digest {
            return Err(Error::HashMismatch {
                expected: receipt.info.digest,
                actual: digest,
            });
        }
        let result = (|| -> Result<()> {
            let root = self.storage_folder(Folder::Staging)?;
            let temp = fresh_dir(&root, &receipt.info)?;
            let entries = archive::extract_package_checked(
                &file,
                temp.path(),
                &receipt.info.filename,
                approval.is_some(),
            )?;
            if entries.is_empty() {
                return Err(Error::UnsafeArchive("empty package".into()));
            }
            let (method, files) = classify(&entries);
            let mut payloads = BTreeMap::new();
            for path in &files {
                if matches!(extension(path).as_str(), "dll" | "asi" | "luau") {
                    payloads.insert(path.clone(), sha256_file(&temp.path().join(path))?);
                }
            }
            receipt.info.status = Status::Staged;
            receipt.info.stage_error = None;
            receipt.info.method = method;
            receipt.info.files = files;
            receipt.payloads = payloads;
            receipt.tree = entries
                .iter()
                .map(|e| Ok((e.path.clone(), sha256_file(&temp.path().join(&e.path))?)))
                .collect::<Result<_>>()?;
            receipt.entries = entries;
            receipt.stage = Some(temp.path().to_owned());
            receipt.save(&self.dirs)?;
            receipt.info.inspection = Some(inspection::scan(temp.path()));
            let _ = temp.keep();
            Ok(())
        })();
        if let Err(err) = result {
            if let Error::LargeStage(review) = err {
                // Drop the scratch folder before returning to the UI. An intact
                // earlier stage stays usable if the user declines a fresh copy.
                if receipt.info.status == Status::Downloaded
                    && receipt.info.stage_error.take().is_some()
                {
                    receipt.save(&self.dirs)?;
                }
                let mut info = receipt
                    .current(|dir| validate_root(self, dir).is_ok())
                    .ok_or_else(|| Error::Other("The download is no longer available.".into()))?;
                info.stage_review = Some(review);
                self.pending_stage().insert(
                    id.to_owned(),
                    PendingStage {
                        digest,
                        file,
                        root: self.storage_path(Folder::Staging),
                        fresh,
                    },
                );
                return Ok(self.with_installer(info));
            }
            if fresh {
                // Keep the prior receipt and its staging folder intact if a fresh copy fails.
                return Err(err);
            }
            receipt.info.status = Status::Downloaded;
            receipt.info.stage_error = Some(redact(&err.to_string()));
            receipt.info.files.clear();
            receipt.info.method = Method::Unknown;
            receipt.stage = None;
            receipt.save(&self.dirs)?;
        }
        Ok(self.with_installer(receipt.info))
    }
}
