//! Installation tracking from the same public API as the desktop commands.
//! Only test code writes the synthetic installer's files. Nothing is executed.
use aviary_core::{
    Result,
    catalog::{Catalog, CatalogMod, Trust},
    config::{Install, Origin},
    crypto::{sha256_bytes, sha256_file},
    engine::ProcessProbe,
    installation::{Confirmation, Draft, Record, StartStep, Tracker, TrackingFolder, report},
    manage::{Method, ModLink},
    net::{Fetched, Http, Progress},
    session::Session,
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

const PROJECT: &str = "https://github.com/fixture/demo";
const OTHER: &str = "https://git.gtahub.st/fixture/another";
const DLL: &str = "{mods}/demo.dll";
const ASI: &str = "{exe}/plugins/helper.asi";

struct Offline;
impl Http for Offline {
    fn get(&self, _: &str, _: &[(&str, &str)], _: Option<&str>) -> Result<Fetched> {
        panic!("installation tracking attempted a network request")
    }
    fn download(&self, _: &str, _: &[(&str, &str)], _: &Path, _: u64, _: Progress) -> Result<()> {
        panic!("installation tracking attempted a download")
    }
}
impl ProcessProbe for Offline {
    fn running(&self, _: &[String]) -> Vec<String> {
        vec![]
    }
}

fn open(home: &Path) -> Session {
    Session::open_at(home.to_path_buf(), Arc::new(Offline), Arc::new(Offline)).unwrap()
}

fn game(s: &mut Session, folder: &Path) -> String {
    let exe = folder.join("vodka.exe");
    fs::create_dir_all(folder.join("mods")).unwrap();
    fs::create_dir_all(folder.join("plugins")).unwrap();
    fs::write(&exe, b"fixture runner").unwrap();
    s.config.upsert_install(Install {
        id: Install::id_for(&exe),
        exe,
        label: "Fixture".into(),
        build_id: "vodka".into(),
        origin: Origin::Manual,
        mods_dir: Some(folder.join("mods")),
        version: None,
    })
}

fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Option<String>> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .map(|e| {
            let e = e.unwrap();
            let hash = e
                .file_type()
                .is_file()
                .then(|| sha256_file(e.path()).unwrap());
            (e.into_path(), hash)
        })
        .collect()
}

struct World {
    s: Session,
    bin: PathBuf,
    id: String,
    tracker: Tracker,
}

// The ownership check and Americas Launcher detection also consult local
// app data. Isolate those paths without changing a multithreaded process's env.
fn isolated(test: impl FnOnce(&mut World)) {
    let tmp = tempfile::tempdir().unwrap();
    if std::env::var_os("GTAVISTA_TRACKER_TEST_CHILD").is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap(), "--quiet"])
            .env("GTAVISTA_TRACKER_TEST_CHILD", "1")
            .env("GTAVISTA_LOCALAPPDATA", tmp.path())
            .env("GTAVISTA_HOME", tmp.path().join("GTAVista"))
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&status.stdout);
        assert!(
            status.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&status.stderr),
        );
        return;
    }
    let bin = tmp.path().join("game/target/release");
    let mut s = open(&tmp.path().join("profile"));
    let id = game(&mut s, &bin);
    s.save().unwrap();
    test(&mut World {
        s,
        bin,
        id,
        tracker: Tracker::default(),
    });
}

fn draft(version: &str) -> Draft {
    Draft {
        name: "Demo".into(),
        project: Some(PROJECT.into()),
        version: Some(version.into()),
        method: "bat".into(),
        installer: Some("install.bat".into()),
        ..Default::default()
    }
}

fn confirm(record: &Record, paths: &[&str], link: bool) -> Confirmation {
    Confirmation {
        id: record.id.clone(),
        draft: Draft {
            name: record.name.clone(),
            project: record.project.clone(),
            version: record.version.clone(),
            method: record.method.clone(),
            installer: record.installer.clone(),
            package_id: record.package_id.clone(),
        },
        paths: paths.iter().map(|s| s.to_string()).collect(),
        link,
    }
}

impl World {
    fn start(&mut self, version: &str) -> Record {
        let state = self
            .tracker
            .start(&self.s, &self.id, draft(version), Arc::new(|_| {}))
            .unwrap();
        assert_eq!(state.phase, "watching");
        state.record.unwrap()
    }

    fn finish(&mut self) -> Record {
        let state = self.tracker.finish(&self.s, &self.id).unwrap();
        assert_eq!(state.phase, "review");
        state.record.unwrap()
    }

    fn save(&mut self, choice: Confirmation) -> Result<Record> {
        self.tracker.save(&self.s, &self.id, choice)
    }

    fn sidecar(&self, name: &str) -> PathBuf {
        self.s
            .dirs
            .home
            .join(name)
            .join(format!("{}.json", self.id))
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        fs::write(self.bin.join(path), bytes).unwrap()
    }

    fn history(&self) -> Vec<Record> {
        report(&self.s, &self.id).unwrap().history
    }

    fn review(&mut self, id: &str) -> Record {
        self.tracker
            .review(&self.s, &self.id, id)
            .unwrap()
            .record
            .unwrap()
    }

    fn linked_files(&self, version: &str) -> Vec<String> {
        let cat = self.catalog();
        let items = self
            .s
            .manage_scan(self.s.target(&cat.builds, None).unwrap(), &cat)
            .unwrap();
        let mut files = vec![];
        for item in items {
            if let Some(link) = item.project_link {
                assert_eq!(link.url, PROJECT);
                assert_eq!(link.version.as_deref(), Some(version));
                assert!(matches!(link.method, Method::Bat));
                files.push(item.path);
            }
        }
        files.sort();
        files
    }

    fn catalog(&self) -> Catalog {
        Catalog {
            builds: self.s.builds_offline(),
            mods: vec![],
            generated: None,
            problems: vec![],
            offline: true,
        }
    }
}

#[test]
fn cancel_at_either_stage_never_writes_or_claims_a_file() {
    isolated(|w| {
        let profile = snapshot(&w.s.dirs.home);
        let started = w.start("v1");
        assert!(w.tracker.idle().is_err());
        assert!(
            w.tracker
                .start(&w.s, &w.id, draft("v2"), Arc::new(|_| {}))
                .is_err()
        );
        assert!(w.save(confirm(&started, &[DLL], true)).is_err());
        assert!(w.tracker.cancel("different-game").is_err());
        w.write("mods/demo.dll", b"first");
        assert_eq!(w.tracker.cancel(&w.id).unwrap().phase, "idle");
        assert!(w.tracker.finish(&w.s, &w.id).is_err());
        w.start("v2");
        w.write("mods/demo.dll", b"second");
        let game = snapshot(&w.bin);
        let review = w.finish();
        assert_eq!(review.files.len(), 1);
        assert_eq!(review.files[0].change, "modified");
        assert!(!review.files[0].selected);
        assert!(w.tracker.finish(&w.s, &w.id).is_err());
        w.tracker.cancel(&w.id).unwrap();
        assert!(w.save(confirm(&review, &[DLL], true)).is_err());
        assert!(w.history().is_empty());
        assert_eq!(snapshot(&w.s.dirs.home), profile);
        assert_eq!(snapshot(&w.bin), game);
    });
}

#[test]
fn confirmation_is_explicit_and_history_stays_with_the_game_after_reopen() {
    isolated(|w| {
        let other = game(&mut w.s, &w.bin.with_file_name("another"));
        w.s.save().unwrap();
        let profile = snapshot(&w.s.dirs.home);
        w.start("v1");
        w.write("mods/demo.dll", b"first");
        w.write("plugins/helper.asi", b"helper");
        w.write("mods/unrelated.ini", b"other");
        let game = snapshot(&w.bin);
        let review = w.finish();
        assert_eq!(review.files.len(), 3);
        assert!(review.started_at.is_some() && review.installed_at.is_some());
        assert!(review.recorded_at.is_none());
        assert_eq!(review.confidence, "detected");
        assert_eq!(snapshot(&w.s.dirs.home), profile);
        assert!(w.save(confirm(&review, &[], false)).is_err());
        assert!(
            w.save(confirm(&review, &[DLL, "{mods}/../outside.dll"], false))
                .is_err()
        );
        let mut wrong = confirm(&review, &[DLL], true);
        wrong.id = "old-review".into();
        assert!(w.save(wrong).is_err());
        w.s.config.active = Some(other.clone());
        assert!(w.save(confirm(&review, &[DLL], true)).is_err());
        assert!(report(&w.s, &w.id).is_err());
        assert!(report(&w.s, &other).unwrap().history.is_empty());
        w.s.config.active = Some(w.id.clone());
        assert_eq!(snapshot(&w.s.dirs.home), profile);
        let saved = w.save(confirm(&review, &[DLL, ASI], false)).unwrap();
        assert!(saved.recorded_at.is_some());
        assert_eq!(saved.confidence, "manual");
        assert_eq!(saved.files.len(), 2);
        assert!(saved.files.iter().all(|f| f.selected));
        assert!(!w.sidecar("matches").exists());
        w.s = open(&w.s.dirs.home);
        assert_eq!(w.history(), vec![saved.clone()]);
        w.s.config.active = Some(other.clone());
        assert!(report(&w.s, &other).unwrap().history.is_empty());
        w.s.config.active = Some(w.id.clone());
        assert_eq!(snapshot(&w.bin), game);
        fs::remove_file(w.bin.join("plugins/helper.asi")).unwrap();
        assert_eq!(w.history()[0].current, "partial");
        assert!(w.tracker.review(&w.s, &w.id, &saved.id).is_err());
        w.write("mods/demo.dll", b"updated");
        assert_eq!(w.history()[0].current, "changed");
        fs::remove_file(w.bin.join("mods/demo.dll")).unwrap();
        assert_eq!(w.history()[0].current, "missing");
    });
}

#[test]
fn selected_bytes_moves_and_disappeared_files_are_rechecked_before_save() {
    isolated(|w| {
        w.write("mods/old.asi", b"moved");
        w.write("mods/remove.dll", b"removed");
        let profile = snapshot(&w.s.dirs.home);
        w.start("v1");
        fs::rename(w.bin.join("mods/old.asi"), w.bin.join("plugins/helper.asi")).unwrap();
        fs::remove_file(w.bin.join("mods/remove.dll")).unwrap();
        w.write("mods/demo.dll", b"first");
        let review = w.finish();
        let moved = review.files.iter().find(|f| f.path == ASI).unwrap();
        assert_eq!(moved.change, "moved");
        assert!(!moved.linkable);
        w.write("mods/demo.dll", b"replaced");
        w.write("mods/remove.dll", b"returned");
        w.write("mods/old.asi", b"restored");
        for name in [DLL, ASI, "{mods}/remove.dll"] {
            assert!(w.save(confirm(&review, &[name], false)).is_err());
            assert_eq!(w.tracker.state(&w.id).unwrap().phase, "review");
        }
        assert_eq!(snapshot(&w.s.dirs.home), profile);
    });
}

#[test]
fn corrections_supersede_without_erasing_the_original_or_detaching_other_members() {
    isolated(|w| {
        w.start("v1");
        w.write("mods/demo.dll", b"first");
        w.write("plugins/helper.asi", b"helper");
        w.write("mods/UiKit.dll", b"common");
        let game = snapshot(&w.bin);
        let review = w.finish();
        let shared = review
            .files
            .iter()
            .find(|f| f.path.ends_with("UiKit.dll"))
            .unwrap();
        assert!(shared.shared && !shared.linkable && !shared.selected);
        let original = w
            .save(confirm(&review, &[DLL, ASI, &shared.path], true))
            .unwrap();
        assert_eq!(w.linked_files("v1"), [ASI, DLL]);
        let review = w.review(&original.id);
        let mut correction = confirm(&review, &[DLL, ASI, &shared.path], true);
        correction.draft.project = Some(OTHER.into());
        assert!(w.save(correction).is_err());
        let mut correction = confirm(&review, &[DLL, ASI, &shared.path], true);
        correction.draft.version = Some("v2".into());
        let corrected = w.save(correction).unwrap();
        assert_ne!(corrected.id, original.id);
        assert_eq!(corrected.previous_version, original.version);
        assert_eq!(corrected.installed_at, original.installed_at);
        assert_eq!(w.linked_files("v2"), [ASI, DLL]);
        let history = w.history();
        assert_eq!(history.len(), 2);
        assert_eq!(history[1].id, original.id);
        assert_eq!(history[1].current, "superseded");
        assert!(w.tracker.review(&w.s, &w.id, &original.id).is_err());

        // Correcting back to the original value must become the latest entry.
        let review = w.review(&corrected.id);
        let mut correction = confirm(&review, &[DLL, ASI, &shared.path], true);
        correction.draft.version = Some("v1".into());
        w.save(correction).unwrap();
        assert_eq!(w.history()[0].version.as_deref(), Some("v1"));
        assert_eq!(w.linked_files("v1"), [ASI, DLL]);
        assert_eq!(snapshot(&w.bin), game);
    });
}

#[test]
fn partial_upgrade_does_not_drop_unchanged_members_of_an_existing_group() {
    isolated(|w| {
        w.start("v1");
        w.write("mods/demo.dll", b"first");
        w.write("plugins/helper.asi", b"helper");
        let review = w.finish();
        w.save(confirm(&review, &[DLL, ASI], true)).unwrap();
        assert_eq!(w.linked_files("v1"), [ASI, DLL]);
        let updating = w.start("v2");
        assert_eq!(updating.previous_version.as_deref(), Some("v1"));
        w.write("mods/demo.dll", b"updated");
        let review = w.finish();
        assert_eq!(review.files.len(), 1);
        let game = snapshot(&w.bin);
        w.save(confirm(&review, &[DLL], true)).unwrap();
        w.s = open(&w.s.dirs.home);
        assert_eq!(w.linked_files("v2"), [ASI, DLL]);
        assert_eq!(snapshot(&w.bin), game);

        // Unchecked changes to another member cannot be silently inherited.
        let history = fs::read(w.sidecar("installation-history")).unwrap();
        let links = fs::read(w.sidecar("matches")).unwrap();
        w.start("v3");
        w.write("mods/demo.dll", b"third");
        w.write("plugins/helper.asi", b"unreviewed replacement");
        let review = w.finish();
        assert!(w.save(confirm(&review, &[DLL], true)).is_err());
        assert_eq!(fs::read(w.sidecar("matches")).unwrap(), links);
        assert_eq!(
            fs::read(w.sidecar("installation-history")).unwrap(),
            history
        );
        w.save(confirm(&review, &[DLL, ASI], true)).unwrap();
        assert_eq!(w.linked_files("v3"), [ASI, DLL]);
    });
}

#[test]
fn a_preexisting_link_is_protected_when_an_installer_replaces_an_unrelated_file() {
    isolated(|w| {
        w.write("plugins/helper.asi", b"prior");
        w.s.save_match(
            &w.id,
            ASI,
            &sha256_bytes(b"prior"),
            Some(ModLink {
                url: OTHER.into(),
                installer_url: None,
                method: Method::Exe,
                version: Some("v4".into()),
            }),
        )
        .unwrap();
        let profile = snapshot(&w.s.dirs.home);
        w.start("v1");
        w.write("mods/demo.dll", b"first");
        w.write("plugins/helper.asi", b"collateral change");
        let review = w.finish();
        let other = review.files.iter().find(|f| f.path == ASI).unwrap();
        assert!(other.shared && !other.selected && !other.linkable);
        assert!(!review.warnings.is_empty());
        assert_eq!(snapshot(&w.s.dirs.home), profile);
        w.save(confirm(&review, &[DLL], true)).unwrap();
        assert_eq!(w.linked_files("v1"), [DLL]);
        w.write("plugins/helper.asi", b"prior");
        let cat = w.catalog();
        let rows =
            w.s.manage_scan(w.s.target(&cat.builds, None).unwrap(), &cat)
                .unwrap();
        let old = rows.iter().find(|r| r.path == ASI).unwrap();
        let link = old.link.as_ref().unwrap();
        assert_eq!(link.url, OTHER);
        assert_eq!(link.version.as_deref(), Some("v4"));
    });
}

#[test]
fn competing_link_saved_during_review_survives_a_failed_confirmation() {
    isolated(|w| {
        let data = b"first";
        w.start("v1");
        w.write("mods/demo.dll", data);
        let review = w.finish();
        assert!(review.files[0].linkable);
        w.s.save_match(
            &w.id,
            DLL,
            &sha256_bytes(data),
            Some(ModLink {
                url: OTHER.into(),
                installer_url: None,
                method: Method::Exe,
                version: Some("v4".into()),
            }),
        )
        .unwrap();
        let links = fs::read(w.sidecar("matches")).unwrap();
        assert!(w.save(confirm(&review, &[DLL], true)).is_err());
        assert_eq!(w.tracker.state(&w.id).unwrap().phase, "review");
        assert_eq!(fs::read(w.sidecar("matches")).unwrap(), links);
        assert!(w.history().is_empty());
        assert!(!w.sidecar("installation-history").exists());
    });
}

// Exercise the actual staging and receipt writers with an offline archive.
fn stage(w: &World, version: &str) -> String {
    stage_with_payload(w, version, "fixture payload")
}

fn stage_with_payload(w: &World, version: &str, payload: &str) -> String {
    use std::io::Write;
    let file = w.s.dirs.home.with_file_name("demo.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&file).unwrap());
    for (name, data) in [
        ("mods/demo.dll", payload),
        ("install.bat", "inert installer text"),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    drop(zip.finish().unwrap());
    let mut catalog = w.catalog();
    catalog.mods.push(CatalogMod {
        key: "demo".into(),
        source_id: "fixture".into(),
        source_name: "Fixture".into(),
        trust: Trust::Unverified,
        entry: serde_json::from_value(serde_json::json!({
            "schema": 1, "id": "demo", "name": "Demo", "author": "Fixture",
            "homepage": PROJECT, "summary": {"en":"Fixture"},
            "versions": [{
                "version": version, "install": [],
                "asset": {
                    "url": format!("{PROJECT}/releases/download/{version}/demo.zip"),
                    "sha256": sha256_file(&file).unwrap(), "size": file.metadata().unwrap().len(),
                }
            }]
        }))
        .unwrap(),
        fit: Default::default(),
    });
    let package =
        w.s.stage_local_release(&catalog, "demo", version, &file)
            .unwrap();
    assert!(package.inspection.is_some());
    package.id
}

#[test]
fn reinstalling_the_same_receipt_after_an_upgrade_creates_a_new_current_entry() {
    isolated(|w| {
        // Stage exactly two receipts. The third install restores the original
        // bytes, so its finding has no distinguishing installer timestamp.
        stage_with_payload(w, "v1", "release one");
        stage_with_payload(w, "v2", "release two");
        let mut ids = vec![];
        for (version, payload) in [
            ("v1", "release one"),
            ("v2", "release two"),
            ("v1", "release one"),
        ] {
            w.write("mods/demo.dll", payload.as_bytes());
            let result = report(&w.s, &w.id).unwrap();
            assert_eq!(result.findings.len(), 1, "expected {version} after {ids:?}");
            let hit = &result.findings[0];
            assert_eq!(hit.version.as_deref(), Some(version));
            assert_eq!(hit.confidence, "verified");
            let review = w.review(&hit.id);
            let saved = w.save(confirm(&review, &[DLL], false)).unwrap();
            assert!(!ids.contains(&saved.id));
            ids.push(saved.id);
            assert!(report(&w.s, &w.id).unwrap().findings.is_empty());
        }
        let reopened = open(&w.s.dirs.home);
        let history = report(&reopened, &w.id).unwrap().history;
        assert_eq!(history.len(), 3);
        for (record, id) in history.iter().zip(ids.iter().rev()) {
            assert_eq!(&record.id, id);
        }
        assert_eq!(history[0].version.as_deref(), Some("v1"));
        assert_eq!(history[0].previous_version.as_deref(), Some("v2"));
        assert_eq!(history[0].files, history[2].files);
        assert_eq!(history[0].current, "current");
        assert!(history[1..].iter().all(|r| r.current == "superseded"));
    });
}

#[test]
fn receipt_discovery_is_read_only_undated_and_ambiguous_releases_are_excluded() {
    isolated(|w| {
        stage(w, "v2.0");
        w.write("mods/demo.dll", b"fixture payload");
        w.write("mods/different.dll", b"fixture payload");
        let game = snapshot(&w.bin);
        let profile = snapshot(&w.s.dirs.home);
        let result = report(&w.s, &w.id).unwrap();
        assert_eq!(result.findings.len(), 1);
        let hit = &result.findings[0];
        assert_eq!(hit.confidence, "verified");
        assert_eq!(hit.project.as_deref(), Some(PROJECT));
        assert_eq!(hit.version.as_deref(), Some("v2.0"));
        assert!(hit.installed_at.is_none() && hit.recorded_at.is_none());
        assert_eq!(hit.files.len(), 1);
        assert_eq!(hit.files[0].path, DLL);
        assert!(hit.files[0].selected);
        assert_eq!(w.review(&hit.id).id, hit.id);
        w.tracker.cancel(&w.id).unwrap();
        assert_eq!(snapshot(&w.s.dirs.home), profile);
        assert_eq!(snapshot(&w.bin), game);
        stage(w, "v3.0");
        assert!(report(&w.s, &w.id).unwrap().findings.is_empty());
        assert!(w.tracker.review(&w.s, &w.id, &hit.id).is_err());
        assert!(w.history().is_empty());
    });
}

#[test]
fn saving_a_discovered_install_preserves_bad_history_and_never_invents_an_install_date() {
    isolated(|w| {
        stage(w, "v2.0");
        w.write("mods/demo.dll", b"fixture payload");
        let game = snapshot(&w.bin);
        let file = w.sidecar("installation-history");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        for bytes in [
            "{invalid",
            r#"{"schema":1,"install_id":"other","records":[]}"#,
        ] {
            fs::write(&file, bytes).unwrap();
            let profile = snapshot(&w.s.dirs.home);
            let result = report(&w.s, &w.id).unwrap();
            assert!(!result.warnings.is_empty());
            assert!(result.history.is_empty());
            let review = w.review(&result.findings[0].id);
            assert!(w.save(confirm(&review, &[DLL], true)).is_err());
            w.tracker.cancel(&w.id).unwrap();
            assert_eq!(snapshot(&w.s.dirs.home), profile);
        }
        fs::rename(&file, file.with_extension("preserved")).unwrap();
        let result = report(&w.s, &w.id).unwrap();
        let review = w.review(&result.findings[0].id);
        let saved = w.save(confirm(&review, &[DLL], true)).unwrap();
        assert!(saved.started_at.is_none() && saved.installed_at.is_none());
        assert!(saved.recorded_at.is_some());
        assert_eq!(saved.confidence, "verified");
        assert_eq!(saved.method, "unknown");
        let reopened = open(&w.s.dirs.home);
        let result = report(&reopened, &w.id).unwrap();
        assert_eq!(result.history, vec![saved]);
        assert!(result.findings.is_empty());
        assert_eq!(snapshot(&w.bin), game);
    });
}

#[test]
fn tracking_opens_only_existing_session_folders_after_the_first_snapshot() {
    isolated(|w| {
        let package = stage(w, "v2.0");
        let root =
            w.s.package_folder(&package, aviary_core::packages::Folder::Staging)
                .unwrap();
        fs::create_dir_all(root.join("Release/content")).unwrap();
        fs::write(root.join("Release/content/Thing.dll"), b"example payload").unwrap();
        let mut setup = draft("v2.0");
        setup.package_id = Some(package);
        setup.installer = Some("install.bat".into());
        let steps = std::cell::RefCell::new(vec![]);
        let (started, inspection) = w
            .tracker
            .start_with_progress(&w.s, &w.id, setup, Arc::new(|_| {}), |step| {
                steps.borrow_mut().push(step);
            })
            .unwrap();
        assert!(matches!(
            steps.into_inner().as_slice(),
            [
                StartStep::Validating,
                StartStep::Snapshot,
                StartStep::Watching
            ]
        ));
        assert!(
            inspection
                .unwrap()
                .installers
                .iter()
                .any(|p| p == "install.bat")
        );
        assert_eq!(started.phase, "watching");
        let id = started.record.unwrap().id;
        let folder = |target| w.tracker.ready_folder(&w.s, &w.id, &id, target);
        assert_eq!(folder(TrackingFolder::Runner).unwrap(), w.bin);
        assert_eq!(folder(TrackingFolder::Mods).unwrap(), w.bin.join("mods"));
        assert_eq!(
            folder(TrackingFolder::Stage("Release/content".into())).unwrap(),
            root.join("Release/content")
        );
        assert!(folder(TrackingFolder::Scripts).is_err());
        assert!(folder(TrackingFolder::Stage("../other".into())).is_err());
        assert!(folder(TrackingFolder::Stage("install.bat".into())).is_err());
        assert!(
            w.tracker
                .ready_folder(&w.s, &w.id, "old", TrackingFolder::Runner)
                .is_err()
        );
        assert_eq!(w.tracker.state(&w.id).unwrap().phase, "watching");
        fs::create_dir_all(w.bin.join("scripts")).unwrap();
        assert!(folder(TrackingFolder::Scripts).is_ok());
        w.tracker.cancel(&w.id).unwrap();
        assert!(
            w.tracker
                .ready_folder(&w.s, &w.id, &id, TrackingFolder::Runner)
                .is_err()
        );
    });
}

#[test]
fn package_tracking_verifies_installer_and_payload_before_selecting_any_file() {
    isolated(|w| {
        let package = stage(w, "v2.0");
        let profile = snapshot(&w.s.dirs.home);
        let mut setup = draft("v1");
        setup.package_id = Some(package.clone());
        setup.installer = Some("other.bat".into());
        assert!(
            w.tracker
                .start(&w.s, &w.id, setup.clone(), Arc::new(|_| {}))
                .is_err()
        );
        setup.installer = Some("install.bat".into());
        w.tracker
            .start(&w.s, &w.id, setup, Arc::new(|_| {}))
            .unwrap();
        w.write("mods/demo.dll", b"fixture payload");
        w.write("plugins/helper.asi", b"unrelated");
        let game = snapshot(&w.bin);
        let review = w.finish();
        assert_eq!(review.confidence, "verified");
        assert_eq!(review.version.as_deref(), Some("v2.0"));
        assert_eq!(review.package_id, Some(package));
        let selected: Vec<_> = review
            .files
            .iter()
            .filter(|f| f.selected)
            .map(|f| f.path.as_str())
            .collect();
        assert_eq!(selected, [DLL]);
        assert_eq!(snapshot(&w.s.dirs.home), profile);
        let saved = w.save(confirm(&review, &selected, true)).unwrap();
        assert_eq!(saved.confidence, "verified");
        assert_eq!(w.linked_files("v2.0"), [DLL]);
        assert_eq!(w.history(), vec![saved]);
        assert!(report(&w.s, &w.id).unwrap().findings.is_empty());
        assert_eq!(snapshot(&w.bin), game);
    });
}

#[test]
fn a_wardrobe_companion_alone_cannot_verify_the_project_or_claim_uikit() {
    isolated(|w| {
        w.write("plugins/WardrobeStudio.asi", b"primary");
        w.write("plugins/0-WardrobeStudioRow.asi", b"row");
        w.write("mods/UiKit.dll", b"shared");
        let setup = serde_json::json!({
            "setup": "ws-setup 10.3 (pack round 21 recipe, 1.0.8)",
            "time": "2026-12-20T20:08:46",
            "plugin": {
                "../plugins/WardrobeStudio.asi": sha256_bytes(b"primary"),
                "UiKit.dll": sha256_bytes(b"shared")
            },
            "installed": {
                "<mods>/../plugins/0-WardrobeStudioRow.asi": sha256_bytes(b"row")
            }
        });
        w.write(
            "mods/WardrobeStudio-setup-state.json",
            &serde_json::to_vec(&setup).unwrap(),
        );
        let initial = report(&w.s, &w.id).unwrap();
        let found = initial
            .findings
            .iter()
            .find(|r| r.name == "Wardrobe Studio")
            .unwrap();
        assert_eq!(found.confidence, "verified");
        let review = w.review(&found.id);
        let shared = review
            .files
            .iter()
            .find(|f| f.path.ends_with("UiKit.dll"))
            .unwrap();
        assert!(shared.shared && !shared.linkable);
        let saved = w
            .save(confirm(
                &review,
                &["{exe}/plugins/0-WardrobeStudioRow.asi"],
                false,
            ))
            .unwrap();
        assert_eq!(saved.confidence, "manual");
        assert_eq!(saved.files.len(), 1);
        assert!(!w.sidecar("matches").exists());
    });
}

#[test]
fn pr31_game_reviews_are_reversible_stale_safe_and_read_only() {
    use aviary_core::installation::review::{Request, ReviewDecision, save};
    isolated(|w| {
        w.write("mods/demo.dll", b"original");
        let original = snapshot(&w.bin);
        let fp = aviary_core::locations::current(&w.s, &w.id)
            .unwrap()
            .fingerprint;
        let make = |revision, action: &str| Request {
            revision,
            fingerprint: fp.clone(),
            catalog_key: None,
            latest: None,
            decision: ReviewDecision {
                action: action.into(),
                project: PROJECT.into(),
                issue: "version".into(),
                stamp: "files".into(),
                version: Some("1.2".into()),
                files: BTreeMap::from([(DLL.into(), Some(sha256_bytes(b"original")))]),
                ..Default::default()
            },
        };
        let cat = w.catalog();
        assert!(save(&w.s, &w.id, &cat, make(0, "confirm")).is_err());
        save(&w.s, &w.id, &cat, make(0, "version")).unwrap();
        assert!(save(&w.s, &w.id, &cat, make(0, "revoke")).is_err());
        let reopened = open(&w.s.dirs.home);
        assert_eq!(report(&reopened, &w.id).unwrap().reviews.revision, 1);
        save(&w.s, &w.id, &cat, make(1, "modified")).unwrap();
        save(&w.s, &w.id, &cat, make(2, "revoke")).unwrap();
        let history = report(&w.s, &w.id).unwrap().reviews;
        assert_eq!(history.decisions.len(), 3);
        assert_eq!(history.decisions[0].action, "revoke");
        assert_eq!(snapshot(&w.bin), original);
        w.write("mods/demo.dll", b"changed");
        assert!(save(&w.s, &w.id, &cat, make(3, "modified")).is_err());
        let next = game(&mut w.s, &w.bin.with_file_name("other-game"));
        w.s.config.active = Some(next.clone());
        assert!(report(&w.s, &next).unwrap().reviews.decisions.is_empty());
        assert!(save(&w.s, &next, &cat, make(0, "version")).is_err());
    })
}

#[test]
fn pr31_replacement_keeps_two_downloads_and_stages() {
    isolated(|w| {
        let original = snapshot(&w.bin);
        let first = stage_with_payload(w, "release", "old file");
        let second = stage_with_payload(w, "release", "new file");
        assert_ne!(first, second);
        let copies = w.s.packages();
        for (id, bytes) in [(first, b"old file"), (second, b"new file")] {
            let pkg = copies.iter().find(|p| p.id == id).unwrap();
            assert!(pkg.downloads);
            assert_eq!(pkg.payloads["mods/demo.dll"], sha256_bytes(bytes));
            let path =
                w.s.package_folder(&id, aviary_core::packages::Folder::Staging)
                    .unwrap();
            assert_eq!(fs::read(path.join("mods/demo.dll")).unwrap(), bytes);
        }
        assert_eq!(snapshot(&w.bin), original);
    })
}

#[test]
fn pr31_unchanged_reinstall_requires_independent_evidence_and_explicit_choice() {
    isolated(|w| {
        let pkg = stage(w, "v2.0");
        w.start("v2.0");
        w.write("mods/demo.dll", b"fixture payload");
        let first = w.finish();
        w.save(confirm(&first, &[DLL], true)).unwrap();
        let tree = snapshot(&w.bin);
        let mut d = draft("v2.0");
        d.package_id = Some(pkg);
        w.tracker.start(&w.s, &w.id, d, Arc::new(|_| {})).unwrap();
        let unchanged = w.finish();
        assert_eq!(unchanged.source, "Verified reinstall", "{unchanged:?}");
        assert!(unchanged.files.iter().all(|f| f.change == "present"));
        assert_eq!(w.history().len(), 1);
        assert!(w.save(confirm(&unchanged, &[DLL], true)).is_err());
        let saved = w.save(confirm(&unchanged, &[DLL], false)).unwrap();
        assert_eq!(saved.confidence, "verified");
        assert_eq!(w.history().len(), 2);
        assert_eq!(snapshot(&w.bin), tree);
        w.write("mods/demo.dll", b"modded");
        w.start("v2.0");
        let record = w.finish();
        assert_ne!(record.source, "Verified reinstall");
    })
}
