//! User-initiated metadata lookups. Cached recommendations are advisory; transfers
//! always select an asset from the reviewed project using the normal package path.
pub mod guidance;
mod install_notes;

use crate::{
    Error, Result,
    archive::MAX_ARCHIVE_BYTES,
    catalog::{self, Catalog, GhAsset, GhRelease},
    config::write_json_atomic,
    crypto::sha256_bytes,
    forge::Repo,
    framework_rules,
    net::{Http, NetworkError, Progress},
    packages::PackageInfo,
    paths::DataDirs,
    session::Session,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct FrameworkRelease {
    #[serde(default)]
    pub digest: Option<String>,
    #[serde(default)]
    pub released: Option<String>,
    pub id: String,
    pub version: Option<String>,
    pub downloadable: bool,
    #[serde(default)]
    pub import_zip: Option<String>,
    pub project: String,
    pub error: Option<String>,
    #[serde(default)]
    pub network: Option<NetworkError>,
    pub checked_at: String,
}

#[derive(Deserialize, Serialize)]
pub struct AuthorRequirements {
    project: String,
    checked_at: String,
    hints: Vec<String>,
    // Earlier cache entries contain dependency hints only. Keep those available
    // offline and refresh them once on an explicit README lookup.
    #[serde(default)]
    install_checked: bool,
    #[serde(default)]
    install: Option<String>,
    #[serde(default)]
    guide: Option<guidance::Guide>,
}

pub(crate) fn runner_name(project: &Repo, version: &str, build: Option<&str>) -> Option<String> {
    let v = version.trim_start_matches('v');
    match project.web().to_ascii_lowercase().as_str() {
        "https://github.com/letilav0/vise" => {
            Some(format!("VISE-Runner-Bundle-{v}-windows-x64.zip"))
        }
        "https://github.com/0x000null/vicehook" => Some(format!("ViceHook-{v}-windows-x64.zip")),
        "https://github.com/acdevkit/kerosene" => {
            let kind = match build? {
                "vodka" | "larpcity" | "larp-more-better" => "larp",
                "victory" | "victory-bogdy" | "darner" => "victory-darner",
                _ => return None,
            };
            Some(format!("Kerosene-{v}-{kind}.zip"))
        }
        _ => None,
    }
}

pub(crate) fn select_release<'a>(
    project: &Repo,
    release: &'a GhRelease,
    build: Option<&str>,
) -> Option<&'a GhAsset> {
    let Some(name) = runner_name(project, &release.tag_name, build) else {
        if project
            .web()
            .eq_ignore_ascii_case("https://github.com/ACDevkit/Kerosene")
        {
            return None;
        }
        return catalog::pick_package(&release.assets, build);
    };
    let mut files = release
        .assets
        .iter()
        .filter(|a| a.name.eq_ignore_ascii_case(&name));
    let asset = files.next()?;
    (files.next().is_none()
        && asset.size > 0
        && asset.size <= MAX_ARCHIVE_BYTES
        && asset.browser_download_url.eq_ignore_ascii_case(&format!(
            "{}{}/{}",
            project.release_downloads(),
            release.tag_name,
            name
        )))
    .then_some(asset)
}

fn cached<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    if std::fs::metadata(path).ok()?.len() > 256 * 1024 {
        return None;
    }
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn valid_digest(sha: &str) -> bool {
    sha.len() == 64 && sha.bytes().all(|c| c.is_ascii_hexdigit())
}

fn fresh(iso: &str, seconds: i64) -> bool {
    chrono::DateTime::parse_from_rfc3339(iso)
        .is_ok_and(|at| (0..seconds).contains(&(chrono::Utc::now().timestamp() - at.timestamp())))
}

fn release_info(
    http: &dyn Http,
    dirs: &DataDirs,
    repo: &Repo,
    build: &str,
    id: &str,
) -> Result<FrameworkRelease> {
    let (rows, warning) = catalog::cached_releases(http, dirs, repo, catalog::RefreshMode::Due)?;
    let rel = rows
        .iter()
        .find(|r| !r.draft && !r.tag_name.trim().is_empty() && !r.tag_name.starts_with("app-v"))
        .ok_or_else(|| Error::NotFound("No published release.".into()))?;
    let downloadable = runner_name(repo, &rel.tag_name, Some(build)).is_some()
        && select_release(repo, rel, Some(build))
            .and_then(|asset| asset.digest.as_deref())
            .and_then(|digest| digest.strip_prefix("sha256:"))
            .is_some_and(valid_digest);
    Ok(FrameworkRelease {
        released: rel.published_at.clone(),
        digest: select_release(repo, rel, Some(build))
            .and_then(|a| a.digest.as_deref()?.strip_prefix("sha256:"))
            .filter(|h| valid_digest(h))
            .map(str::to_ascii_lowercase),
        id: id.to_owned(),
        project: repo.web(),
        version: Some(rel.tag_name.clone()),
        downloadable: downloadable && warning.is_none(),
        import_zip: runner_name(repo, &rel.tag_name, Some(build)).filter(|_| downloadable),
        network: warning.as_ref().and_then(Error::network_info),
        error: warning.map(|e| crate::paths::redact(&e.to_string())),
        checked_at: catalog::releases_checked_at(dirs, repo)
            .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
            .map(|d| d.to_rfc3339())
            .unwrap_or_default(),
    })
}

/// Cached reads make no HTTP requests, including when the cache is empty.
pub fn releases(
    http: &dyn Http,
    dirs: &DataDirs,
    build: &str,
    online: bool,
    only: Option<&str>,
) -> Result<Vec<FrameworkRelease>> {
    let rules = framework_rules::load(dirs)?.0;
    let file = dirs.cache().join(format!(
        "framework-updates-{}.json",
        sha256_bytes(build.as_bytes())
    ));
    let prior: Vec<FrameworkRelease> = cached(&file).unwrap_or_default();
    let mut results = Vec::new();
    for rule in rules.frameworks {
        let Some(repo) = rule.project.as_deref().and_then(Repo::source_page) else {
            continue;
        };
        if rule.parent.is_some() {
            continue;
        }
        let saved = prior
            .iter()
            .find(|row| row.id == rule.id && row.project == repo.web());
        // A pre-upgrade summary is usable for its remaining hour, even if
        // there is no shared raw response for that repository yet.
        let fresh_summary = saved.is_some_and(|s| s.error.is_none() && fresh(&s.checked_at, 3600))
            && catalog::releases_checked_at(dirs, &repo).is_none();
        if online && only.is_none_or(|target| target == rule.id) && !fresh_summary {
            let row = match release_info(http, dirs, &repo, build, &rule.id) {
                Ok(row) => row,
                Err(err) => FrameworkRelease {
                    digest: saved.and_then(|r| r.digest.clone()),
                    released: saved.and_then(|r| r.released.clone()),
                    id: rule.id,
                    project: repo.web(),
                    version: saved.and_then(|r| r.version.clone()),
                    downloadable: false,
                    import_zip: saved.and_then(|r| r.import_zip.clone()),
                    network: err.network_info(),
                    error: Some(crate::paths::redact(&err.to_string())),
                    checked_at: saved.map(|r| r.checked_at.clone()).unwrap_or_default(),
                },
            };
            results.push(row);
        } else if let Some(row) = saved {
            results.push(row.clone());
        }
    }
    if online {
        write_json_atomic(&file, &results)?;
    }
    Ok(results)
}

/// IDs are resolved through the signed rules, never through an address provided by the webview.
pub fn download(
    session: &Session,
    id: &str,
    version: &str,
    progress: Progress<'_>,
) -> Result<PackageInfo> {
    let (catalog, key) = runner_package(session, id, version, false)?;
    session.download_mod(&catalog, &key, version, progress)
}

pub fn local_package(session: &Session, id: &str, version: &str) -> Result<(Catalog, String)> {
    runner_package(session, id, version, true)
}

fn runner_package(
    session: &Session,
    id: &str,
    version: &str,
    offline: bool,
) -> Result<(Catalog, String)> {
    let install = session.install(None)?;
    let build = &install.build_id;
    let selected = releases(
        session.engine.http.as_ref(),
        &session.dirs,
        build,
        false,
        None,
    )?
    .into_iter()
    .find(|row| {
        row.id == id && (row.downloadable || offline) && row.version.as_deref() == Some(version)
    })
    .ok_or_else(|| Error::Invalid("Check framework updates before downloading.".into()))?;
    let project = Repo::source_page(&selected.project)
        .ok_or_else(|| Error::Invalid("Invalid framework project.".into()))?;
    let expected = runner_name(&project, version, Some(build))
        .ok_or_else(|| Error::Invalid("No verified runner variant for this game.".into()))?;
    let mods = if offline {
        vec![catalog::cached_runner(
            session.engine.http.as_ref(),
            &session.dirs,
            &project,
            build,
            version,
        )?]
    } else {
        let source = catalog::source_from_url(&project.web(), None)?;
        catalog::load_source(
            session.engine.http.as_ref(),
            &session.dirs,
            &source,
            Some(build),
        )?
    };
    let item = mods
        .first()
        .ok_or_else(|| Error::NotFound(project.label()))?;
    let release = item
        .entry
        .version(version)
        .ok_or_else(|| Error::NotFound(version.into()))?;
    let target = format!("{}{version}/{expected}", project.release_downloads());
    if !release.asset.url.eq_ignore_ascii_case(&target) || !valid_digest(&release.asset.sha256) {
        return Err(Error::Invalid(
            "Missing runner package or publisher SHA-256.".into(),
        ));
    }
    let key = item.key.clone();
    let catalog = Catalog {
        builds: vec![],
        mods,
        problems: vec![],
        offline,
        generated: None,
    };
    Ok((catalog, key))
}

// Keep framework hints separate from the display-only installation excerpt.
fn hints(text: &str) -> Vec<String> {
    let mut hints = std::collections::BTreeSet::new();
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        let tokens: Vec<_> = lower
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|v| !v.is_empty())
            .collect();
        if !tokens.iter().any(|t| {
            matches!(
                *t,
                "requires"
                    | "needs"
                    | "requirement"
                    | "requirements"
                    | "required"
                    | "loader"
                    | "install"
                    | "installation"
                    | "using"
                    | "via"
                    | "depends"
            )
        }) {
            continue;
        }
        for (token, name) in [
            ("vise", "VISE"),
            ("vicehook", "ViceHook"),
            ("kerosene", "Kerosene"),
            ("uikit", "UiKit"),
            ("scripthookvi", "ScriptHook-VI"),
            ("luau", "Luau"),
        ] {
            if tokens.contains(&token)
                || (token == "scripthookvi" && lower.contains("scripthook-vi"))
            {
                hints.insert(name.to_owned());
            }
        }
    }
    hints.into_iter().collect()
}

/// Keep withdrawal warnings separate from version-specific dependency advice.
#[derive(Default, Serialize)]
pub struct CatalogWarnings {
    pub safety_warnings: BTreeMap<String, String>,
    pub dependency_warnings: BTreeMap<String, Vec<guidance::DependencyWarning>>,
}

pub fn catalog_warnings(
    http: &dyn Http,
    dirs: &DataDirs,
    cat: &catalog::Catalog,
) -> CatalogWarnings {
    let mut warnings = CatalogWarnings::default();
    for m in &cat.mods {
        let release = m.entry.latest().and_then(|v| v.changelog.as_ref());
        let readme = requirements(http, dirs, &m.entry.homepage, false)
            .ok()
            .flatten()
            .and_then(|r| r.guide);
        let guides = release
            .into_iter()
            .flat_map(|text| text.values())
            .map(|text| guidance::parse(text))
            .chain(readme);
        for guide in guides {
            if let Some(warning) = guide.warning {
                warnings
                    .safety_warnings
                    .entry(m.key.clone())
                    .or_insert(warning);
            }
            if !guide.dependency_warnings.is_empty() {
                warnings
                    .dependency_warnings
                    .entry(m.key.clone())
                    .or_default()
                    .extend(guide.dependency_warnings);
            }
        }
    }
    warnings
}

pub fn requirements(
    http: &dyn Http,
    dirs: &DataDirs,
    url: &str,
    online: bool,
) -> Result<Option<AuthorRequirements>> {
    let repo = Repo::source_page(url)
        .filter(|r| r.web() == url)
        .ok_or_else(|| Error::Invalid("Choose a project page.".into()))?;
    let file = dirs.cache().join(format!(
        "requirements-{}.json",
        sha256_bytes(url.as_bytes())
    ));
    let mut prior = cached::<AuthorRequirements>(&file).filter(|r| r.project == url);
    if let Some(guide) = prior.as_mut().and_then(|r| r.guide.as_mut()) {
        guide.scope_legacy_warning();
    }
    if !online
        || prior
            .as_ref()
            .is_some_and(|r| r.guide.is_some() && r.install_checked && fresh(&r.checked_at, 86400))
    {
        return Ok(prior);
    }
    let (endpoint, accept) = repo.readme_api();
    let bytes = http.document(&endpoint, accept, 512 * 1024)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| Error::invalid_response(&endpoint))?;
    let start = text
        .trim_start_matches(['\u{feff}', ' ', '\n', '\r', '\t'])
        .to_ascii_lowercase();
    if start.is_empty()
        || start.starts_with("<!doctype html")
        || start.starts_with("<html")
        || text.contains('\0')
    {
        return Err(Error::invalid_response(&endpoint));
    }
    let result = AuthorRequirements {
        project: repo.web(),
        checked_at: chrono::Utc::now().to_rfc3339(),
        hints: hints(text),
        install_checked: true,
        install: install_notes::extract(text),
        guide: Some(guidance::parse(text)),
    };
    write_json_atomic(&file, &result)?;
    Ok(Some(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Explicit public release and author README smoke test, isolated cache"]
    fn public_metadata() {
        let temp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(temp.path());
        let http = crate::net::Net::new().unwrap();
        assert!(
            releases(&http, &dirs, "vodka", false, None)
                .unwrap()
                .is_empty()
        );
        let rows = releases(&http, &dirs, "vodka", true, None).unwrap();
        for row in &rows {
            println!("{row:?}");
        }
        assert!(rows.iter().any(|row| row.id == "vise" && row.downloadable));
        assert_eq!(
            releases(&http, &dirs, "vodka", false, None).unwrap().len(),
            rows.len()
        );
        let project = "https://github.com/iMex6K/ExtendedShops";
        let hints = requirements(&http, &dirs, project, true)
            .unwrap()
            .unwrap()
            .hints;
        println!("ExtendedShops README hints: {hints:?}");
        assert_eq!(
            requirements(&http, &dirs, project, false)
                .unwrap()
                .unwrap()
                .hints,
            hints
        );
    }

    fn fixture(project: &str, files: &[&str], build: &str) -> Option<String> {
        let repo = Repo::source_page(project).unwrap();
        let assets: Vec<_> = files
            .iter()
            .map(|f| {
                serde_json::json!({
                    "name": f, "id": 1, "size": 233,
                    "browser_download_url": format!("{}v1.2.0/{f}", repo.release_downloads())
                })
            })
            .collect();
        let r = serde_json::from_value(serde_json::json!({"assets":assets,"tag_name":"v1.2.0"}))
            .unwrap();
        select_release(&repo, &r, Some(build)).map(|a| a.name.clone())
    }
    #[test]
    fn rejects_sdk_and_wrong_runner_even_when_first() {
        let windows = "VISE-Runner-Bundle-1.2.0-windows-x64.zip";
        let sdk = "VISE-Developer-SDK-1.2.0-windows-x64.zip";
        let repo = "https://github.com/letilav0/VISE";
        assert_eq!(
            fixture(repo, &[sdk, windows], "vodka").as_deref(),
            Some(windows)
        );
        assert_eq!(fixture(repo, &[sdk], "vodka"), None);
        assert_eq!(fixture(repo, &[windows, windows], "vodka"), None);
        let k = "https://github.com/ACDevkit/Kerosene";
        let larp = "Kerosene-1.2.0-larp.zip";
        let victory = "Kerosene-1.2.0-victory-darner.zip";
        assert_eq!(fixture(k, &[victory, larp], "vodka").as_deref(), Some(larp));
        assert_eq!(fixture(k, &[victory, larp], "clancy"), None);
        assert_eq!(
            fixture(k, &[larp, victory], "darner").as_deref(),
            Some(victory)
        );
        let vice = "ViceHook-1.2.0-windows-x64.zip";
        assert_eq!(
            fixture(
                "https://github.com/0x000NULL/vicehook",
                &["garage.zip", "ViceHook-1.2.0.vsix", vice],
                "vodka"
            )
            .as_deref(),
            Some(vice)
        );
    }
    #[derive(Default)]
    struct MetadataFixture(std::sync::Mutex<Vec<String>>);
    impl Http for MetadataFixture {
        fn get(
            &self,
            url: &str,
            headers: &[(&str, &str)],
            _: Option<&str>,
        ) -> Result<crate::net::Fetched> {
            self.0.lock().unwrap().push(url.to_owned());
            let bytes = if url.ends_with("/raw/README.md") {
                assert_eq!(headers, &[("Accept", "text/plain")]);
                b"## Setup\nRun setup.cmd.\n## Credits\nUnrelated text.".to_vec()
            } else if url.ends_with("/readme") {
                assert_eq!(headers, &[("Accept", "application/vnd.github.raw")]);
                if url.contains("invalid") {
                    b"<!doctype html><html>Blocked</html>".to_vec()
                } else if url.contains("/sample/") {
                    b"Requires VISE\n## Install\nCopy main.asi into plugins.\n## Credits\nUnrelated text.".to_vec()
                } else {
                    b"Requires VISE\nDo not persist this private note.".to_vec()
                }
            } else if url.ends_with("/releases?per_page=15&page=2")
                || url.ends_with("/releases?limit=15&page=2")
            {
                br#"[{"tag_name":"v1.3","body":"Keep settings.","assets":[]},{"tag_name":"app-v1.2","assets":[]},{"tag_name":"draft","draft":true,"assets":[]}]"#.to_vec()
            } else if url.ends_with("/releases?per_page=15") {
                assert!(url.ends_with("/letilav0/VISE/releases?per_page=15"));
                br#"[{"tag_name":"v0.9.1","assets":[]}]"#.to_vec()
            } else {
                panic!("unexpected lookup {url}")
            };
            Ok(crate::net::Fetched::Body { bytes, etag: None })
        }
        fn download(
            &self,
            _: &str,
            _: &[(&str, &str)],
            _: &Path,
            _: u64,
            _: Progress,
        ) -> Result<()> {
            panic!("metadata must never initiate a download")
        }
    }

    #[test]
    fn release_notes_read_the_snapshot_and_only_fetch_the_requested_page() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path());
        let http = MetadataFixture::default();
        for (i, project) in [
            "https://github.com/example/repo",
            "https://git.gtahub.st/example/repo",
        ]
        .iter()
        .enumerate()
        {
            let load = |page| catalog::release_notes_page(&http, &dirs, project, page, false);
            let _ = load(1);
            assert!(load(0).is_err() && load(1001).is_err());
            assert_eq!(http.0.lock().unwrap().len(), i);
            let notes = load(2).unwrap();
            assert_eq!(notes.entries.len(), 1);
            assert_eq!(notes.entries[0].body, "Keep settings.");
            assert!(!notes.more);
            assert_eq!(load(2).unwrap().entries.len(), 1);
            assert_eq!(http.0.lock().unwrap().len(), i + 1);
        }
    }

    #[test]
    fn legacy_hints_upgrade_on_explicit_request_and_keep_github_and_gta_hub_separate() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path());
        let fixture = MetadataFixture::default();
        let github = "https://github.com/sample/project";
        let hub = "https://git.gtahub.st/sample/project";
        let cache = dirs.cache().join(format!(
            "requirements-{}.json",
            sha256_bytes(github.as_bytes())
        ));
        write_json_atomic(
            &cache,
            &serde_json::json!({
                "project": github, "checked_at": chrono::Utc::now().to_rfc3339(), "hints": ["VISE"]
            }),
        )
        .unwrap();
        let old = requirements(&fixture, &dirs, github, false)
            .unwrap()
            .unwrap();
        assert_eq!(old.hints, ["VISE"]);
        assert!(!old.install_checked);
        assert!(requirements(&fixture, &dirs, hub, false).unwrap().is_none());
        assert!(fixture.0.lock().unwrap().is_empty());
        for online in [true, false, true] {
            let gh = requirements(&fixture, &dirs, github, online)
                .unwrap()
                .unwrap();
            assert!(gh.install_checked);
            assert_eq!(gh.install.as_deref(), Some("Copy main.asi into plugins."));
            assert_eq!(gh.hints, ["VISE"]);
            let gta = requirements(&fixture, &dirs, hub, online).unwrap().unwrap();
            assert_eq!(gta.install.as_deref(), Some("Run setup.cmd."));
            assert_eq!(gta.project, hub);
        }
        assert_eq!(
            *fixture.0.lock().unwrap(),
            [
                "https://api.github.com/repos/sample/project/readme",
                "https://git.gtahub.st/api/v1/repos/sample/project/raw/README.md"
            ]
        );
        assert!(
            !std::fs::read_to_string(cache)
                .unwrap()
                .contains("Unrelated text")
        );
    }

    #[test]
    fn framework_and_manage_share_a_single_release_feed_across_sessions() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path());
        let fixture = MetadataFixture::default();
        let url = "https://github.com/letilav0/VISE";
        assert!(
            releases(&fixture, &dirs, "vodka", false, None)
                .unwrap()
                .is_empty()
        );
        let info = crate::project::cached_info(&fixture, &dirs, url).unwrap();
        assert_eq!(info.version.as_deref(), Some("v0.9.1"));
        assert_eq!(fixture.0.lock().unwrap().len(), 1);
        let other = MetadataFixture::default();
        for build in ["vodka", "victory"] {
            let rows = releases(&other, &dirs, build, true, Some("vise")).unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].version.as_deref(), Some("v0.9.1"));
            assert!(fresh(&rows[0].checked_at, 3600));
            assert!(!rows[0].downloadable);
            assert!(rows[0].network.is_none());
        }
        assert!(other.0.lock().unwrap().is_empty());
    }

    #[test]
    fn requirements_cache_is_scoped_sanitized_and_expires() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path());
        let fixture = MetadataFixture::default();
        let url = "https://github.com/iMex6K/ExtendedShops";
        for online in [true, false, true] {
            assert_eq!(
                requirements(&fixture, &dirs, url, online)
                    .unwrap()
                    .unwrap()
                    .hints,
                ["VISE"]
            );
        }
        assert_eq!(fixture.0.lock().unwrap().len(), 1);
        let file = dirs.cache().join(format!(
            "requirements-{}.json",
            sha256_bytes(url.as_bytes())
        ));
        assert!(
            !std::fs::read_to_string(&file)
                .unwrap()
                .contains("private note")
        );
        let mut row = cached::<AuthorRequirements>(&file).unwrap();
        row.checked_at = "2000-01-01T00:00:00Z".into();
        write_json_atomic(&file, &row).unwrap();
        requirements(&fixture, &dirs, url, true).unwrap();
        assert_eq!(fixture.0.lock().unwrap().len(), 2);
        let invalid = "https://github.com/invalid/project";
        let bad = requirements(&fixture, &dirs, invalid, true);
        assert!(matches!(bad,Err(e) if e.kind()=="invalid_response"));
        assert!(
            requirements(&fixture, &dirs, invalid, false)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn readme_hints_are_advisory_and_scoped() {
        assert_eq!(
            hints(
                "VISE is a topic\nRequires ViceHook and UiKit\nhttps://malicious.invalid/download"
            ),
            ["UiKit", "ViceHook"]
        );
        let temp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(temp.path());
        let http = crate::net::Net::new().unwrap();
        assert!(
            requirements(&http, &d, "https://github.com/test/mod", false)
                .unwrap()
                .is_none()
        );
        assert!(requirements(&http, &d, "https://example.net/owner/project", true).is_err());
        assert!(requirements(&http, &d, "https://github.com/test/mod/issues", true).is_err());
    }
}
