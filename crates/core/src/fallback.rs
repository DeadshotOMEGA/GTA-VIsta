//! A configured backup project can supply bytes, never the expected checksum.
//! The caller decides whether the original transfer failed for a network reason.

use std::fs;
use std::path::Path;

use crate::archive::package_format;
use crate::catalog::{GhAsset, GhRelease};
use crate::crypto::sha256_file;
use crate::error::{Error, IoContext, Result};
use crate::forge::Repo;
use crate::model::Asset;
use crate::net::{Fetched, Http, Progress};

const SUMS: &str = "SHA256SUMS.txt";
const SUMS_LIMIT: u64 = 256 * 1024;
const HOMESTEAD: &str = "https://git.gtahub.st/seven/homestead";
const MANIFEST_LIMIT: u64 = 4096;

pub(crate) struct Request<'a> {
    pub primary: &'a Repo,
    pub fallback: &'a Repo,
    pub version: &'a str,
    pub asset: &'a Asset,
    pub filename: &'a str,
}

fn refuse(reason: &str) -> Error {
    Error::Other(format!("Cannot use the backup project. {reason}"))
}

fn validate_repo(repo: &Repo) -> Result<()> {
    if !matches!(repo.host.as_str(), "github.com" | "git.gtahub.st")
        || Repo::source_page(&repo.web()).as_ref() != Some(repo)
    {
        return Err(refuse("Choose a GitHub or GTA Hub project."));
    }
    Ok(())
}

/// Compare the original URL text before a URL parser can normalize away
/// traversal, credentials, a port, query strings or other routing differences.
fn validate_url(repo: &Repo, version: &str, name: &str, url: &str) -> Result<()> {
    let expected = format!(
        "{}{version}/{}",
        repo.release_downloads(),
        name.replace(' ', "%20")
    );
    if url != expected {
        return Err(refuse(
            "The download link does not match the project, version and filename.",
        ));
    }
    Ok(())
}

fn release(http: &dyn Http, repo: &Repo, version: &str) -> Result<GhRelease> {
    let endpoint = repo.api(&format!("/releases/tags/{version}"));
    let Fetched::Body { bytes, .. } =
        http.get(&endpoint, &[("Accept", "application/json")], None)?
    else {
        return Err(refuse("The release could not be verified."));
    };
    let release: GhRelease = serde_json::from_slice(&bytes)
        .map_err(|_| refuse("The project returned invalid release metadata."))?;
    if release.draft || release.tag_name != version {
        return Err(refuse(
            "The project did not return the requested published version.",
        ));
    }
    Ok(release)
}

fn find<'a>(repo: &Repo, release: &'a GhRelease, name: &str) -> Result<Option<&'a GhAsset>> {
    let mut candidates = release
        .assets
        .iter()
        .filter(|a| a.name.eq_ignore_ascii_case(name));
    let Some(item) = candidates.next() else {
        return Ok(None);
    };
    if item.name != name || candidates.next().is_some() {
        return Err(refuse(
            "The release needs exactly one file with the original name and case.",
        ));
    }
    if repo.is_github() && release.assets.iter().filter(|a| a.id == item.id).count() != 1 {
        return Err(refuse("The release contains an ambiguous GitHub asset ID."));
    }
    validate_url(repo, &release.tag_name, name, &item.browser_download_url)?;
    Ok(Some(item))
}

fn digest(text: &str) -> Result<String> {
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(refuse("The published SHA-256 checksum is invalid."));
    }
    Ok(text.to_ascii_lowercase())
}

fn check_digest(item: &GhAsset, expected: &str) -> Result<()> {
    if let Some(value) = &item.digest {
        let hash = value
            .strip_prefix("sha256:")
            .ok_or_else(|| refuse("The release digest does not specify SHA-256."))?;
        let actual = digest(hash)?;
        if actual != expected {
            return Err(Error::HashMismatch {
                expected: expected.into(),
                actual,
            });
        }
    }
    Ok(())
}

fn check_size(expected: u64, actual: u64) -> Result<()> {
    if expected > 0 && expected != actual {
        return Err(Error::SizeMismatch { expected, actual });
    }
    Ok(())
}

/// Accept GNU checksum records for the exact file. A duplicate record is
/// ambiguous even if both hashes agree or the names differ only in case.
fn checksum(text: &str, filename: &str) -> Result<String> {
    let mut found = None;
    for line in text.trim_start_matches('\u{feff}').lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let (hash, name) = line
            .split_once([' ', '\t'])
            .ok_or_else(|| refuse("The original project's checksum list is malformed."))?;
        let name = name.trim_start_matches([' ', '\t']);
        let name = name.strip_prefix('*').unwrap_or(name);
        let name = name.strip_prefix("./").unwrap_or(name);
        if name.eq_ignore_ascii_case(filename) {
            if name != filename || found.is_some() {
                return Err(refuse(
                    "The original checksum list has ambiguous filenames.",
                ));
            }
            found = Some(digest(hash)?);
        }
    }
    found.ok_or_else(|| refuse("The original project did not publish a checksum for this file."))
}

fn temporary(dir: &Path) -> Result<tempfile::TempPath> {
    Ok(tempfile::NamedTempFile::new_in(dir)
        .ctx(|| "creating a temporary download".into())?
        .into_temp_path())
}

/// Homestead publishes a separate Windows update manifest on the original
/// project. It can only attest to the one version and platform it describes.
fn homestead_checksum(http: &dyn Http, req: &Request<'_>, dir: &Path) -> Result<Option<String>> {
    let Some(version) = req.version.strip_prefix('v') else {
        return Ok(None);
    };
    if req.primary.web() != HOMESTEAD
        || req.asset.size == 0
        || req.filename != format!("Homestead-{version}.zip")
    {
        return Ok(None);
    }
    let file = temporary(dir)?;
    let url = req.primary.raw("main", "update/mod.txt");
    match http.download(&url, &[], &file, MANIFEST_LIMIT, &|_, _| {}) {
        Err(e) if matches!(e.kind(), "network" | "not_found" | "timeout" | "server") => {
            return Ok(None);
        }
        other => other?,
    }
    if file
        .metadata()
        .ctx(|| "checking Homestead update information".into())?
        .len()
        > MANIFEST_LIMIT
    {
        return Err(refuse("Homestead's update file is too large."));
    }
    let text = fs::read_to_string(&file).ctx(|| "reading Homestead update information".into())?;
    let lines = text
        .trim_start_matches('\u{feff}')
        .lines()
        .collect::<Vec<_>>();
    let ["Homestead mod 1", tag, size, sha] = lines.as_slice() else {
        return Ok(None);
    };
    if tag.strip_prefix("version ") != Some(version) {
        return Ok(None);
    }
    if *size != format!("size {}", req.asset.size) {
        return Err(refuse(
            "Homestead's update file reports a different package size.",
        ));
    }
    digest(sha.strip_prefix("sha256 ").unwrap_or_default()).map(Some)
}

fn transfer(
    http: &dyn Http,
    repo: &Repo,
    item: &GhAsset,
    dir: &Path,
    limit: u64,
    progress: Progress<'_>,
) -> Result<tempfile::TempPath> {
    if item.size == 0 || item.size > limit {
        return Err(refuse(
            "The release file is empty or exceeds the size limit.",
        ));
    }
    let temp = temporary(dir)?;
    match http.download(&item.browser_download_url, &[], &temp, item.size, progress) {
        Err(e)
            if matches!(e.kind(), "network" | "not_found" | "timeout" | "server")
                && repo.is_github()
                && item.id != 0 =>
        {
            // Reuse the asset ID from the exact release we already checked.
            let api = repo.api(&format!("/releases/assets/{}", item.id));
            http.download(
                &api,
                &[("Accept", "application/octet-stream")],
                &temp,
                item.size,
                progress,
            )?;
        }
        result => result?,
    }
    check_size(
        item.size,
        fs::metadata(&temp)
            .ctx(|| "checking download size".into())?
            .len(),
    )?;
    Ok(temp)
}

fn primary_checksum(http: &dyn Http, req: &Request<'_>, dir: &Path) -> Result<(String, u64)> {
    if !req.asset.sha256.is_empty() {
        return Ok((digest(&req.asset.sha256)?, req.asset.size));
    }
    if let Some(hash) = homestead_checksum(http, req, dir)? {
        return Ok((hash, req.asset.size));
    }
    let release = release(http, req.primary, req.version)?;
    let sums = find(req.primary, &release, SUMS)?
        .ok_or_else(|| refuse("The original project has no SHA256SUMS.txt for this version."))?;
    let file = transfer(http, req.primary, sums, dir, SUMS_LIMIT, &|_, _| {})?;
    let text = fs::read_to_string(&file).ctx(|| "reading the original checksum list".into())?;
    if sums.digest.is_some() {
        check_digest(sums, &crate::crypto::sha256_bytes(text.as_bytes()))?;
    }
    let expected = checksum(&text, req.filename)?;
    // A removed asset may still have a published checksum. If the release
    // still lists the original file, its metadata must also agree.
    let mut size = req.asset.size;
    if let Some(original) = find(req.primary, &release, req.filename)? {
        check_size(size, original.size)?;
        check_digest(original, &expected)?;
        size = original.size;
    }
    Ok((expected, size))
}

/// Only verified bytes replace the caller's partial file, even if a server
/// disconnects mid-transfer. The UI has no control over the download URL.
pub(crate) fn download(
    http: &dyn Http,
    req: Request<'_>,
    dest: &Path,
    progress: Progress<'_>,
) -> Result<String> {
    validate_repo(req.primary)?;
    validate_repo(req.fallback)?;
    if req.primary.web().eq_ignore_ascii_case(&req.fallback.web()) {
        return Err(refuse("Choose a different backup project."));
    }
    let format = package_format(req.filename)
        .ok_or_else(|| refuse("This release cannot be matched safely."))?;
    if matches!(req.version, "" | "." | "..")
        || req.version.eq_ignore_ascii_case("latest")
        || !req
            .version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.+".contains(&b))
        || req.filename.contains(['%', '#'])
        || req.filename.starts_with(' ')
        || req.asset.size > format.download_limit()
    {
        return Err(refuse("This release cannot be matched safely."));
    }
    validate_url(req.primary, req.version, req.filename, &req.asset.url)?;
    let dir = dest
        .parent()
        .ok_or_else(|| refuse("Missing download folder."))?;
    let (expected, size) = primary_checksum(http, &req, dir)?;
    let release = release(http, req.fallback, req.version)?;
    let item = find(req.fallback, &release, req.filename)?
        .ok_or_else(|| refuse("This version does not contain the original filename."))?;
    check_size(size, item.size)?;
    check_digest(item, &expected)?;
    let file = transfer(
        http,
        req.fallback,
        item,
        dir,
        format.download_limit(),
        progress,
    )?;
    let actual = sha256_file(&file)?;
    if actual != expected {
        return Err(Error::HashMismatch { expected, actual });
    }
    file.persist(dest)
        .map_err(|e| e.error)
        .ctx(|| "saving the verified backup download".into())?;
    Ok(actual)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::sha256_bytes;
    use serde_json::{Value, json};
    use std::collections::BTreeMap;

    const TAG: &str = "v0.2.0-rc.23";
    const FILE: &str = "Homestead-0.2.0-rc.23.zip";
    const DATA: &[u8] = b"sample archive";

    #[derive(Default)]
    struct Fake {
        replies: BTreeMap<String, Value>,
        files: BTreeMap<String, Vec<u8>>,
        blocked: Option<String>,
    }

    impl Http for Fake {
        fn get(&self, url: &str, _: &[(&str, &str)], _: Option<&str>) -> Result<Fetched> {
            let reply = self
                .replies
                .get(url)
                .unwrap_or_else(|| panic!("unexpected GET {url}"));
            Ok(Fetched::Body {
                bytes: reply.to_string().into_bytes(),
                etag: None,
            })
        }
        fn download(
            &self,
            url: &str,
            headers: &[(&str, &str)],
            dest: &Path,
            limit: u64,
            progress: Progress<'_>,
        ) -> Result<()> {
            if self.blocked.as_deref() == Some(url) {
                fs::write(dest, b"partial").unwrap();
                return Err(Error::Network("disconnected".into()));
            }
            if url.contains("/releases/assets/") {
                assert_eq!(headers, &[("Accept", "application/octet-stream")]);
            }
            let file = self
                .files
                .get(url)
                .unwrap_or_else(|| panic!("unexpected download {url}"));
            if url.ends_with("mod.txt") {
                assert_eq!(limit, MANIFEST_LIMIT);
            } else if url.ends_with(SUMS) {
                assert!(limit <= SUMS_LIMIT);
            } else {
                assert_eq!(limit, DATA.len() as u64);
            }
            fs::write(dest, file).unwrap();
            progress(file.len() as u64, Some(limit));
            Ok(())
        }
    }

    fn tag(repo: &Repo) -> String {
        repo.api(&format!("/releases/tags/{TAG}"))
    }

    fn link(repo: &Repo, name: &str) -> String {
        format!("{}{TAG}/{name}", repo.release_downloads())
    }

    fn metadata(repo: &Repo, name: &str, size: usize) -> Value {
        json!({"id":42,"name":name,"size":size,"browser_download_url":link(repo,name)})
    }

    struct Case {
        primary: Repo,
        backup: Repo,
        asset: Asset,
        http: Fake,
    }

    impl Case {
        fn new() -> Self {
            let primary = Repo::source_page(HOMESTEAD).unwrap();
            let backup = Repo::source_page("https://github.com/example/copy").unwrap();
            let asset = Asset {
                url: link(&primary, FILE),
                sha256: sha256_bytes(DATA),
                size: DATA.len() as u64,
            };
            let mut http = Fake::default();
            http.replies.insert(
                tag(&backup),
                json!({"tag_name":TAG,"assets":[metadata(&backup,FILE,DATA.len())]}),
            );
            http.files.insert(link(&backup, FILE), DATA.to_vec());
            Self {
                primary,
                backup,
                asset,
                http,
            }
        }

        fn manifest(&mut self, version: &str, size: usize, hash: &str) {
            self.asset.sha256.clear();
            self.http.files.insert(
                self.primary.raw("main", "update/mod.txt"),
                format!("Homestead mod 1\r\nversion {version}\r\nsize {size}\r\nsha256 {hash}\r\n")
                    .into_bytes(),
            );
        }

        fn sums(&mut self, text: String) {
            self.asset.sha256.clear();
            self.http.replies.insert(
                tag(&self.primary),
                json!({"tag_name":TAG,"assets":[metadata(&self.primary,SUMS,text.len())]}),
            );
            self.http
                .files
                .insert(link(&self.primary, SUMS), text.into_bytes());
        }

        fn request(&self) -> Request<'_> {
            Request {
                primary: &self.primary,
                fallback: &self.backup,
                version: TAG,
                asset: &self.asset,
                filename: FILE,
            }
        }

        fn run(&self) -> Result<String> {
            let dir = tempfile::tempdir().unwrap();
            let dest = dir.path().join(".transfer.part");
            let partial = &b"primary partial"[..];
            fs::write(&dest, partial).unwrap();
            let result = download(&self.http, self.request(), &dest, &|_, _| {});
            assert_eq!(
                fs::read(&dest).unwrap(),
                if result.is_ok() { DATA } else { partial }
            );
            assert_eq!(dir.path().read_dir().unwrap().count(), 1);
            result
        }
    }

    #[test]
    fn catalog_hash_needs_no_primary_request_and_allows_exact_github_asset_retry() {
        let mut case = Case::new();
        case.asset.size = 0;
        case.asset.sha256.make_ascii_uppercase();
        case.http.replies.get_mut(&tag(&case.backup)).unwrap()["assets"][0]["digest"] =
            json!(format!("sha256:{}", sha256_bytes(DATA)));
        assert_eq!(case.run().unwrap(), sha256_bytes(DATA));
        case.http.blocked = Some(link(&case.backup, FILE));
        case.http
            .files
            .insert(case.backup.api("/releases/assets/42"), DATA.to_vec());
        assert_eq!(case.run().unwrap(), sha256_bytes(DATA));
    }

    #[test]
    fn github_primary_checksums_must_come_from_the_original_project() {
        let mut case = Case::new();
        std::mem::swap(&mut case.primary, &mut case.backup);
        case.asset.url = link(&case.primary, FILE);
        case.http = Fake::default();
        let hash = sha256_bytes(DATA);
        case.sums(format!("{hash}  {FILE}\n"));
        let backup = metadata(&case.backup, FILE, DATA.len());
        case.http
            .replies
            .insert(tag(&case.backup), json!({"tag_name":TAG,"assets":[backup]}));
        case.http
            .files
            .insert(link(&case.backup, FILE), DATA.to_vec());
        assert_eq!(case.run().unwrap(), hash);
        // A similarly named checksum file on the backup cannot authenticate itself.
        let primary_tag = tag(&case.primary);
        case.http.replies.get_mut(&primary_tag).unwrap()["assets"][0]["browser_download_url"] =
            json!(link(&case.backup, SUMS));
        case.http.files.clear();
        assert!(case.run().is_err());
    }

    #[test]
    fn homestead_windows_manifest_is_scoped_to_the_original_project_and_version() {
        let mut case = Case::new();
        case.manifest("0.2.0-rc.23", DATA.len(), &sha256_bytes(DATA));
        assert_eq!(case.run().unwrap(), sha256_bytes(DATA));
        let dir = tempfile::tempdir().unwrap();
        let other = Repo::source_page("https://git.gtahub.st/other/homestead").unwrap();
        for req in [
            Request {
                primary: &other,
                ..case.request()
            },
            Request {
                filename: "Homestead-0.2.0-rc.23-pengvin.zip",
                ..case.request()
            },
            Request {
                version: "v0.2.0-rc.22",
                ..case.request()
            },
        ] {
            assert!(
                homestead_checksum(&Fake::default(), &req, dir.path())
                    .unwrap()
                    .is_none()
            );
        }
        case.manifest("0.2.0-rc.23", DATA.len() + 1, &sha256_bytes(DATA));
        assert!(case.run().is_err());
        case.manifest("0.2.0-rc.23", DATA.len(), "garbage");
        assert!(case.run().is_err());
        case.manifest("0.2.0-rc.23", DATA.len(), &sha256_bytes(b"other"));
        assert!(matches!(case.run(), Err(Error::HashMismatch { .. })));
    }

    #[test]
    fn stale_manifest_uses_original_release_checksums_only_for_the_exact_file() {
        let mut case = Case::new();
        case.manifest("0.2.0-rc.24", DATA.len(), &sha256_bytes(b"newer"));
        let sha = sha256_bytes(DATA);
        case.sums(format!("\u{feff}{sha}  other.zip\r\n{sha} *{FILE}\r\n"));
        assert_eq!(case.run().unwrap(), sha);
        for text in [
            format!("{sha}  another.zip"),
            format!("{sha}  path/{FILE}"),
            format!("{sha}  {FILE}\n{sha}  ./{FILE}"),
            format!("not-a-checksum  {FILE}"),
        ] {
            case.sums(text);
            assert!(case.run().is_err());
        }
        case.sums(format!("{sha}  {FILE}"));
        let key = tag(&case.primary);
        case.http.replies.get_mut(&key).unwrap()["assets"][0]["size"] = json!(SUMS_LIMIT + 1);
        assert!(case.run().is_err());
        case.http.replies.get_mut(&key).unwrap()["assets"] = json!([]);
        assert!(case.run().is_err());
    }

    #[test]
    fn refuses_wrong_tag_draft_ambiguous_name_and_inconsistent_backup_metadata_before_transfer() {
        let mut case = Case::new();
        case.http.files.clear();
        let key = tag(&case.backup);
        let reply = case.http.replies[&key].clone();
        let asset = reply["assets"][0].clone();
        for mut bad in [
            json!({"tag_name":"v1"}),
            json!({"draft":true}),
            json!({"assets":[asset,asset]}),
            json!({"assets":[metadata(&case.backup,"setup.exe",DATA.len())]}),
        ] {
            let mut changed = reply.clone();
            changed
                .as_object_mut()
                .unwrap()
                .append(bad.as_object_mut().unwrap());
            case.http.replies.insert(key.clone(), changed);
            assert!(case.run().is_err());
        }
        for (key_name, value) in [
            ("size", json!(DATA.len() + 1)),
            ("name", json!(FILE.to_lowercase())),
            (
                "digest",
                json!(format!("sha256:{}", sha256_bytes(b"different"))),
            ),
            ("digest", json!("md5:untrusted")),
            ("browser_download_url", json!(link(&case.primary, FILE))),
            (
                "browser_download_url",
                json!(link(&case.backup, "setup.exe")),
            ),
            (
                "browser_download_url",
                json!(format!("{}?other", link(&case.backup, FILE))),
            ),
            (
                "browser_download_url",
                json!(link(&case.backup, FILE).replace(TAG, "latest")),
            ),
            (
                "browser_download_url",
                json!(link(&case.backup, FILE).replace("https://", "http://")),
            ),
            (
                "browser_download_url",
                json!(link(&case.backup, FILE).replace("github.com", "github.com@evil.example")),
            ),
        ] {
            let mut changed = reply.clone();
            changed["assets"][0][key_name] = value;
            case.http.replies.insert(key.clone(), changed);
            assert!(case.run().is_err());
        }
    }

    #[test]
    fn different_bytes_and_truncated_content_are_never_promoted() {
        let mut case = Case::new();
        let url = link(&case.backup, FILE);
        case.http.files.insert(url.clone(), vec![0; DATA.len()]);
        assert!(matches!(case.run(), Err(Error::HashMismatch { .. })));
        case.http.files.insert(url, b"short".to_vec());
        assert!(matches!(case.run(), Err(Error::SizeMismatch { .. })));
    }

    #[test]
    fn invalid_configuration_and_unsafe_url_variants_never_send_a_request() {
        let mut case = Case::new();
        case.http = Fake::default();
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("part");
        let foreign = Repo {
            host: "example.org".into(),
            ..case.backup.clone()
        };
        let traversal = Repo {
            owner: "..".into(),
            ..case.backup.clone()
        };
        for req in [
            Request {
                primary: &foreign,
                ..case.request()
            },
            Request {
                fallback: &traversal,
                ..case.request()
            },
            Request {
                fallback: &case.primary,
                ..case.request()
            },
            Request {
                version: "latest",
                ..case.request()
            },
            Request {
                version: "../v1",
                ..case.request()
            },
            Request {
                filename: "../payload.zip",
                ..case.request()
            },
        ] {
            assert!(download(&case.http, req, &dest, &|_, _| {}).is_err());
            assert!(!dest.exists());
        }
        case.asset.url.push_str("#alternate");
        assert!(case.run().is_err());
    }
}
