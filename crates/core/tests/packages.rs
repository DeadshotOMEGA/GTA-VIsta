//! Offline package lifecycle. The downloader writes only known fixture bytes.
use aviary_core::{
    Error, Result,
    catalog::{Catalog, CatalogMod, Trust, default_builds},
    config::{Install, Origin},
    crypto::sha256_bytes,
    engine::ProcessProbe,
    framework_online,
    net::{Fetched, Http, Progress},
    packages::{Folder, Method, Status},
    repositories::RepositoryLinks,
    session::Session,
};
use serde_json::json;
use std::{
    fs,
    io::{Cursor, Write},
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};
use tempfile::TempDir;

struct Fixture {
    data: Vec<u8>,
    requests: AtomicUsize,
}
impl Http for Fixture {
    fn get(&self, _: &str, _: &[(&str, &str)], _: Option<&str>) -> Result<Fetched> {
        panic!("unexpected network request")
    }
    fn download(
        &self,
        url: &str,
        _: &[(&str, &str)],
        out: &Path,
        max: u64,
        progress: Progress,
    ) -> Result<()> {
        assert!(url.starts_with("https://git.gtahub.st/seven/test/releases/download/"));
        self.requests.fetch_add(1, Ordering::Relaxed);
        assert!(max >= self.data.len() as u64);
        fs::write(out, &self.data).unwrap();
        progress(self.data.len() as u64, Some(self.data.len() as u64));
        Ok(())
    }
}
impl ProcessProbe for Fixture {
    fn running(&self, _: &[String]) -> Vec<String> {
        vec![]
    }
}

fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for &(file, body) in files {
        w.start_file(file, zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(body).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn setup(file: &str, data: Vec<u8>) -> (TempDir, Session, Catalog, Arc<Fixture>) {
    let root = tempfile::tempdir().unwrap();
    let fixture = Arc::new(Fixture {
        data,
        requests: AtomicUsize::new(0),
    });
    let s = Session::open_at(root.path().join("home"), fixture.clone(), fixture.clone()).unwrap();
    let entry=serde_json::from_value(json!({
      "schema":1,"id":"test","name":"Test","author":"Example","homepage":"https://git.gtahub.st/seven/test","summary":{"en":"Fixture"},
      "versions":[{"version":"v2.0","install":[],"asset":{"url":format!("https://git.gtahub.st/seven/test/releases/download/v2.0/{file}"),
        "sha256":sha256_bytes(&fixture.data),"size":fixture.data.len()},
        "changelog":{"en":"[Windows installer](https://git.gtahub.st/seven/test-installer/releases/latest)"}}]
    })).unwrap();
    let cat = Catalog {
        builds: default_builds(),
        mods: vec![CatalogMod {
            key: "source:test".into(),
            source_id: "source".into(),
            source_name: "Test".into(),
            trust: Trust::Unverified,
            entry,
            fit: Default::default(),
        }],
        offline: false,
        problems: vec![],
        generated: None,
    };
    (root, s, cat, fixture)
}

#[test]
fn unreleased_project_import_keeps_the_zip_and_stages_offline() {
    let (root, mut s, mut cat, fixture) =
        setup("publisher.zip", zip(&[("mods/Test.asi", b"fixture")]));
    let source =
        aviary_core::catalog::source_from_url("https://git.gtahub.st/seven/test", None).unwrap();
    cat.mods[0].source_id = source.id.clone();
    s.config.add_source(source);
    s.config.auto_stage_downloads = false;
    let file = root.path().join("Author preview.zip");
    fs::write(&file, &fixture.data).unwrap();
    let key = "source:test";
    assert!(s.import_project_zip(&cat, key, &file).is_err());
    cat.mods[0].entry.versions.clear();
    let saved = s.import_project_zip(&cat, key, &file).unwrap();
    assert_eq!(saved.status, Status::Downloaded);
    assert_eq!(saved.version, "Local ZIP");
    assert_eq!(saved.filename, "Author preview.zip");
    assert_eq!(saved.url, saved.project.as_deref().unwrap());
    assert!(saved.identity.is_none());
    let duplicate = s.import_project_zip(&cat, key, &file).unwrap();
    assert_eq!(duplicate.id, saved.id);
    assert_eq!(fs::read(&file).unwrap(), fixture.data);
    assert_eq!(s.stage_download(&saved.id).unwrap().status, Status::Staged);
    assert_eq!(fixture.requests.load(Ordering::Relaxed), 0);
}

#[test]
fn project_method_is_opt_in_and_keeps_existing_packages_and_profile_intact() {
    let (root, mut s, mut cat, _) = setup("Test.asi", b"fixture".to_vec());
    let runner = root.path().join("runner");
    game(&mut s, &runner);
    let sentinel = runner.join("mods/Existing.dll");
    fs::write(&sentinel, b"unchanged").unwrap();
    fs::create_dir_all(&s.dirs.home).unwrap();
    let profile = s.dirs.home.join("preview-28-example.json");
    fs::write(&profile, b"prior-profile").unwrap();
    let load = |ver: &str, cat: &mut Catalog| {
        let target = &mut cat.mods[0].entry.versions[0];
        target.version = ver.to_owned();
        target.asset.url =
            format!("https://git.gtahub.st/seven/test/releases/download/{ver}/Test.asi");
        s.download_mod(cat, "source:test", ver, &|_, _| {}).unwrap()
    };
    let first = load("v1.0", &mut cat);
    let second = load("v2.0", &mut cat);
    let method = |id: &str| {
        s.packages()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap()
            .inspection
            .unwrap()
            .override_method
    };
    s.set_package_method(&second.id, &second.digest, "manual", true)
        .unwrap();
    let third = load("v3.0", &mut cat);
    assert_eq!(method(&first.id).as_deref(), Some("auto"));
    assert_eq!(method(&second.id).as_deref(), Some("manual"));
    assert_eq!(method(&third.id).as_deref(), Some("manual"));
    s.set_package_method(&third.id, &third.digest, "exe", false)
        .unwrap();
    assert_eq!(method(&second.id).as_deref(), Some("manual"));
    assert_eq!(method(&third.id).as_deref(), Some("exe"));
    let prefs = s.dirs.home.join("installation-methods.json");
    fs::write(&prefs, b"unknown schema").unwrap();
    assert!(
        s.set_package_method(&first.id, &first.digest, "manual", false)
            .is_err()
    );
    assert_eq!(fs::read(prefs).unwrap(), b"unknown schema");
    assert_eq!(fs::read(sentinel).unwrap(), b"unchanged");
    assert_eq!(fs::read(profile).unwrap(), b"prior-profile");
    for pkg in [first, second, third] {
        assert_eq!(
            fs::read(
                s.package_folder(&pkg.id, Folder::Staging)
                    .unwrap()
                    .join("Test.asi")
            )
            .unwrap(),
            b"fixture"
        );
    }
}

#[test]
fn staged_guidance_and_method_are_bound_to_receipts() {
    let (_root, s, cat, http) = setup(
        "Test.zip",
        zip(&[
            ("readme.md", b"## Install\nCopy folder"),
            ("plugins/Mod.asi", b"payload"),
            ("sdk/readme.md", b"## Install\nIgnore"),
            ("install.bat", b"dummy"),
        ]),
    );
    let pkg = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    let guide = s.package_guidance(&pkg.id).unwrap();
    assert_eq!(guide.documents.len(), 1);
    assert_eq!(guide.documents[0].1.parts[0].text, "Copy folder");
    assert_eq!(guide.components.len(), 1);
    assert!(guide.folders.contains("plugins"));
    assert!(
        s.set_package_method(&pkg.id, "stale", "exe", false)
            .is_err()
    );
    assert!(
        s.set_package_method(&pkg.id, &pkg.digest, "unknown", false)
            .is_err()
    );
    s.set_package_method(&pkg.id, &pkg.digest, "manual", false)
        .unwrap();
    let again = Session::open_at(s.dirs.home.clone(), http.clone(), http.clone()).unwrap();
    let scan = || again.packages().remove(0).inspection.unwrap();
    assert_eq!(scan().override_method.as_deref(), Some("manual"));
    s.set_package_method(&pkg.id, &pkg.digest, "auto", false)
        .unwrap();
    assert!(scan().override_method.is_none());
    let stage = s.package_folder(&pkg.id, Folder::Staging).unwrap();
    fs::write(stage.join("readme.md"), b"## Install\nFake folder").unwrap();
    let guide = s.package_guidance(&pkg.id).unwrap();
    assert!(guide.documents.is_empty() && guide.incomplete);
    assert_eq!(http.requests.load(Ordering::Relaxed), 1);
}

fn game(s: &mut Session, path: &Path) -> String {
    fs::create_dir_all(path.join("mods")).unwrap();
    let exe = path.join("vodka.exe");
    fs::write(&exe, b"fake").unwrap();
    s.config.upsert_install(Install {
        id: Install::id_for(&exe),
        build_id: "vodka".into(),
        exe,
        label: "test".into(),
        origin: Origin::Manual,
        mods_dir: None,
        version: None,
    })
}

#[test]
fn staged_bindings_use_the_managed_receipt_and_leave_installed_bindings_untouched() {
    use aviary_core::{frameworks, key_bindings as keys};

    let settings = b"toggle_key=F6";
    let (root, mut s, catalog, http) = setup("Test.zip", zip(&[("plugins/Test.ini", settings)]));
    let runner = root.path().join("game");
    let id = game(&mut s, &runner);
    // No binary owner has been identified for this setting, so the
    // comparison should report an overlap with uncertain activation.
    let other = runner.join("mods/Other.ini");
    fs::write(&other, settings).unwrap();
    let pkg = s
        .download_mod(&catalog, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    let path = s.package_folder(&pkg.id, Folder::Staging).unwrap();
    let game = frameworks::scan(&s, &id, Some(&catalog)).unwrap();
    let ctx = keys::Context::new(&s, &game, "fixture".into()).unwrap();
    let installed = keys::scan(&ctx, &mut keys::Cache::default());

    let report = keys::scan_staged(&s, &pkg.id, &installed).unwrap();
    assert_eq!(report.warnings.len(), 1);
    let finding = &report.warnings[0];
    assert_eq!(finding.kind, "possible");
    assert_eq!(finding.staged.chord, "F6");
    assert_eq!(finding.staged.path.as_deref(), Some("plugins/Test.ini"));
    assert_eq!(finding.installed.provider, "Other");
    assert_eq!(installed.actions.len(), 1);
    assert!(installed.groups.is_empty());
    assert!(!s.dirs.home.join("bindings").exists());
    assert_eq!(fs::read(&other).unwrap(), settings);
    assert_eq!(fs::read(path.join("plugins/Test.ini")).unwrap(), settings);
    assert_eq!(http.requests.load(Ordering::Relaxed), 1);

    fs::remove_file(path.join("plugins/Test.ini")).unwrap();
    assert!(keys::scan_staged(&s, &pkg.id, &installed).is_err());
    assert_eq!(fs::read(other).unwrap(), settings);
}

#[test]
fn framework_download_stages_only_the_verified_vise_runner_and_preserves_the_game() {
    const PROJECT: &str = "https://github.com/letilav0/VISE";
    const FILE: &str = "VISE-Runner-Bundle-1.2.0-windows-x64.zip";
    const URL: &str = "https://github.com/letilav0/VISE/releases/download/v1.2.0/VISE-Runner-Bundle-1.2.0-windows-x64.zip";
    struct Vise {
        bundle: Vec<u8>,
        digest: String,
        transfers: AtomicUsize,
    }
    impl Http for Vise {
        fn get(&self, url: &str, _: &[(&str, &str)], _: Option<&str>) -> Result<Fetched> {
            let body = match url
                .strip_prefix("https://api.github.com/repos/letilav0/VISE")
                .unwrap()
            {
                "" => json!({"name":"VISE","owner":{"login":"letilav0"}}),
                "/releases?per_page=15" => json!([{"tag_name":"v1.2.0","assets":[
                    {"id":1,"name":"VISE-Developer-SDK-1.2.0-windows-x64.zip","size":200,
                     "browser_download_url":format!("{PROJECT}/releases/download/v1.2.0/VISE-Developer-SDK-1.2.0-windows-x64.zip")},
                    {"id":2,"name":FILE,"size":self.bundle.len(),"browser_download_url":URL,
                     "digest":format!("sha256:{}",self.digest)}
                ]}]),
                other => panic!("unexpected request {other}"),
            };
            Ok(Fetched::Body {
                bytes: body.to_string().into_bytes(),
                etag: None,
            })
        }
        fn download(
            &self,
            url: &str,
            _: &[(&str, &str)],
            out: &Path,
            max: u64,
            _: Progress,
        ) -> Result<()> {
            assert_eq!(url, URL);
            assert_eq!(max, self.bundle.len() as u64);
            self.transfers.fetch_add(1, Ordering::Relaxed);
            fs::write(out, &self.bundle).unwrap();
            Ok(())
        }
    }

    for (valid, auto) in [(true, true), (true, false), (false, true), (false, false)] {
        let (root, seed, _, probe) = setup("mod.zip", vec![]);
        let bundle = zip(&[("mods/vise_core.dll", b"new"), ("ViceHook.dll", b"bridge")]);
        let http = Arc::new(Vise {
            digest: if valid {
                sha256_bytes(&bundle)
            } else {
                sha256_bytes(b"other bundle")
            },
            bundle,
            transfers: AtomicUsize::new(0),
        });
        let mut s = Session::open_at(seed.dirs.home.clone(), http.clone(), probe).unwrap();
        s.config.auto_stage_downloads = auto;
        let bin = root.path().join("game");
        game(&mut s, &bin);
        fs::write(bin.join("mods/vise_core.dll"), b"existing").unwrap();
        // Seed only the build-specific update check. Release metadata and bytes
        // must still come from the reviewed VISE project through the fake HTTP client.
        let cached = s
            .dirs
            .cache()
            .join(format!("framework-updates-{}.json", sha256_bytes(b"vodka")));
        fs::create_dir_all(s.dirs.cache()).unwrap();
        fs::write(
            cached,
            json!([{
                "id":"vise","version":"v1.2.0","downloadable":true,"project":PROJECT,
                "checked_at":"2026-01-01T00:00:00Z"
            }])
            .to_string(),
        )
        .unwrap();
        let result = framework_online::download(&s, "vise", "v1.2.0", &|_, _| {});
        assert_eq!(http.transfers.load(Ordering::Relaxed), 1, "{result:?}");
        // Reuse the cached runner metadata with a client that rejects every request.
        s.engine.http = seed.engine.http.clone();
        let browser = root.path().join(FILE);
        fs::write(&browser, &http.bundle).unwrap();
        let (offline, key) = framework_online::local_package(&s, "vise", "v1.2.0").unwrap();
        assert!(framework_online::local_package(&s, "vise", "v1.0.0").is_err());
        let imported = s.stage_local_release(&offline, &key, "v1.2.0", &browser);
        if valid {
            assert_eq!(imported.as_ref().unwrap().id, result.as_ref().unwrap().id);
            assert_eq!(s.packages().len(), 1);
        } else {
            assert!(matches!(imported, Err(Error::HashMismatch { .. })));
        }
        assert_eq!(fs::read(&browser).unwrap(), http.bundle);
        assert_eq!(
            fs::read(bin.join("mods/vise_core.dll")).unwrap(),
            b"existing"
        );
        assert_eq!(fs::read(bin.join("vodka.exe")).unwrap(), b"fake");
        assert_eq!(bin.read_dir().unwrap().count(), 2);
        assert_eq!(bin.join("mods").read_dir().unwrap().count(), 1);
        if valid {
            let mut pkg = result.unwrap();
            if !auto {
                assert_eq!(pkg.status, Status::Downloaded);
                assert!(pkg.stage_error.is_none());
                assert!(s.package_folder(&pkg.id, Folder::Staging).is_err());
                pkg = aviary_core::framework_packages::stage(&s, &pkg.id).unwrap();
            }
            assert_eq!(pkg.status, Status::Staged, "{:?}", pkg.stage_error);
            assert_eq!(pkg.project.as_deref(), Some(PROJECT));
            assert_eq!(pkg.digest, http.digest);
            let saved = s.package_folder(&pkg.id, Folder::Downloads).unwrap();
            assert_eq!(fs::read(saved.join(FILE)).unwrap(), http.bundle);
            let stage = s.package_folder(&pkg.id, Folder::Staging).unwrap();
            assert_eq!(fs::read(stage.join("mods/vise_core.dll")).unwrap(), b"new");
            assert_eq!(fs::read(stage.join("ViceHook.dll")).unwrap(), b"bridge");
            fs::write(stage.join("ViceHook.dll"), b"edited").unwrap();
            let copy = aviary_core::framework_packages::stage(&s, &pkg.id).unwrap();
            let fresh = s.package_folder(&copy.id, Folder::Staging).unwrap();
            assert_ne!(fresh, stage);
            assert_eq!(fs::read(fresh.join("ViceHook.dll")).unwrap(), b"bridge");
            assert_eq!(fs::read(stage.join("ViceHook.dll")).unwrap(), b"edited");
            assert_eq!(http.transfers.load(Ordering::Relaxed), 1);
            fs::write(saved.join(FILE), vec![0; http.bundle.len()]).unwrap();
            assert!(aviary_core::framework_packages::stage(&s, &pkg.id).is_err());
            assert_eq!(s.package_folder(&pkg.id, Folder::Staging).unwrap(), fresh);
        } else {
            assert!(matches!(result, Err(Error::HashMismatch { .. })));
            assert!(s.packages().is_empty());
            let stage = s.storage_path(Folder::Staging);
            assert!(!stage.exists() || stage.read_dir().unwrap().next().is_none());
        }
    }
}

const PRIMARY: &str = "https://git.gtahub.st/seven/test";
const PRIMARY_FILE: &str = "https://git.gtahub.st/seven/test/releases/download/v2.0/mod.zip";
const BACKUP: &str = "https://github.com/backup/test";
const BACKUP_TAG: &str = "https://api.github.com/repos/backup/test/releases/tags/v2.0";
const BACKUP_FILE: &str = "https://github.com/backup/test/releases/download/v2.0/mod.zip";
const INSTALLER: &str = "https://github.com/author/windows-setup/releases";

fn links() -> RepositoryLinks {
    RepositoryLinks {
        primary_url: PRIMARY.into(),
        fallback_url: Some(format!("{BACKUP}/releases")),
        installer_url: Some(INSTALLER.into()),
    }
}

/// No real HTTP. Fail the primary, then accept only the configured exact-tag endpoint
/// and its corresponding asset. Any attempt to use the installer as a mirror fails.
struct BackupFixture {
    not_found: bool,
    release: serde_json::Value,
    bytes: Vec<u8>,
    calls: Mutex<Vec<String>>,
}

impl BackupFixture {
    fn new(bytes: &[u8]) -> Self {
        Self {
            not_found: false,
            release: json!({"tag_name":"v2.0", "assets":[{
                "id":42, "name":"mod.zip", "size":bytes.len(), "browser_download_url": BACKUP_FILE
            }]}),
            bytes: bytes.to_vec(),
            calls: Mutex::default(),
        }
    }
}

impl Http for BackupFixture {
    fn get(&self, url: &str, _: &[(&str, &str)], _: Option<&str>) -> Result<Fetched> {
        self.calls.lock().unwrap().push(url.into());
        assert_eq!(url, BACKUP_TAG);
        Ok(Fetched::Body {
            bytes: serde_json::to_vec(&self.release).unwrap(),
            etag: None,
        })
    }

    fn download(
        &self,
        url: &str,
        _: &[(&str, &str)],
        out: &Path,
        max: u64,
        _: Progress,
    ) -> Result<()> {
        self.calls.lock().unwrap().push(url.into());
        match url {
            PRIMARY_FILE if self.not_found => Err(Error::NotFound(url.into())),
            PRIMARY_FILE => {
                fs::write(out, b"interrupted").unwrap();
                Err(Error::Network("primary connection lost".into()))
            }
            BACKUP_FILE => {
                assert_eq!(max, self.bytes.len() as u64);
                fs::write(out, &self.bytes).unwrap();
                Ok(())
            }
            _ => panic!("unexpected transfer {url}"),
        }
    }
}

#[test]
fn primary_success_and_integrity_failure_never_contact_the_backup() {
    for valid in [true, false] {
        let (_tmp, mut s, mut cat, http) = setup("mod.zip", zip(&[("test.asi", b"ok")]));
        s.set_repositories(links()).unwrap();
        if !valid {
            cat.mods[0].entry.versions[0].asset.sha256 = sha256_bytes(b"different release");
        }
        // Fixture rejects any metadata request or transfer outside the primary.
        let result = s.download_mod(&cat, "source:test", "v2.0", &|_, _| {});
        assert_eq!(http.requests.load(Ordering::Relaxed), 1);
        if valid {
            let pkg = result.unwrap();
            assert_eq!(pkg.status, Status::Staged);
            assert!(pkg.fallback_used.is_none());
            assert_eq!(pkg.installer_url.as_deref(), Some(INSTALLER));
        } else {
            assert!(matches!(result, Err(Error::HashMismatch { .. })));
            assert!(s.packages().is_empty());
        }
    }
}

#[test]
fn exact_backup_stages_verified_bytes_and_keeps_primary_identity_after_restart() {
    for not_found in [false, true] {
        let data = zip(&[("mod/test.asi", b"verified plugin")]);
        let (_tmp, mut s, cat, probe) = setup("mod.zip", data.clone());
        s.set_repositories(links()).unwrap();
        let http = Arc::new(BackupFixture {
            not_found,
            ..BackupFixture::new(&data)
        });
        let s = Session::open_at(s.dirs.home.clone(), http.clone(), probe.clone()).unwrap();
        let pkg = s
            .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
            .unwrap();
        assert_eq!(pkg.status, Status::Staged, "{:?}", pkg.stage_error);
        assert_eq!(pkg.digest, sha256_bytes(&data));
        assert_eq!(pkg.url, PRIMARY_FILE);
        assert_eq!(pkg.project.as_deref(), Some(PRIMARY));
        assert_eq!(pkg.fallback_used.as_deref(), Some(BACKUP));
        assert_eq!(pkg.installer_url.as_deref(), Some(INSTALLER));
        let original = s.package_folder(&pkg.id, Folder::Downloads).unwrap();
        let staged = s.package_folder(&pkg.id, Folder::Staging).unwrap();
        assert_eq!(fs::read(original.join("mod.zip")).unwrap(), data);
        assert_eq!(
            fs::read(staged.join("mod/test.asi")).unwrap(),
            b"verified plugin"
        );
        let mut reopened = Session::open_at(s.dirs.home.clone(), http.clone(), probe).unwrap();
        let stored = reopened.packages().pop().unwrap();
        assert_eq!(stored.fallback_used.as_deref(), Some(BACKUP));
        assert_eq!(stored.url, PRIMARY_FILE);
        assert_eq!(
            reopened
                .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
                .unwrap()
                .id,
            pkg.id
        );
        // The installer's current setting is independent of the saved transfer history.
        reopened
            .set_repositories(RepositoryLinks {
                primary_url: PRIMARY.into(),
                fallback_url: None,
                installer_url: None,
            })
            .unwrap();
        let stored = reopened.packages().pop().unwrap();
        assert!(stored.installer_url.is_none());
        assert_eq!(stored.fallback_used.as_deref(), Some(BACKUP));
        assert_eq!(
            *http.calls.lock().unwrap(),
            [PRIMARY_FILE, BACKUP_TAG, BACKUP_FILE]
        );
    }
}

#[test]
fn backup_metadata_and_bytes_must_agree_with_the_original_release() {
    let data = zip(&[("test.asi", b"expected")]);
    for mismatch in ["tag", "filename", "size", "digest", "bytes"] {
        let (_tmp, mut s, cat, _) = setup("mod.zip", data.clone());
        s.set_repositories(links()).unwrap();
        let mut fixture = BackupFixture::new(&data);
        match mismatch {
            "tag" => fixture.release["tag_name"] = json!("v2.1"),
            "filename" => fixture.release["assets"][0]["name"] = json!("Mod.zip"),
            "size" => fixture.release["assets"][0]["size"] = json!(data.len() + 1),
            "digest" => {
                fixture.release["assets"][0]["digest"] =
                    json!(format!("sha256:{}", sha256_bytes(b"wrong")))
            }
            "bytes" => fixture.bytes[0] ^= 1,
            _ => unreachable!(),
        }
        let http = Arc::new(fixture);
        s.engine.http = http.clone();
        let err = s
            .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
            .unwrap_err();
        let mut expected = vec![PRIMARY_FILE, BACKUP_TAG];
        if mismatch == "bytes" {
            assert!(matches!(err, Error::HashMismatch { .. }));
            expected.push(BACKUP_FILE);
        }
        assert_eq!(*http.calls.lock().unwrap(), expected, "{mismatch}");
        assert!(s.packages().is_empty());
        for dir in [
            s.storage_path(Folder::Downloads),
            s.storage_path(Folder::Staging),
            s.dirs.home.join("packages"),
        ] {
            assert!(
                !dir.exists() || fs::read_dir(dir).unwrap().next().is_none(),
                "{mismatch}"
            );
        }
    }
}

#[test]
fn clearing_repositories_survives_restart_and_suppresses_the_suggested_installer() {
    let (_tmp, mut s, cat, probe) = setup("mod.zip", zip(&[("test.asi", b"ok")]));
    s.set_repositories(links()).unwrap();
    s.set_repositories(RepositoryLinks {
        primary_url: PRIMARY.into(),
        fallback_url: None,
        installer_url: None,
    })
    .unwrap();
    let http = Arc::new(BackupFixture::new(&probe.data));
    let mut s = Session::open_at(s.dirs.home.clone(), http.clone(), probe.clone()).unwrap();
    assert!(
        s.download_mod(&cat, "source:test", "v2.0", &|_, _| {})
            .is_err()
    );
    assert_eq!(*http.calls.lock().unwrap(), [PRIMARY_FILE]);
    s.engine.http = probe;
    let pkg = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    assert!(pkg.fallback_used.is_none());
    assert!(pkg.installer_url.is_none());
}

#[test]
fn download_and_stage_before_selecting_game_then_identify_manually_installed_file() {
    let data = zip(&[("mod/Test.dll", b"binary"), ("mod/readme.txt", b"help")]);
    let (root, mut s, cat, http) = setup("Mod.zip", data.clone());
    let download = root.path().join("Downloads");
    let staging = root.path().join("Staging");
    s.set_storage(Folder::Downloads, Some(download.clone()))
        .unwrap();
    s.set_storage(Folder::Staging, Some(staging.clone()))
        .unwrap();
    let r = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    assert_eq!(r.status, Status::Staged, "{:?}", r.stage_error);
    assert_eq!(r.method, Method::Manual);
    assert_eq!(r.files, ["mod/Test.dll"]);
    assert_eq!(
        r.installer_url.as_deref(),
        Some("https://git.gtahub.st/seven/test-installer/releases")
    );
    let saved = s.package_folder(&r.id, Folder::Downloads).unwrap();
    let stage = s.package_folder(&r.id, Folder::Staging).unwrap();
    assert!(saved.starts_with(&download) && stage.starts_with(&staging));
    assert_eq!(fs::read(saved.join("Mod.zip")).unwrap(), data);
    assert_eq!(fs::read(stage.join("mod/readme.txt")).unwrap(), b"help");
    let mut s = Session::open_at(s.dirs.home.clone(), http.clone(), http.clone()).unwrap();
    assert_eq!(s.storage_path(Folder::Staging), staging);
    assert_eq!(s.packages()[0].id, r.id);
    s.set_storage(Folder::Staging, None).unwrap();
    assert_eq!(s.package_folder(&r.id, Folder::Staging).unwrap(), stage);
    let bin = root.path().join("game");
    let id = game(&mut s, &bin);
    let t = s.target(&cat.builds, None).unwrap();
    assert!(s.manage_scan(t, &cat).unwrap().is_empty());
    assert!(s.engine.state(t).unwrap().mods.is_empty());
    s.save_package_version(&id, &r.key, Some("1.0".into()))
        .unwrap();
    assert_eq!(s.package_versions(&id).unwrap()[&r.key], "1.0");
    assert!(
        s.save_package_version(&id, "other", Some("x".into()))
            .is_err()
    );
    s.save_package_version(&id, &r.key, None).unwrap();
    assert!(s.package_versions(&id).unwrap().is_empty());
    fs::rename(stage.join("mod/Test.dll"), bin.join("mods/Test.dll")).unwrap();
    let items = s.manage_scan(t, &cat).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].installed_version.as_deref(), Some("v2.0"));
    assert_eq!(items[0].evidence, Some("hash"));
    assert!(items[0].link.is_none());
    assert_eq!(s.packages()[0].status, Status::Downloaded);
    assert_eq!(s.stage_download(&r.id).unwrap().status, Status::Staged);
    assert_eq!(http.requests.load(Ordering::Relaxed), 1);
    assert_eq!(fs::read(bin.join("mods/Test.dll")).unwrap(), b"binary");
}

#[test]
fn saving_downloads_without_staging_and_offline_retry_survive_restart() {
    for local in [true, false] {
        let data = zip(&[("plugins/test.asi", b"fixture")]);
        let (root, mut s, cat, http) = setup("mod.zip", data.clone());
        s.config.auto_stage_downloads = false;
        s.save().unwrap();
        let request = |s: &Session| {
            if local {
                let file = root.path().join("mod.zip");
                fs::write(&file, &data).unwrap();
                s.stage_local_release(&cat, "source:test", "v2.0", &file)
                    .unwrap()
            } else {
                s.download_mod(&cat, "source:test", "v2.0", &|_, _| {})
                    .unwrap()
            }
        };
        let pkg = request(&s);
        assert!(pkg.downloads);
        assert_eq!(pkg.size, data.len() as u64);
        assert_eq!(pkg.status, Status::Downloaded);
        assert!(
            pkg.stage_error.is_none() && pkg.stage_review.is_none() && pkg.inspection.is_none()
        );
        assert!(!s.storage_path(Folder::Staging).exists());
        let s = Session::open_at(s.dirs.home.clone(), http.clone(), http.clone()).unwrap();
        assert!(!s.config.auto_stage_downloads);
        assert_eq!(s.packages()[0].size, data.len() as u64);
        assert_eq!(request(&s).status, Status::Downloaded);
        assert!(!s.storage_path(Folder::Staging).exists());
        let staged = s.stage_download(&pkg.id).unwrap();
        assert_eq!(staged.status, Status::Staged);
        assert_eq!(staged.inspection.unwrap().payloads, ["plugins/test.asi"]);
        assert_eq!(http.requests.load(Ordering::Relaxed), usize::from(!local));
    }
}

#[test]
fn restoring_archive_retains_prior_stage_and_repushed_asset_never_inherits_it() {
    let (root, mut s, mut cat, http) = setup("Test.asi", b"original".to_vec());
    cat.mods[0].entry.versions[0].asset.sha256.clear();
    let first = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    let stage = s.package_folder(&first.id, Folder::Staging).unwrap();
    let original = s
        .package_folder(&first.id, Folder::Downloads)
        .unwrap()
        .join("Test.asi");
    fs::remove_file(&original).unwrap();
    fs::write(stage.join("settings.ini"), b"user settings").unwrap();
    assert_eq!(s.packages()[0].status, Status::Staged);
    assert!(!s.packages()[0].downloads);
    s.config.auto_stage_downloads = false;
    let restored = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    assert_eq!(restored.id, first.id);
    assert!(restored.downloads);
    assert_eq!(restored.status, Status::Staged);
    assert_eq!(
        s.package_folder(&restored.id, Folder::Staging).unwrap(),
        stage
    );
    assert_eq!(http.requests.load(Ordering::Relaxed), 2);
    let file = root.path().join("Test.asi");
    fs::write(&file, b"changed!").unwrap();
    let changed = s
        .stage_local_release(&cat, "source:test", "v2.0", &file)
        .unwrap();
    assert_ne!(first.id, changed.id);
    assert_eq!(changed.status, Status::Downloaded);
    assert!(s.package_folder(&changed.id, Folder::Staging).is_err());
    assert_eq!(
        s.stage_download(&changed.id).unwrap().status,
        Status::Staged
    );
    assert_eq!(s.packages().len(), 2);
    assert_eq!(fs::read(stage.join("Test.asi")).unwrap(), b"original");
    assert_eq!(
        fs::read(stage.join("settings.ini")).unwrap(),
        b"user settings"
    );
}

#[test]
fn advertised_size_change_and_tampered_download_require_new_transfer() {
    let (_root, mut s, mut cat, http) = setup("Test.asi", b"original".to_vec());
    s.config.auto_stage_downloads = false;
    cat.mods[0].entry.versions[0].asset.sha256.clear();
    let pkg = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    let archive = s
        .package_folder(&pkg.id, Folder::Downloads)
        .unwrap()
        .join("Test.asi");
    fs::write(&archive, b"changed!").unwrap();
    assert!(matches!(
        s.stage_download(&pkg.id),
        Err(Error::HashMismatch { .. })
    ));
    assert_eq!(http.requests.load(Ordering::Relaxed), 1);
    let replaced = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    assert_eq!(replaced.id, pkg.id);
    assert_eq!(replaced.status, Status::Downloaded);
    assert_eq!(http.requests.load(Ordering::Relaxed), 2);
    cat.mods[0].entry.versions[0].asset.size += 1;
    assert!(matches!(
        s.download_mod(&cat, "source:test", "v2.0", &|_, _| {}),
        Err(Error::SizeMismatch { .. })
    ));
    assert_eq!(http.requests.load(Ordering::Relaxed), 3);
    assert_eq!(s.stage_download(&pkg.id).unwrap().status, Status::Staged);
}

#[test]
fn failed_stage_is_retryable_offline_and_preserves_game_and_existing_files() {
    let (root, mut s, cat, http) = setup(
        "mod.zip",
        zip(&[
            ("setup.bat", b"not a real script"),
            ("run.exe", b"fake"),
            ("plugin.asi", b"dummy"),
        ]),
    );
    let bin = root.path().join("game");
    game(&mut s, &bin);
    fs::write(bin.join("mods/plugin.asi"), b"unchanged").unwrap();
    fs::write(
        s.storage_folder(Folder::Downloads).unwrap().join("mod.zip"),
        b"keep",
    )
    .unwrap();
    s.config.staging_dir = Some(bin.join("mods"));
    let r = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    assert_eq!(r.status, Status::Downloaded);
    assert!(r.stage_error.is_some());
    assert_eq!(s.packages()[0].status, Status::Downloaded);
    s.set_storage(Folder::Staging, None).unwrap();
    let staged = s.stage_download(&r.id).unwrap();
    assert_eq!(staged.method, Method::Mixed);
    assert_eq!(staged.files.len(), 3);
    assert!(staged.stage_error.is_none());
    assert_eq!(fs::read(bin.join("mods/plugin.asi")).unwrap(), b"unchanged");
    assert_eq!(fs::read_dir(bin.join("mods")).unwrap().count(), 1);
    assert_eq!(
        fs::read(s.storage_path(Folder::Downloads).join("mod.zip")).unwrap(),
        b"keep"
    );
    assert_eq!(
        s.download_mod(&cat, "source:test", "v2.0", &|_, _| {})
            .unwrap()
            .id,
        staged.id
    );
    assert_eq!(http.requests.load(Ordering::Relaxed), 1);
}

#[test]
fn rejects_overlap_invalid_catalog_selections_and_damaged_transfers() {
    let (root, mut s, mut cat, http) = setup("mod.zip", b"not an archive".to_vec());
    let bin = root.path().join("game");
    game(&mut s, &bin);
    for path in [
        bin.join("plugins"),
        bin.join("mods"),
        s.dirs.library(),
        s.storage_path(Folder::Downloads).join("nested"),
    ] {
        assert!(s.set_storage(Folder::Staging, Some(path)).is_err());
    }
    assert!(s.config.staging_dir.is_none());
    assert!(s.stage_download("../bad").is_err());
    assert!(
        s.download_mod(&cat, "source:test", "wrong", &|_, _| {})
            .is_err()
    );
    assert_eq!(http.requests.load(Ordering::Relaxed), 0);
    cat.mods[0].entry.versions[0].asset.sha256 = sha256_bytes(b"wrong");
    assert!(matches!(
        s.download_mod(&cat, "source:test", "v2.0", &|_, _| {}),
        Err(Error::HashMismatch { .. })
    ));
    assert!(s.packages().is_empty());
    cat.mods[0].entry.versions[0].asset.sha256.clear();
    let r = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    assert_eq!(r.status, Status::Downloaded);
    assert!(r.stage_error.is_some());
    let file = s
        .package_folder(&r.id, Folder::Downloads)
        .unwrap()
        .join(&r.filename);
    fs::write(file, vec![1; http.data.len()]).unwrap();
    assert!(matches!(
        s.stage_download(&r.id),
        Err(Error::HashMismatch { .. })
    ));
    assert!(s.package_folder(&r.id, Folder::Staging).is_err());
}

#[test]
fn moving_a_package_out_of_storage_does_not_orphan_a_manual_version() {
    let (root, mut s, cat, _http) = setup("Setup.exe", b"fixture".to_vec());
    let id = game(&mut s, &root.path().join("game"));
    let pkg = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    s.save_package_version(&id, &pkg.key, Some("1.4".into()))
        .unwrap();
    for (folder, to) in [
        (Folder::Downloads, "moved-original"),
        (Folder::Staging, "moved-stage"),
    ] {
        fs::rename(
            s.package_folder(&pkg.id, folder).unwrap(),
            root.path().join(to),
        )
        .unwrap();
    }
    assert!(s.packages().is_empty());
    assert_eq!(s.package_versions(&id).unwrap()[&pkg.key], "1.4");
    s.save_package_version(&id, &pkg.key, None).unwrap();
    assert!(s.package_versions(&id).unwrap().is_empty());
}

#[test]
fn portable_zip_verifies_legacy_stage_and_survives_a_restart_before_selection() {
    use aviary_core::applications as apps;
    struct Stopped;
    impl apps::Processes for Stopped {
        fn status(&self, _: &Path, _: &str) -> &'static str {
            "stopped"
        }
    }
    let tree: &[(&str, &[u8])] = &[
        ("app/Test.exe", b"fake"),
        ("app/dashboard/index.html", b"html"),
        ("app/server/index.js", b"const APP_VERSION = '2.0';"),
        ("app/node_modules/demo/client.js", b"client"),
        ("app/python/python.exe", b"runtime"),
        ("app/plug/Test.asi", b"plugin"),
    ];
    let data = zip(tree);
    let (root, session, cat, http) = setup("test.zip", data.clone());
    let archive = root.path().join("test.zip");
    fs::write(&archive, &data).unwrap();
    let pkg = session
        .stage_local_release(&cat, "source:test", "v2.0", &archive)
        .unwrap();
    let stage = session.package_folder(&pkg.id, Folder::Staging).unwrap();
    let home = root.path().join("home");
    let receipt = home.join("packages").join(format!("{}.json", pkg.id));
    let mut legacy: serde_json::Value =
        serde_json::from_slice(&fs::read(&receipt).unwrap()).unwrap();
    assert_eq!(legacy["tree"].as_object().unwrap().len(), tree.len());
    legacy.as_object_mut().unwrap().remove("tree");
    fs::write(&receipt, serde_json::to_vec(&legacy).unwrap()).unwrap();
    let mut r = json!({"project":"https://git.gtahub.st/seven/test","action":"inspect","method":"portable_plugins","receipt":pkg.id});
    let inspect = || {
        apps::change(
            &session,
            serde_json::from_value(r.clone()).unwrap(),
            &Stopped,
        )
    };
    let support = stage.join("app/node_modules/demo/client.js");
    fs::write(&support, b"change").unwrap();
    assert!(inspect().is_err());
    fs::write(&support, b"client").unwrap();
    let review = serde_json::to_value(inspect().unwrap().unwrap()).unwrap();
    assert_eq!(review["executables"], json!(["app/Test.exe"]));
    r["action"] = json!("prepare");
    r["exe"] = json!("app/Test.exe");
    r["token"] = review["token"].clone();
    apps::change(&session, serde_json::from_value(r).unwrap(), &Stopped).unwrap();
    drop(session);
    let s = Session::open_at(home, http.clone(), http.clone()).unwrap();
    let list = || serde_json::to_value(apps::list(&s, &Stopped).unwrap()).unwrap();
    let pending = list();
    assert!(pending[0]["active"].is_null());
    assert_eq!(pending[0]["pending"]["ready"], true);
    let activate = json!({"project":"https://git.gtahub.st/seven/test","action":"activate","revision":pending[0]["revision"]});
    apps::change(&s, serde_json::from_value(activate).unwrap(), &Stopped).unwrap();
    let app = list();
    assert_eq!(app[0]["version"], "2.0");
    let active = Path::new(app[0]["active"]["root"].as_str().unwrap());
    assert_ne!(active, stage);
    for (name, expected) in tree {
        assert_eq!(fs::read(active.join(name)).unwrap(), *expected);
        assert_eq!(fs::read(stage.join(name)).unwrap(), *expected);
    }
    assert_eq!(fs::read(archive).unwrap(), data);
    assert_eq!(http.requests.load(Ordering::Relaxed), 0);
}

#[test]
fn import_browser_zip_then_stage_offline_and_only_move_the_selected_copy() {
    let data = zip(&[("plugins/test.asi", b"plugin")]);
    let (root, mut s, cat, http) = setup("mod.zip", data.clone());
    s.config.auto_stage_downloads = false;
    let imports = root.path().join("Browser");
    fs::create_dir(&imports).unwrap();
    let original = imports.join("mod (2).ZIP");
    fs::write(&original, &data).unwrap();
    let do_import = || {
        s.stage_local_release(&cat, "source:test", "v2.0", &original)
            .unwrap()
    };
    let pkg = do_import();
    assert_eq!(pkg.status, Status::Downloaded);
    let saved = s
        .package_folder(&pkg.id, Folder::Downloads)
        .unwrap()
        .join("mod.zip");
    assert_eq!(fs::read(&saved).unwrap(), data);
    assert_eq!(do_import().id, pkg.id);
    assert_eq!(
        s.storage_path(Folder::Downloads)
            .read_dir()
            .unwrap()
            .count(),
        1
    );
    assert!(s.finish_zip_move(&saved, &pkg).is_err());
    fs::write(&original, vec![0; data.len()]).unwrap();
    assert!(s.finish_zip_move(&original, &pkg).is_err());
    assert!(original.exists());
    fs::write(&original, &data).unwrap();
    fs::write(&saved, vec![0; data.len()]).unwrap();
    assert!(s.finish_zip_move(&original, &pkg).is_err());
    assert_eq!(fs::read(&original).unwrap(), data);
    fs::write(&saved, &data).unwrap();
    s.finish_zip_move(&original, &pkg).unwrap();
    assert!(!original.exists());
    assert_eq!(fs::read(&saved).unwrap(), data);
    let staged = s.stage_download(&pkg.id).unwrap();
    assert_eq!(staged.status, Status::Staged);
    let folder = s.package_folder(&pkg.id, Folder::Staging).unwrap();
    assert_eq!(
        fs::read(folder.join("plugins/test.asi")).unwrap(),
        b"plugin"
    );
    assert_eq!(http.requests.load(Ordering::Relaxed), 0);
}

#[test]
fn local_zip_checks_structure_and_protects_game_files() {
    for bytes in [b"not a zip".to_vec(), zip(&[("../bad.dll", b"bad")])] {
        let (root, mut s, cat, _) = setup("mod.zip", bytes.clone());
        s.config.auto_stage_downloads = false;
        let file = root.path().join("mod.zip");
        fs::write(&file, &bytes).unwrap();
        assert!(
            s.stage_local_release(&cat, "source:test", "v2.0", &file)
                .is_err()
        );
        assert!(s.packages().is_empty());
        assert_eq!(fs::read(file).unwrap(), bytes);
    }
    let bytes = zip(&[("test.asi", b"plug")]);
    let (root, mut s, cat, _) = setup("mod.zip", bytes.clone());
    let bin = root.path().join("game");
    game(&mut s, &bin);
    let file = bin.join("mods/mod.zip");
    fs::write(&file, &bytes).unwrap();
    let pkg = s
        .stage_local_release(&cat, "source:test", "v2.0", &file)
        .unwrap();
    assert!(s.finish_zip_move(&file, &pkg).is_err());
    assert_eq!(fs::read(&file).unwrap(), bytes);
    assert_eq!(pkg.status, Status::Staged);
}

#[test]
fn local_recovery_checks_the_selected_release_and_leaves_the_original_untouched() {
    let data = zip(&[("test.asi", b"plugin")]);
    let (root, s, cat, http) = setup("mod.zip", data.clone());
    let file = root.path().join("mod.zip");
    let other = root.path().join("other.zip");
    fs::write(&other, &data).unwrap();
    assert!(
        s.stage_local_release(&cat, "source:test", "v2.0", &other)
            .is_err()
    );
    fs::write(&file, vec![0; data.len()]).unwrap();
    assert!(matches!(
        s.stage_local_release(&cat, "source:test", "v2.0", &file),
        Err(Error::HashMismatch { .. })
    ));
    fs::write(&file, &data).unwrap();
    let pkg = s
        .stage_local_release(&cat, "source:test", "v2.0", &file)
        .unwrap();
    assert_eq!(pkg.status, Status::Staged);
    assert_eq!(pkg.digest, sha256_bytes(&data));
    assert_eq!(fs::read(&file).unwrap(), data);
    assert_eq!(http.requests.load(Ordering::Relaxed), 0);
    let original = s
        .package_folder(&pkg.id, Folder::Downloads)
        .unwrap()
        .join("mod.zip");
    fs::write(&original, vec![1; data.len()]).unwrap();
    fs::rename(
        s.package_folder(&pkg.id, Folder::Staging)
            .unwrap()
            .join("test.asi"),
        root.path().join("test.asi"),
    )
    .unwrap();
    let retry = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    assert_eq!(retry.status, Status::Staged);
    assert_eq!(http.requests.load(Ordering::Relaxed), 1);
}

#[test]
fn loose_files_are_staged_without_execution() {
    for (name, method) in [
        ("Test.luau", Method::Manual),
        ("Test.BAT", Method::Bat),
        ("Setup.exe", Method::Exe),
        ("Setup.msi", Method::Exe),
    ] {
        let (_root, s, cat, _http) = setup(name, b"inert".to_vec());
        let r = s
            .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
            .unwrap();
        assert_eq!(r.method, method, "{name} {:?}", r.stage_error);
        assert_eq!(
            fs::read(s.package_folder(&r.id, Folder::Staging).unwrap().join(name)).unwrap(),
            b"inert"
        );
        assert!(s.config.active.is_none());
    }
}

#[test]
fn inspection_finds_the_wardrobe_batch_entry_point_and_skips_embedded_runtimes() {
    let (_root, s, cat, _) = setup(
        "mod.zip",
        zip(&[
            ("Install.bat", b"fixture"),
            ("Uninstall.bat", b"fixture"),
            ("setup/setup.py", b"helper"),
            ("setup/python/python.exe", b"runtime"),
            ("setup/python/bin/embedded.dll", b"runtime"),
            ("setup/pack-tools/python312.dll", b"runtime"),
            ("setup/pack-tools/pythonw.exe", b"runtime"),
            ("setup/pack-tools/7za.exe", b"tool"),
            ("setup/pack-tools/vcruntime140.dll", b"runtime"),
            ("mods/WardrobeStudio.asi", b"plugin"),
            ("mods/WardrobeStudioArchives.dll", b"archive"),
            ("mods/UiKit.dll", b"helper"),
            ("setup/recipe/pause/0-WardrobeStudioRow.asi", b"row"),
        ]),
    );
    let pkg = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    let found = pkg.inspection.as_ref().unwrap();
    assert!(!found.incomplete);
    assert_eq!(found.preferred.as_deref(), Some("Install.bat"));
    assert_eq!(found.installers, ["Install.bat", "setup/setup.py"]);
    assert_eq!(
        found.payloads,
        [
            "mods/UiKit.dll",
            "mods/WardrobeStudio.asi",
            "mods/WardrobeStudioArchives.dll",
            "setup/recipe/pause/0-WardrobeStudioRow.asi",
        ]
    );
    let record = s
        .dirs
        .home
        .join("packages")
        .join(format!("{}.json", pkg.id));
    let original = fs::read(&record).unwrap();
    let receipt: serde_json::Value = serde_json::from_slice(&original).unwrap();
    assert!(receipt["info"].get("inspection").is_none());
    let refreshed = s.packages().pop().unwrap();
    assert_eq!(refreshed.inspection.unwrap().payloads, found.payloads);
    assert_eq!(fs::read(record).unwrap(), original);
}

#[test]
fn inspection_prefers_real_car_logos_installer_and_preserves_french_uninstallers() {
    const INSTALLER: &str = "Vrais-Logos-Voitures-1.6/Installer.bat";
    const HELPER: &str = "Vrais-Logos-Voitures-1.6/logos-installeur.exe";
    const MOD: &str = "Vrais-Logos-Voitures-1.6/carswap.dll";
    const ASSETS: &str = "Vrais-Logos-Voitures-1.6/logos.pak";
    for uninstaller in [
        "Vrais-Logos-Voitures-1.6/Desinstaller.bat",
        "Vrais-Logos-Voitures-1.6/Désinstaller.bat",
        "Vrais-Logos-Voitures-1.6/DÉSINSTALLER.CMD",
    ] {
        let (_root, s, cat, _) = setup(
            "logos.zip",
            zip(&[
                (INSTALLER, b"install"),
                (uninstaller, b"uninstall"),
                (HELPER, b"helper"),
                (MOD, b"mod"),
                (ASSETS, b"textures"),
            ]),
        );
        let pkg = s
            .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
            .unwrap();
        let stage = s.package_folder(&pkg.id, Folder::Staging).unwrap();
        assert_eq!(fs::read(stage.join(uninstaller)).unwrap(), b"uninstall");
        assert_eq!(fs::read(stage.join(ASSETS)).unwrap(), b"textures");
        let found = pkg.inspection.unwrap();
        assert_eq!(found.preferred.as_deref(), Some(INSTALLER), "{uninstaller}");
        assert_eq!(found.installers, [INSTALLER, HELPER]);
        assert_eq!(found.payloads, [MOD]);
        assert_eq!(pkg.files, [HELPER, INSTALLER, MOD]);
        assert_eq!(pkg.method, Method::Mixed);
    }
}

#[test]
fn inspection_reads_current_root_and_nested_mod_files_without_changing_trusted_entries() {
    let (_root, s, cat, http) = setup(
        "mod.zip",
        zip(&[
            ("HudMeters.asi", b"plugin"),
            ("HudMeters/tools/get_icons.py", b"tool"),
            ("OuterMod/mods/A.DLL", b"native"),
            ("OuterMod/plugins/B.ASI", b"plugin"),
            ("OuterMod/scripts/C.LuaU", b"script"),
            ("OuterMod/README.md", b"info"),
        ]),
    );
    let pkg = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    let stage = s.package_folder(&pkg.id, Folder::Staging).unwrap();
    let found = pkg.inspection.unwrap();
    assert!(found.installers.is_empty());
    assert_eq!(
        found.payloads,
        [
            "HudMeters.asi",
            "OuterMod/mods/A.DLL",
            "OuterMod/plugins/B.ASI",
            "OuterMod/scripts/C.LuaU",
        ]
    );
    let extra = "OuterMod/Install-VISE.CMD";
    fs::write(stage.join(extra), b"fixture").unwrap();
    for refreshed in [
        s.packages().pop().unwrap(),
        s.stage_download(&pkg.id).unwrap(),
        s.download_mod(&cat, "source:test", "v2.0", &|_, _| {})
            .unwrap(),
    ] {
        assert_eq!(
            refreshed.inspection.unwrap().preferred.as_deref(),
            Some(extra)
        );
        assert!(!refreshed.files.iter().any(|file| file == extra));
    }
    fs::remove_file(stage.join(extra)).unwrap();
    assert!(
        s.packages()[0]
            .inspection
            .as_ref()
            .unwrap()
            .installers
            .is_empty()
    );
    fs::write(stage.join("HudMeters.asi"), b"changed").unwrap();
    let damaged = s.packages().pop().unwrap();
    assert_eq!(damaged.status, Status::Downloaded);
    assert!(damaged.inspection.is_none());
    assert_eq!(http.requests.load(Ordering::Relaxed), 1);
}

#[test]
fn inspection_does_not_pick_a_launcher_or_guess_between_installers() {
    let (_root, s, cat, _) = setup(
        "mod.zip",
        zip(&[
            ("LootGoblinTracker.exe", b"viewer"),
            ("node.exe", b"runtime"),
            ("Start-Tracker.bat", b"launcher"),
            ("Uninstall-Tracker.bat", b"uninstaller"),
            ("scripts/deploy.ps1", b"deploy"),
            ("scripts/diagnose.ps1", b"diagnose"),
            ("plugin/build/auto_tracker.asi", b"plugin"),
            ("scripts/lib/Tracker.luau", b"supporting script"),
            ("scripts/examples/Demo.luau", b"example"),
            ("sdk/luau/Types.luau", b"SDK"),
            ("plugins/.disabled/hello.asi", b"disabled"),
            (
                "runtime/scripthook-vi/runner/runner/xinput1_4.dll",
                b"bridge",
            ),
            ("vendor/save-garage/engine/installtoken.py", b"library"),
            (
                "vendor/save-garage/engine/xbox_cloud/windows/native_storage_broker.ps1",
                b"tool",
            ),
            ("scripts/installtoken.py", b"module"),
            ("server/node_modules/helper/install.bat", b"ignored"),
        ]),
    );
    let pkg = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    let stage = s.package_folder(&pkg.id, Folder::Staging).unwrap();
    let found = pkg.inspection.unwrap();
    assert_eq!(found.preferred, None);
    assert_eq!(found.installers.len(), 4);
    assert_eq!(
        found.payloads,
        ["plugin/build/auto_tracker.asi", "scripts/lib/Tracker.luau"]
    );
    for name in [
        "setup.msi",
        "mod-installer.exe",
        "Install.ps1",
        "install.cmd",
    ] {
        fs::write(stage.join(name), b"candidate").unwrap();
        let summary = s.packages().pop().unwrap().inspection.unwrap();
        assert_eq!(summary.preferred.as_deref(), Some(name));
        fs::write(stage.join("setup.bat"), b"alternative").unwrap();
        assert!(
            s.packages()[0]
                .inspection
                .as_ref()
                .unwrap()
                .preferred
                .is_none()
        );
        fs::remove_file(stage.join("setup.bat")).unwrap();
        fs::remove_file(stage.join(name)).unwrap();
    }
}

#[test]
fn inspection_preserves_loader_folders_and_sibling_package_files() {
    let payload = zip(&[
        ("README.md", b"example readme"),
        ("Demo/Package/mods/Mod.dll", b"fixture"),
    ]);
    let (_root, s, cat, _) = setup("demo.zip", payload);
    let pkg = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    assert_eq!(pkg.inspection.unwrap().content_root, "Demo/Package");
    let root = s.package_folder(&pkg.id, Folder::Staging).unwrap();
    fs::write(root.join("Config.ini"), b"example config").unwrap();
    assert_eq!(
        s.packages().pop().unwrap().inspection.unwrap().content_root,
        ""
    );
}

#[test]
fn incomplete_inspection_does_not_suggest_an_installer() {
    let (_root, s, cat, _) = setup("install.cmd", b"fixture".to_vec());
    let pkg = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    let stage = s.package_folder(&pkg.id, Folder::Staging).unwrap();
    let deep = stage.join("d/".repeat(17));
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("setup.exe"), b"fixture").unwrap();
    let found = s.packages().pop().unwrap().inspection.unwrap();
    assert!(found.incomplete);
    assert_eq!(found.installers, ["install.cmd"]);
    assert!(found.preferred.is_none());
}

#[test]
fn a_receipt_cannot_supply_inspection_results_or_redirect_scanning_into_the_game() {
    let (root, mut s, cat, _) = setup("test.asi", b"fixture".to_vec());
    let pkg = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    let path = s
        .dirs
        .home
        .join("packages")
        .join(format!("{}.json", pkg.id));
    let mut receipt: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    receipt["info"]["inspection"] = json!({
        "installers": ["setup.cmd"], "preferred": "setup.cmd", "payloads": [], "incomplete": false
    });
    fs::write(&path, receipt.to_string()).unwrap();
    let actual = s.packages().pop().unwrap().inspection.unwrap();
    assert!(actual.installers.is_empty());
    assert_eq!(actual.payloads, ["test.asi"]);

    let bin = root.path().join("game");
    game(&mut s, &bin);
    let redirected = bin.join("mods/VIsta-redirect");
    fs::create_dir(&redirected).unwrap();
    fs::write(redirected.join("test.asi"), b"fixture").unwrap();
    fs::write(redirected.join("setup.cmd"), b"fixture").unwrap();
    receipt["stage"] = json!(redirected);
    fs::write(path, receipt.to_string()).unwrap();
    let result = s.packages().pop().unwrap();
    assert_eq!(result.status, Status::Downloaded);
    assert!(result.inspection.is_none());
}

#[cfg(unix)]
#[test]
fn linked_folders_are_skipped_and_cannot_replace_original_stage_directories() {
    use std::os::unix::fs::symlink;
    let (root, s, cat, _) = setup("mod.zip", zip(&[("mods/core.dll", b"fixture")]));
    let pkg = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    let stage = s.package_folder(&pkg.id, Folder::Staging).unwrap();
    let outside = root.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("install.cmd"), b"fixture").unwrap();
    fs::write(outside.join("core.dll"), b"fixture").unwrap();
    symlink(&outside, stage.join("added")).unwrap();
    let found = s.packages().pop().unwrap().inspection.unwrap();
    assert!(found.incomplete);
    assert!(found.installers.is_empty());
    fs::rename(stage.join("mods"), root.path().join("moved")).unwrap();
    symlink(&outside, stage.join("mods")).unwrap();
    assert_eq!(s.packages()[0].status, Status::Downloaded);
}

#[test]
fn manual_zip_limit_applies_to_download_and_import_before_transfer() {
    for (file, limit_mib) in [("art.ZIP", 512u64), ("setup.exe", 300), ("art.7z", 300)] {
        let (root, s, mut cat, http) = setup(file, vec![0]);
        let path = root.path().join(file);
        fs::write(&path, [0]).unwrap();
        let check = |cat: &Catalog| {
            [
                s.download_mod(cat, "source:test", "v2.0", &|_, _| {}),
                s.stage_local_release(cat, "source:test", "v2.0", &path),
            ]
        };
        let limit = limit_mib << 20;
        cat.mods[0].entry.versions[0].asset.size = limit + 1;
        for err in check(&cat) {
            assert!(matches!(err, Err(Error::DownloadTooLarge { limit_mib: n }) if n == limit_mib));
        }
        assert_eq!(http.requests.load(Ordering::Relaxed), 0);
        // At the exact boundary the transfer is allowed, but a shorter file
        // must still fail verification on both paths.
        cat.mods[0].entry.versions[0].asset.size = limit;
        for err in check(&cat) {
            assert!(
                matches!(err, Err(Error::SizeMismatch { expected, actual: 1 }) if expected == limit)
            );
        }
        assert_eq!(http.requests.load(Ordering::Relaxed), 1);
        assert!(s.packages().is_empty());
    }
}

#[test]
#[ignore = "requires VISTA_TEST_LOGOS_ZIP pointing to the original Real Car Logos v1.9 ZIP"]
fn real_car_logos_19_import_and_download_stage_after_approval() {
    const SHA: &str = "c7db05d9ad3d111928397b310de7b6101ffd0bba53e35da6434eeb014bafce2b";
    let file = std::path::PathBuf::from(std::env::var_os("VISTA_TEST_LOGOS_ZIP").unwrap());
    for local in [true, false] {
        // A temporary profile and an in-memory HTTP fixture. No network calls,
        // moving the original, or launching anything from the package.
        let (_root, s, cat, http) = setup("Vrais-Logos-Voitures-1.9.zip", fs::read(&file).unwrap());
        assert_eq!(cat.mods[0].entry.versions[0].asset.sha256, SHA);
        let saved = if local {
            s.stage_local_release(&cat, "source:test", "v2.0", &file)
        } else {
            s.download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        }
        .unwrap();
        assert_eq!(saved.status, Status::Downloaded);
        assert_eq!(saved.size, 328_522_826);
        assert_eq!(saved.digest, SHA);
        let review = saved.stage_review.unwrap();
        assert_eq!(review.largest_path, "Vrais-Logos-Voitures-1.9/logos.pak");
        assert_eq!(review.largest_bytes, 327_973_254);
        assert_eq!(review.large_count, 1);
        s.dismiss_large_stage(&saved.id, SHA);
        let s = Session::open_at(s.dirs.home.clone(), http.clone(), http.clone()).unwrap();
        assert_eq!(s.packages()[0].status, Status::Downloaded);
        assert_eq!(
            s.stage_download(&saved.id).unwrap().stage_review.unwrap(),
            review
        );
        let staged = s.confirm_large_stage(&saved.id, SHA).unwrap();
        assert!(staged.stage_error.is_none(), "{:?}", staged.stage_error);
        assert_eq!(staged.status, Status::Staged);
        assert_eq!(
            staged.inspection.unwrap().preferred.as_deref(),
            Some("Vrais-Logos-Voitures-1.9/Installer.bat")
        );
        let dir = s.package_folder(&saved.id, Folder::Staging).unwrap();
        assert_eq!(
            fs::metadata(dir.join(&review.largest_path)).unwrap().len(),
            review.largest_bytes
        );
        assert_eq!(http.requests.load(Ordering::Relaxed), usize::from(!local));
        println!(
            "Verified {} with {} bytes and one large file",
            if local {
                "import"
            } else {
                "simulated download"
            },
            saved.size
        );
    }
}

#[test]
fn large_stage_decisions_are_ephemeral_and_require_the_same_download() {
    // Use a short stored entry with a large declared size. That is sufficient
    // to exercise the prompt. On approval, extraction must reject the mismatch.
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer.start_file("art/textures.bin", options).unwrap();
    writer.write_all(&vec![0u8; 2 << 20]).unwrap();
    let mut bytes = writer.finish().unwrap().into_inner();
    let central = bytes.windows(4).position(|b| b == b"PK\x01\x02").unwrap();
    let reported = 256u32 << 20;
    for offset in [22, central + 24] {
        bytes[offset..offset + 4].copy_from_slice(&reported.to_le_bytes());
    }
    let (root, mut s, cat, http) = setup("large.zip", bytes);
    let package = s
        .download_mod(&cat, "source:test", "v2.0", &|_, _| {})
        .unwrap();
    let id = &package.id;
    let digest = &package.digest;
    assert_eq!(package.status, Status::Downloaded);
    assert!(package.stage_error.is_none());
    let review = package.stage_review.unwrap();
    assert_eq!(review.largest_path, "art/textures.bin");
    assert_eq!(review.total_bytes, u64::from(reported));
    assert!(s.packages()[0].stage_review.is_none());
    let stage = s.storage_path(Folder::Staging);
    assert_eq!(stage.read_dir().unwrap().count(), 0);
    s.dismiss_large_stage(id, digest);
    assert!(s.confirm_large_stage(id, digest).is_err());
    assert!(s.stage_download(id).unwrap().stage_review.is_some());
    assert!(s.confirm_large_stage(id, "wrong").is_err());
    assert!(s.stage_download(id).unwrap().stage_review.is_some());
    s.config.staging_dir = Some(root.path().join("another-stage"));
    assert!(s.confirm_large_stage(id, digest).is_err());
    s.config.staging_dir = None;
    assert!(s.stage_download(id).unwrap().stage_review.is_some());
    let result = s.confirm_large_stage(id, digest).unwrap();
    assert!(result.stage_error.is_some());
    assert!(result.stage_review.is_none());
    assert!(s.confirm_large_stage(id, digest).is_err());
    let retry = s.stage_download(id).unwrap();
    assert!(retry.stage_error.is_none());
    assert!(retry.stage_review.is_some());
    let mut changed = http.data.clone();
    changed[1024] ^= 1;
    fs::write(
        s.package_folder(id, Folder::Downloads)
            .unwrap()
            .join("large.zip"),
        changed,
    )
    .unwrap();
    assert!(matches!(
        s.confirm_large_stage(id, digest),
        Err(Error::HashMismatch { .. })
    ));
    assert!(s.confirm_large_stage(id, digest).is_err());
    assert_eq!(stage.read_dir().unwrap().count(), 0);
    assert_eq!(http.requests.load(Ordering::Relaxed), 1);
}

fn retention_releases(
    s: &Session,
    catalog: &mut Catalog,
    root: &Path,
) -> Vec<aviary_core::packages::PackageInfo> {
    let source = root.join("Test.asi");
    (1..=5)
        .rev() // A recently downloaded older version must not outrank newer releases.
        .map(|n| {
            let bytes = format!("Payload for release {n}");
            fs::write(&source, &bytes).unwrap();
            let tag = format!("v{n}.0");
            let release = &mut catalog.mods[0].entry.versions[0];
            release.version.clone_from(&tag);
            release.asset.url =
                format!("https://git.gtahub.st/seven/test/releases/download/{tag}/Test.asi");
            release.asset.sha256 = sha256_bytes(bytes.as_bytes());
            release.asset.size = bytes.len() as u64;
            s.stage_local_release(catalog, "source:test", &tag, &source)
                .unwrap()
        })
        .collect()
}

fn review_retention_install(
    s: &Session,
    tracker: &mut aviary_core::installation::Tracker,
    id: &str,
    runner: &Path,
    chosen: &aviary_core::packages::PackageInfo,
) -> aviary_core::installation::Confirmation {
    use aviary_core::installation::{Confirmation, Draft};
    let draft = Draft {
        name: chosen.name.clone(),
        project: chosen.project.clone(),
        version: Some(chosen.version.clone()),
        method: "manual".into(),
        installer: None,
        package_id: Some(chosen.id.clone()),
    };
    tracker
        .start(s, id, draft.clone(), Arc::new(|_| {}))
        .unwrap();
    let staged = s.package_folder(&chosen.id, Folder::Staging).unwrap();
    fs::copy(staged.join("Test.asi"), runner.join("mods/Test.asi")).unwrap();
    let review = tracker.finish(s, id).unwrap();
    Confirmation {
        id: review.record.unwrap().id,
        draft,
        paths: vec!["{mods}/Test.asi".into()],
        link: false,
    }
}

#[test]
fn retention_runs_only_after_save_and_protects_an_installed_older_release() {
    let (root, mut s, mut catalog, _) = setup("Test.asi", b"fixture".to_vec());
    let runner = root.path().join("runner");
    let id = game(&mut s, &runner);
    let packages = retention_releases(&s, &mut catalog, root.path());
    let chosen = &packages[4]; // v1.0
    let prunable = &packages[3]; // v2.0
    let old_download = s.package_folder(&prunable.id, Folder::Downloads).unwrap();
    let old_stage = s.package_folder(&prunable.id, Folder::Staging).unwrap();

    let mut tracker = aviary_core::installation::Tracker::default();
    let mut invalid = review_retention_install(&s, &mut tracker, &id, &runner, chosen);
    invalid.paths.clear();
    assert!(tracker.save_with_retention(&s, &id, invalid, None).is_err());
    assert!(old_download.is_dir() && old_stage.is_dir());
    tracker.cancel(&id).unwrap();
    assert!(old_download.is_dir() && old_stage.is_dir());

    fs::remove_file(runner.join("mods/Test.asi")).unwrap();
    let valid = review_retention_install(&s, &mut tracker, &id, &runner, chosen);
    let saved = tracker.save_with_retention(&s, &id, valid, None).unwrap();
    assert_eq!(saved.record.version.as_deref(), Some("v1.0"));
    assert_eq!(saved.retention.warnings, Vec::<String>::new());
    assert_eq!(saved.retention.removed_versions, vec!["v2.0"]);
    assert_eq!(saved.retention.reclaimed_bytes, prunable.size * 2);
    assert!(!old_download.exists() && !old_stage.exists());
    assert_eq!(
        s.packages()
            .into_iter()
            .map(|p| p.version)
            .collect::<std::collections::BTreeSet<_>>(),
        ["v1.0", "v3.0", "v4.0", "v5.0"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
    );
    assert!(root.path().join("Test.asi").is_file());
}

#[test]
fn retention_preserves_changed_and_unknown_files_and_honors_unlimited() {
    let (root, mut s, mut catalog, _) = setup("Test.asi", b"fixture".to_vec());
    let runner = root.path().join("runner");
    let id = game(&mut s, &runner);
    let packages = retention_releases(&s, &mut catalog, root.path());
    let old_stage = s.package_folder(&packages[4].id, Folder::Staging).unwrap();
    let extra = old_stage.join("player-notes.txt");
    fs::write(&extra, b"Player data").unwrap();
    let edited_stage = s.package_folder(&packages[3].id, Folder::Staging).unwrap();
    let edited_payload = edited_stage.join("Test.asi");
    let length = fs::metadata(&edited_payload).unwrap().len() as usize;
    fs::write(&edited_payload, vec![b'x'; length]).unwrap();

    s.config.release_retention = 0;
    let mut tracker = aviary_core::installation::Tracker::default();
    let valid = review_retention_install(&s, &mut tracker, &id, &runner, &packages[1]);
    let saved = tracker.save_with_retention(&s, &id, valid, None).unwrap();
    assert_eq!(saved.retention.reclaimed_bytes, 0);
    assert!(saved.retention.warnings.is_empty());
    assert_eq!(s.packages().len(), 5);

    s.config.release_retention = 3;
    let valid = review_retention_install(&s, &mut tracker, &id, &runner, &packages[0]);
    let saved = tracker.save_with_retention(&s, &id, valid, None).unwrap();
    assert_eq!(saved.record.version.as_deref(), Some("v5.0"));
    assert_eq!(saved.retention.warnings.len(), 2, "{:?}", saved.retention);
    assert_eq!(saved.retention.reclaimed_bytes, 0);
    assert_eq!(fs::read(extra).unwrap(), b"Player data");
    assert_eq!(fs::read(edited_payload).unwrap(), vec![b'x'; length]);
    assert_eq!(s.packages().len(), 5);
}

#[test]
fn retention_protects_a_release_detected_in_another_runner() {
    let (root, mut s, mut catalog, _) = setup("Test.asi", b"fixture".to_vec());
    let runner = root.path().join("runner");
    let id = game(&mut s, &runner);
    let other = root.path().join("other");
    game(&mut s, &other);
    let packages = retention_releases(&s, &mut catalog, root.path());
    let installed_in_other = &packages[4];
    let staged = s
        .package_folder(&installed_in_other.id, Folder::Staging)
        .unwrap();
    fs::copy(staged.join("Test.asi"), other.join("mods/Test.asi")).unwrap();

    let mut tracker = aviary_core::installation::Tracker::default();
    let review = review_retention_install(&s, &mut tracker, &id, &runner, &packages[0]);
    let saved = tracker.save_with_retention(&s, &id, review, None).unwrap();
    assert_eq!(saved.retention.removed_versions, vec!["v2.0"]);
    assert!(saved.retention.warnings.is_empty());
    assert!(staged.join("Test.asi").is_file());
    assert_eq!(
        fs::read(other.join("mods/Test.asi")).unwrap(),
        b"Payload for release 1"
    );
}

#[test]
fn clear_project_packages_removes_all_verified_versions_and_preserves_local_files() {
    let (root, mut s, mut catalog, _) = setup("Test.asi", b"fixture".to_vec());
    let runner = root.path().join("runner");
    game(&mut s, &runner);
    let installed = runner.join("mods/Test.asi");
    fs::create_dir_all(installed.parent().unwrap()).unwrap();
    fs::write(&installed, b"installed").unwrap();
    let packages = retention_releases(&s, &mut catalog, root.path());
    let stage = s.package_folder(&packages[0].id, Folder::Staging).unwrap();
    fs::write(stage.join("notes.txt"), b"player data").unwrap();
    let result = s.clear_project_packages(&packages[0].id).unwrap();
    assert_eq!(result.removed_versions.len(), 4);
    assert_eq!(result.warnings.len(), 1);
    assert_eq!(s.packages().len(), 1);
    assert_eq!(fs::read(stage.join("notes.txt")).unwrap(), b"player data");
    assert_eq!(fs::read(installed).unwrap(), b"installed");
}

#[test]
fn remove_project_checks_other_games_and_preserves_sources_until_cleanup_succeeds() {
    let (root, mut s, mut catalog, _) = setup("Test.asi", b"fixture".to_vec());
    let first = game(&mut s, &root.path().join("first"));
    let second = root.path().join("second");
    game(&mut s, &second);
    s.config.active = Some(first);
    let source =
        aviary_core::catalog::source_from_url(&catalog.mods[0].entry.homepage, None).unwrap();
    let other =
        aviary_core::catalog::source_from_url("https://github.com/example/other", None).unwrap();
    s.config.sources = vec![source.clone(), other.clone()];
    let packages = retention_releases(&s, &mut catalog, root.path());
    let id = &packages[0].id;
    let stage = s.package_folder(id, Folder::Staging).unwrap();
    let installed = second.join("mods/Test.asi");
    fs::copy(stage.join("Test.asi"), &installed).unwrap();
    let error = s
        .remove_uninstalled_project(&catalog, Some(&source.id), Some(id))
        .unwrap_err();
    assert!(
        error.to_string().contains("installation evidence"),
        "{error}"
    );
    assert_eq!(s.packages().len(), 5);
    assert!(s.config.sources.contains(&source));

    fs::remove_file(installed).unwrap();
    let notes = stage.join("notes.txt");
    fs::write(&notes, "keep me").unwrap();
    let partial = s
        .remove_uninstalled_project(&catalog, Some(&source.id), Some(id))
        .unwrap();
    assert_eq!(partial.warnings.len(), 1);
    assert!(s.config.sources.contains(&source));
    assert_eq!(fs::read_to_string(&notes).unwrap(), "keep me");

    fs::remove_file(notes).unwrap();
    let removed = s
        .remove_uninstalled_project(&catalog, Some(&source.id), Some(id))
        .unwrap();
    assert!(removed.warnings.is_empty());
    assert!(s.packages().is_empty());
    assert!(!stage.exists());
    assert_eq!(s.config.sources, vec![other]);
}
