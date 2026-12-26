//! The local library: verified, extracted copies of mod versions in `library\<key>\<version>\`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::archive::{self, Entry, MAX_ARCHIVE_BYTES, remove_tree};
use crate::crypto::sha256_file;
use crate::error::{Error, IoContext, Result};
use crate::model::Asset;
use crate::net::{Http, Progress};
use crate::paths::DataDirs;

/// What is stored next to an extracted version.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Meta {
    pub key: String,
    pub version: String,
    pub asset_sha256: String,
    pub entries: Vec<Entry>,
    /// SHA-256 of every extracted file, by zip path.
    pub file_hashes: BTreeMap<String, String>,
    pub stored_at: String,
}

pub struct Item {
    pub dir: PathBuf,
    pub meta: Meta,
}

impl Item {
    pub fn file(&self, zip_path: &str) -> PathBuf {
        let mut p = self.dir.join("files");
        for seg in zip_path.split('/') {
            p.push(seg);
        }
        p
    }
}

fn safe(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.+".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn version_dir(dirs: &DataDirs, key: &str, version: &str) -> PathBuf {
    dirs.library().join(safe(key)).join(safe(version))
}

/// Returns the library copy if it is complete.
pub fn get(dirs: &DataDirs, key: &str, version: &str) -> Option<Item> {
    let dir = version_dir(dirs, key, version);
    let meta: Meta = serde_json::from_slice(&fs::read(dir.join("meta.json")).ok()?).ok()?;
    dir.join("files").is_dir().then_some(Item { dir, meta })
}

/// Makes sure a version is in the library: download, check the SHA-256 and size *before* opening the zip,
/// extract safely, mark read-only. An empty `asset.sha256` (a GitHub repo without digests) is accepted and
/// the computed hash is recorded.
pub fn ensure(
    http: &dyn Http,
    dirs: &DataDirs,
    key: &str,
    version: &str,
    asset: &Asset,
    progress: Progress,
) -> Result<Item> {
    if let Some(item) = get(dirs, key, version)
        && (asset.sha256.is_empty() || item.meta.asset_sha256 == asset.sha256)
    {
        return Ok(item);
    }
    let part = dirs
        .downloads()
        .join(format!("{}-{}.part", safe(key), safe(version)));
    let _ = fs::remove_file(&part);
    let max = if asset.size > 0 {
        asset.size
    } else {
        MAX_ARCHIVE_BYTES
    };
    download_with_fallback(http, &asset.url, &part, max, progress)?;

    let actual_size = fs::metadata(&part)
        .ctx(|| part.display().to_string())?
        .len();
    if asset.size > 0 && actual_size != asset.size {
        let _ = fs::remove_file(&part);
        return Err(Error::SizeMismatch {
            expected: asset.size,
            actual: actual_size,
        });
    }
    let actual = sha256_file(&part)?;
    if !asset.sha256.is_empty() && actual != asset.sha256 {
        let _ = fs::remove_file(&part);
        return Err(Error::HashMismatch {
            expected: asset.sha256.clone(),
            actual,
        });
    }

    let dir = version_dir(dirs, key, version);
    remove_tree(&dir)?;
    let tmp = dir.with_extension("extracting");
    remove_tree(&tmp)?;
    let entries = match archive::extract_any(&part, &tmp.join("files"), &asset.url) {
        Ok(e) => e,
        Err(e) => {
            let _ = remove_tree(&tmp);
            let _ = fs::remove_file(&part);
            return Err(e);
        }
    };
    let mut file_hashes = BTreeMap::new();
    for e in &entries {
        let mut p = tmp.join("files");
        for seg in e.path.split('/') {
            p.push(seg);
        }
        file_hashes.insert(e.path.clone(), sha256_file(&p)?);
    }
    let meta = Meta {
        key: key.into(),
        version: version.into(),
        asset_sha256: actual,
        entries,
        file_hashes,
        stored_at: chrono::Utc::now().to_rfc3339(),
    };
    fs::write(
        tmp.join("meta.json"),
        serde_json::to_vec_pretty(&meta).ctx(|| "meta".into())?,
    )
    .ctx(|| "writing meta".into())?;
    archive::make_read_only(&tmp.join("files"))?;
    fs::rename(&tmp, &dir).ctx(|| format!("storing {}", dir.display()))?;
    let _ = fs::remove_file(&part);
    Ok(Item { dir, meta })
}

/// Downloads a release asset; when the direct link fails (some networks block GitHub's download host), asks
/// the GitHub API for the same asset.
pub(crate) fn download_with_fallback(
    http: &dyn Http,
    url: &str,
    dest: &Path,
    max: u64,
    progress: Progress,
) -> Result<()> {
    match http.download(url, &[], dest, max, progress) {
        Ok(()) => Ok(()),
        Err(first) if matches!(first.kind(), "network" | "timeout" | "server") => {
            let Some(api) = github_api_asset_url(http, url)? else {
                return Err(first);
            };
            tracing::warn!("direct download failed ({first}); trying the GitHub API");
            http.download(
                &api,
                &[("Accept", "application/octet-stream")],
                dest,
                max,
                progress,
            )
        }
        Err(e) => Err(e),
    }
}

/// `https://github.com/o/r/releases/download/<tag>/<name>` → `https://api.github.com/repos/o/r/releases/assets/<id>`.
fn github_api_asset_url(http: &dyn Http, url: &str) -> Result<Option<String>> {
    let Some(rest) = url.strip_prefix("https://github.com/") else {
        return Ok(None);
    };
    let parts: Vec<&str> = rest.splitn(6, '/').collect();
    if parts.len() != 6 || parts[2] != "releases" || parts[3] != "download" {
        return Ok(None);
    }
    let (owner, repo, tag, name) = (parts[0], parts[1], parts[4], parts[5]);
    let api = format!("https://api.github.com/repos/{owner}/{repo}/releases/tags/{tag}");
    let crate::net::Fetched::Body { bytes, .. } =
        http.get(&api, &[("Accept", "application/vnd.github+json")], None)?
    else {
        return Err(Error::invalid_response(&api));
    };
    let rel: crate::catalog::GhRelease =
        serde_json::from_slice(&bytes).map_err(|_| Error::invalid_response(&api))?;
    Ok(rel.assets.iter().find(|a| a.name == name).map(|asset| {
        format!(
            "https://api.github.com/repos/{owner}/{repo}/releases/assets/{}",
            asset.id
        )
    }))
}

/// Keeps the newest `keep` versions of a mod (plus `in_use`) and removes the rest.
pub fn prune(dirs: &DataDirs, key: &str, in_use: &[&str], keep: usize) -> Result<()> {
    let base = dirs.library().join(safe(key));
    let Ok(rd) = fs::read_dir(&base) else {
        return Ok(());
    };
    let mut versions: Vec<(std::time::SystemTime, PathBuf, String)> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| {
            let t = e
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            (t, e.path(), e.file_name().to_string_lossy().to_string())
        })
        .collect();
    versions.sort_by_key(|v| std::cmp::Reverse(v.0));
    let in_use: Vec<String> = in_use.iter().map(|v| safe(v)).collect();
    for (i, (_, path, name)) in versions.iter().enumerate() {
        if i >= keep && !in_use.contains(name) {
            remove_tree(path)?;
        }
    }
    Ok(())
}

/// Removes a mod's library copies entirely, except versions still in use.
pub fn remove(dirs: &DataDirs, key: &str, in_use: &[&str]) -> Result<()> {
    prune(dirs, key, in_use, 0)?;
    let base = dirs.library().join(safe(key));
    let _ = fs::remove_dir(&base);
    Ok(())
}

/// Total size of the library in bytes.
pub fn size(dirs: &DataDirs) -> u64 {
    walkdir::WalkDir::new(dirs.library())
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}
