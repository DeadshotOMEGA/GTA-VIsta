use super::*;
mod bindings;
mod inventory;
use std::sync::Arc;

use crate::engine::{Engine, SystemProbe};
use crate::paths::{DataDirs, data_home};

#[test]
#[ignore = "explicitly inspect the local active game in read-only mode"]
fn local_report() {
    // Bypass AppConfig::load's corrupt-file recovery so this diagnostic
    // never renames a user's file even if the profile cannot be parsed.
    let dirs = DataDirs::new(data_home());
    let config = serde_json::from_slice(&fs::read(dirs.config_file()).unwrap()).unwrap();
    let engine = Engine::new(
        dirs.clone(),
        Arc::new(crate::net::Net::new().unwrap()),
        Arc::new(SystemProbe),
    );
    let session = Session {
        dirs,
        config,
        engine,
    };
    let id = &session.install(None).unwrap().id;
    let report = scan(&session, id, None).unwrap();
    println!("{}", serde_json::to_string(&report).unwrap());
}

use crate::config::{Install, Origin};
use crate::crypto::{sha256_bytes, sha256_file};
use crate::net::{Fetched, Http, Progress};
use serde_json::json;
use std::path::PathBuf;

struct Offline;
impl Http for Offline {
    fn get(&self, _: &str, _: &[(&str, &str)], _: Option<&str>) -> Result<Fetched> {
        panic!("Framework scans must work offline")
    }
    fn download(&self, _: &str, _: &[(&str, &str)], _: &Path, _: u64, _: Progress) -> Result<()> {
        panic!("Framework scans must never download files")
    }
}

struct World {
    temp: tempfile::TempDir,
    session: Session,
    id: String,
    exe: PathBuf,
    mods: PathBuf,
}

impl World {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let exe = temp.path().join("runner");
        let mods = temp.path().join("custom-mods");
        for p in [&mods, &exe, &exe.join("plugins"), &exe.join("scripts")] {
            fs::create_dir_all(p).unwrap();
        }
        let game = exe.join("vodka.exe");
        fs::write(&game, b"fixture").unwrap();
        let mut session = Session::open_at(
            temp.path().join("profile"),
            Arc::new(Offline),
            Arc::new(SystemProbe),
        )
        .unwrap();
        let id = session.config.upsert_install(Install {
            id: Install::id_for(&game),
            build_id: "vodka".into(),
            exe: game,
            label: "Test".into(),
            origin: Origin::AmericasLauncher,
            mods_dir: Some(mods.clone()),
            version: Some("0.8.1".into()),
        });
        Self {
            temp,
            session,
            id,
            exe,
            mods,
        }
    }

    fn put(&self, name: &str, bytes: impl AsRef<[u8]>) {
        let path = if let Some(file) = name.strip_prefix("custom/") {
            self.mods.join(file)
        } else {
            self.exe.join(name)
        };
        fs::write(path, bytes).unwrap();
    }

    fn vise(&self, version: &str) {
        self.put("vise_core.dll", "core");
        self.put("ViceHook.dll", "bridge");
        let bundle = json!({
            "schema":"vise.bundle_manifest.v1","version":version,"target_build":"1.0.2.1",
            "vicehook_abi":"0.17.0","compat_libraries":["ViceHook.dll"],
            "bundled_kerosene":{"version":"v0.13.5-alpha"}
        })
        .to_string();
        self.put("vise-bundle.json", &bundle);
        self.put(".vise-install-manifest.json",json!({
            "schema":"vise.installer_manifest.v1",
            "file_hashes":{"vise-bundle.json":sha256_bytes(bundle.as_bytes()),"ViceHook.dll":sha256_bytes(b"bridge"),
                "vise_core.dll":sha256_bytes(b"core"),"plugins/Kerosene.asi":sha256_bytes(b"menu")}
        }).to_string());
    }

    fn scan(&self) -> FrameworkReport {
        scan(&self.session, &self.id, None).unwrap()
    }
    fn snapshot(&self) -> BTreeMap<PathBuf, Option<String>> {
        walkdir::WalkDir::new(self.temp.path())
            .into_iter()
            .map(|ent| {
                let f = ent.unwrap();
                let digest = f
                    .file_type()
                    .is_file()
                    .then(|| sha256_file(f.path()).unwrap());
                (f.into_path(), digest)
            })
            .collect()
    }
}

impl FrameworkReport {
    fn file(&self, name: &str) -> &ModReport {
        self.mods.iter().find(|m| m.path.ends_with(name)).unwrap()
    }
    fn component(&self, id: &str) -> &Component {
        self.components.iter().find(|c| c.id == id).unwrap()
    }
}

#[test]
fn vise_grouping_requires_known_bundle_paths_and_current_hashes() {
    let w = World::new();
    w.vise("0.9.1");
    let mut installer: serde_json::Value =
        serde_json::from_slice(&fs::read(w.exe.join(".vise-install-manifest.json")).unwrap())
            .unwrap();
    for path in [
        "xinput1_4.dll",
        "plugins/vise-menu.asi",
        "plugins/vise-luau.asi",
        "plugins/vise-mnk.asi",
        "plugins/vise-textures.asi",
        "plugins/vise-vfs.asi",
        "plugins/vise-unrelated.asi",
        "scripts/vise-menu.asi",
    ] {
        w.put(path, path);
        installer["file_hashes"][path] = json!(sha256_bytes(path.as_bytes()));
    }
    w.put(".vise-install-manifest.json", installer.to_string());
    w.put("plugins/Kerosene.asi", "menu");
    let before = w.snapshot();
    let report = w.scan();
    assert_eq!(before, w.snapshot());
    assert_eq!(report.bundle_files.len(), 8);
    for file in report.bundle_files {
        let rel = file.path.strip_prefix("{exe}/").unwrap();
        assert_eq!(file.project, "https://github.com/letilav0/VISE");
        assert!(file.method.is_none() && file.installer.is_none() && file.version.is_none());
        assert_eq!(file.sha256, sha256_file(&w.exe.join(rel)).unwrap());
        assert!(!matches!(
            rel,
            "plugins/Kerosene.asi" | "plugins/vise-unrelated.asi" | "scripts/vise-menu.asi"
        ));
    }
    w.put("xinput1_4.dll", "replacement");
    w.put("ViceHook.dll", "standalone");
    assert_eq!(w.scan().bundle_files.len(), 6);
    w.put("vise-bundle.json", "invalid");
    assert!(w.scan().bundle_files.is_empty());
}

#[test]
fn wardrobe_grouping_follows_the_main_plugin_but_excludes_unverified_shared_files() {
    let w = World::new();
    w.put("custom/WardrobeStudio.asi", "main");
    w.put("custom/WardrobeStudioArchives.dll", "archives");
    w.put("plugins/0-WardrobeStudioRow.asi", "row");
    w.put("custom/UiKit.dll", "shared");
    w.put(
        "custom/WardrobeStudio-setup-state.json",
        json!({
            "plugin": {
                "WardrobeStudio.asi": sha256_bytes(b"main"),
                "WardrobeStudioArchives.dll": sha256_bytes(b"archives"),
                "UiKit.dll": sha256_bytes(b"shared"),
            },
            "installed": {
                "<mods>/../plugins/0-WardrobeStudioRow.asi": sha256_bytes(b"row")
            }
        })
        .to_string(),
    );
    let report = w.scan();
    assert_eq!(report.bundle_files.len(), 3);
    assert!(report.bundle_files.iter().all(|f| f.project
        == "https://github.com/SirReborn/wardrobe-studio"
        && f.path.contains("WardrobeStudio")));
    fs::rename(
        w.mods.join("WardrobeStudio.asi"),
        w.exe.join("plugins/WardrobeStudio.asi"),
    )
    .unwrap();
    w.put("custom/WardrobeStudioArchives.dll", "changed");
    let grouped = w.scan().bundle_files;
    assert_eq!(grouped.len(), 2);
    assert!(
        grouped
            .iter()
            .any(|f| f.path == "{exe}/plugins/WardrobeStudio.asi"
                && f.sha256 == sha256_bytes(b"main"))
    );
    w.put("custom/WardrobeStudio-setup-state.json", "invalid");
    let report = serde_json::to_value(w.scan()).unwrap();
    assert!(report.get("bundle_files").is_none());
}

#[test]
fn uikit_identifies_the_dll_independently_of_the_package_release() {
    let w = World::new();
    w.put("custom/UiKit.dll", "fixture");
    let builds = w.session.builds_offline();
    let roots = w.session.target(&builds, Some(&w.id)).unwrap().roots();
    // Supply the already-computed scan digest without shipping a third-party DLL.
    let file = |digest: &str| {
        File::from_item(
            ManagedItem {
                path: "{mods}/UiKit.dll".into(),
                name: "UiKit.dll".into(),
                enabled: true,
                installed_version: Some("v1.0.8".into()),
                evidence: Some("hash"),
                link: None,
                project_link: None,
                candidates: vec![],
                changed: false,
                sha256: Some(digest.into()),
            },
            &roots.mods.join("UiKit.dll"),
            "native",
        )
    };
    let known = file("bef2e474a5bb30c0f8830adf2500d20e5545660b9837a1b07e410cc48645cf3b");
    assert_eq!(known.version.as_deref(), Some("1.1.2"));
    assert!(known.evidence.iter().any(|line| line.contains("SHA-256")));
    assert_eq!(file(&sha256_bytes(b"fixture")).version, None);
}

#[test]
fn uikit_prefers_a_current_component_log_over_the_wardrobe_link_for_unknown_hashes() {
    use crate::manage::{Method, ModLink};
    let w = World::new();
    w.vise("0.9.1");
    w.put("plugins/WardrobeStudio.asi", "main");
    w.put("custom/UiKit.dll", "shared");
    w.session
        .save_match(
            &w.id,
            "{mods}/UiKit.dll",
            &sha256_bytes(b"shared"),
            Some(ModLink {
                url: "https://github.com/SirReborn/wardrobe-studio".into(),
                installer_url: None,
                method: Method::Bat,
                version: Some("v1.0.8".into()),
            }),
        )
        .unwrap();
    let check = |version: Option<&str>, status| {
        let report = w.scan();
        assert_eq!(report.component("uikit").version.as_deref(), version);
        if status != "missing" {
            assert_eq!(report.file("UiKit.dll").version.as_deref(), version);
        }
        let need = report
            .file("WardrobeStudio.asi")
            .dependencies
            .iter()
            .find(|d| d.id == "uikit")
            .unwrap();
        assert_eq!(need.min.as_deref(), Some("1.1.0"));
        assert_eq!(need.status, status);
        assert_eq!(
            report.issues.iter().any(|i| i.id.starts_with("minimum:")),
            status == "conflict"
        );
    };
    let write_log = |version: &str| {
        let startup = "[INFO] vise_core bootstrap started; version=0.9.1; root=test";
        w.put(
            "vise.log",
            format!("{startup}\n[INFO] [ViceHook] UiKit: {version} overlay on\n"),
        )
    };
    check(None, "unconfirmed");
    write_log("1.invalid");
    check(None, "unconfirmed");
    for (version, status) in [
        ("1.0.9", "conflict"),
        ("1.1.0", "satisfied"),
        ("1.1.2", "satisfied"),
    ] {
        write_log(version);
        check(Some(version), status);
    }
    fs::OpenOptions::new()
        .write(true)
        .open(w.exe.join("vise.log"))
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(100000))
        .unwrap();
    check(None, "unconfirmed");
    fs::remove_file(w.mods.join("UiKit.dll")).unwrap();
    check(None, "missing");
}

#[test]
fn wardrobe_current_setup_records_four_files_and_one_project_release() {
    let w = World::new();
    w.put("plugins/WardrobeStudio.asi", "main");
    w.put("plugins/0-WardrobeStudioRow.asi", "row");
    w.put("custom/WardrobeStudioArchives.dll", "archives");
    w.put("custom/UiKit.dll", "shared");
    w.put("custom/other.dll", "unrelated");
    w.put(
        "custom/WardrobeStudio-setup-state.json",
        json!({
            "setup": "ws-setup 10.3 (pack round 21 recipe, 1.0.8)",
            "plugin": {
                "../plugins/WardrobeStudio.asi": sha256_bytes(b"main"),
                "WardrobeStudioArchives.dll": sha256_bytes(b"archives"),
                "UiKit.dll": sha256_bytes(b"shared"),
                "other.dll": sha256_bytes(b"unrelated")
            },
            "installed": {
                "<mods>/../plugins/0-WardrobeStudioRow.asi": sha256_bytes(b"row")
            }
        })
        .to_string(),
    );
    let before = w.snapshot();
    let report = w.scan();
    assert_eq!(before, w.snapshot());
    assert_eq!(report.bundle_files.len(), 4);
    assert_eq!(
        report.component("uikit").path.as_deref(),
        Some("{mods}/UiKit.dll")
    );
    for file in &report.bundle_files {
        assert_eq!(file.project, "https://github.com/SirReborn/wardrobe-studio");
        assert!(!file.path.ends_with("other.dll"));
        if file.path == "{exe}/plugins/WardrobeStudio.asi" {
            assert_eq!(file.version.as_deref(), Some("1.0.8"));
            assert_eq!(file.method, Some("bat"));
            assert_eq!(file.installer, Some("install.bat"));
        } else {
            let row = serde_json::to_value(file).unwrap();
            for key in ["version", "method", "installer"] {
                assert!(row.get(key).is_none());
            }
        }
    }
    w.put("custom/UiKit.dll", "different");
    assert_eq!(w.scan().bundle_files.len(), 3);
    w.put("custom/UiKit.dll", "shared");
    w.put("plugins/WardrobeStudio.asi", "replaced");
    let files = w.scan().bundle_files;
    assert_eq!(files.len(), 2);
    assert!(
        files
            .iter()
            .all(|f| f.method.is_none() && !f.path.ends_with("UiKit.dll"))
    );
}

#[test]
fn wardrobe_legacy_and_invalid_markers_never_supply_a_guessed_release() {
    let w = World::new();
    w.put("custom/WardrobeStudio.asi", "main");
    w.put("custom/UiKit.dll", "shared");
    let state = |marker: &str, key: &str| {
        w.put(
            "custom/WardrobeStudio-setup-state.json",
            json!({
                "setup": marker,
                "plugin": { (key): sha256_bytes(b"main"), "UiKit.dll": sha256_bytes(b"shared") }
            })
            .to_string(),
        );
        w.scan().bundle_files
    };
    let legacy = state("ws-setup 5.5 (pack round 9 recipe)", "WardrobeStudio.asi");
    assert_eq!(legacy.len(), 2);
    assert!(legacy.iter().all(|f| f.version.is_none()));
    assert!(legacy.iter().any(|f| f.installer == Some("install.bat")));
    for marker in [
        "ws-setup 10.3 (pack round 21 recipe, 1.0.8, 1.0.9)",
        "ws-setup 10.3 (pack round 21 recipe, invalid)",
        "other 10.3 (pack round 21 recipe, 1.0.8)",
    ] {
        let rows = state(marker, "WardrobeStudio.asi");
        assert_eq!(rows.len(), 1);
        assert!(rows[0].method.is_none() && rows[0].version.is_none());
    }
    let marker = "ws-setup 10.3 (pack round 21 recipe, 1.0.8)";
    assert!(state(marker, "../mods/WardrobeStudio.asi").is_empty());
    assert!(state(marker, "../plugins/WardrobeStudio.asi").is_empty());
}

#[test]
fn launcher_version_is_scoped_to_the_runner_checkout() {
    let mut w = World::new();
    let root = w.exe.join("target/release");
    fs::create_dir_all(&root).unwrap();
    let exe = root.join("vodka.exe");
    fs::write(&exe, "example").unwrap();
    w.put(
        ".launcher-source",
        "channel=stable\r\ntag=v0.8.1\r\nhead=hidden\r\nbuilt=hidden",
    );
    assert_eq!(evidence::launcher_version(&w.exe.join("vodka.exe")), None);
    w.session.config.installs[0].exe = exe;
    assert_eq!(w.scan().runner_version.as_deref(), Some("0.8.1"));
    w.session.config.installs[0].version = None;
    assert_eq!(w.scan().runner_version.as_deref(), Some("v0.8.1"));
    w.put(".launcher-source", "stableSeen=v0.8.1\ntag=unknown");
    assert_eq!(w.scan().runner_version, None);
    w.put(".launcher-source", "tag=v0.8.1\ntag=v0.9.0");
    assert_eq!(w.scan().runner_version, None);
    w.put(
        ".launcher-source",
        format!("tag=v0.8.1\n{}", "x".repeat(4096)),
    );
    assert_eq!(w.scan().runner_version, None);
}

#[test]
fn auxiliary_logs_are_bounded_to_known_summaries_without_attributing_a_loader() {
    let w = World::new();
    w.put("custom/RealBrands_BySFXenzo.asi", "fixture");
    w.put(
        "plugins/VanIty.log",
        "200 VanIty 0.3.1: Ctrl+Shift+V registered\nPrivate data",
    );
    w.put(
        "custom/WardrobeStudioArchives.log",
        "[00:00] WardrobeStudioArchives 1.0.0\nPrivate data",
    );
    w.put(
        "custom/RealBrands_BySFXenzo.log",
        "[00:00] Real Brands by SFXenzo charge (version 1.0.1)\nPrivate data",
    );
    w.put("custom/Unknown.log", "Private data");
    let lines = logs(&w.session, &w.id).unwrap();
    assert_eq!(lines.len(), 3);
    assert!(lines.iter().all(|l| !l.text.contains("Private")));
    let r = w.scan();
    let file = r.file("RealBrands_BySFXenzo.asi");
    assert_eq!(file.status, "detected");
    assert_eq!(file.version.as_deref(), Some("1.0.1"));
    assert!(file.dependencies.is_empty());
    assert!(r.session_at.is_none());
}

#[test]
fn known_logs_and_settings_only_supply_scoped_summaries() {
    let w = World::new();
    w.put("custom/BriansMarina.dll", "marina");
    w.put(
        "custom/BriansMarina.log",
        "BriansMarina: standalone Test 3 starting.\nprivate",
    );
    w.put("plugins/PersistentCars.asi", "cars");
    w.put(
        "custom/PersistentCars.log",
        "timestamp  INFO persistent_cars: persistent cars: loaded dir=private hook=0x001100",
    );
    w.put("custom/VarIableWeather.dll", "123");
    w.put("custom/VarIableWeather.ini", "[weather]\nusername=private");
    w.put(
        "custom/VarIableWeather.log",
        "[15:51:55] VarIable Weather Everywhere 0.2.2 loaded from private",
    );
    w.put("custom/VicePatch.dll", "patch");
    w.put(
        "custom/VicePatch.log",
        "[  5] Vice Patch 0.3.0 started, language private\n\
         [  6] diagnostic: mods folder: VarIableWeather.dll (3 bytes)\n\
         [  6] diagnostic: mods folder: x3gps.dll (999 bytes)",
    );
    w.put("custom/x3gps.dll", "gps");
    w.put(
        "custom/x3gps.log",
        "x3GPS 0.3.1: improving waypoint routes private",
    );
    let report = w.scan();
    for name in ["BriansMarina.dll", "PersistentCars.asi"] {
        let file = report.file(name);
        assert!(file.version.is_none());
        assert!(file.evidence.join(" ").contains("Startup reported"));
    }
    let weather = report.file("VarIableWeather.dll");
    assert_eq!(weather.version.as_deref(), Some("0.2.2"));
    let reasons = weather.evidence.join(" ");
    assert!(reasons.contains("VarIableWeather.ini"));
    assert!(reasons.contains("filename and size"));
    assert_eq!(
        report.file("VicePatch.dll").version.as_deref(),
        Some("0.3.0")
    );
    let gps = report.file("x3gps.dll");
    assert_eq!(gps.version.as_deref(), Some("0.3.1"));
    assert!(!gps.evidence.join(" ").contains("filename and size"));
    assert!(!serde_json::to_string(&report).unwrap().contains("private"));
    assert!(
        logs(&w.session, &w.id)
            .unwrap()
            .iter()
            .all(|l| !l.text.contains("private"))
    );

    w.put(
        "custom/VarIableWeather.log",
        "VarIable Weather Everywhere private",
    );
    let report = w.scan();
    assert!(report.file("VarIableWeather.dll").version.is_none());
}

#[test]
fn split_roots_bridge_and_current_issues_are_read_only() {
    let w = World::new();
    w.vise("0.9.0");
    for name in [
        "custom/StashBag.asi",
        "custom/UiKit.dll",
        "custom/WardrobeStudio.asi",
        "plugins/VanIty.asi",
        "plugins/vise-luau.asi",
        "plugins/ExtendedShops.asi",
        "scripts/sample.luau",
    ] {
        w.put(name, "fixture");
    }
    w.put("plugins/Kerosene.asi", "menu");
    fs::create_dir(w.exe.join("mods")).unwrap();
    w.put("mods/extra.dll", "additional native root");
    w.put("vise.log",concat!(
        "[INFO] vise_core bootstrap started; version=0.9.0; root=C:\\Users\\private\\game\n",
        "[INFO] matched target image: build='1.0.2.1' executable='game'\n",
        "[INFO] attached ViceHook compatibility bridge from 'C:\\Users\\private\\game\\ViceHook.dll'\n",
        "[INFO] [ViceHook] Stash Bag: GameInput unavailable; keyboard navigation available\n",
        "[INFO] [ViceHook] Stash Bag 1.9.6: character styles. Ctrl+Shift+G opens the menu.\n",
        "[INFO] [ViceHook] WardrobeStudio: Wardrobe Studio 1.0.6 ready on game build 0\n",
        "[INFO] [ExtendedShops] 1.2.1 loaded\n",
        "[INFO] loaded plugin 'VanIty.asi'\n",
        "[INFO] loaded plain ASI 'Kerosene.asi'\n",
    ));
    let before = w.snapshot();
    let r = w.scan();
    let log = logs(&w.session, &w.id).unwrap();
    assert_eq!(before, w.snapshot());
    assert_eq!(r.mods.len(), 9);
    assert!(
        r.inventory
            .files
            .iter()
            .any(|f| f.eligible && f.path == "{exe}/mods/extra.dll")
    );
    assert_eq!(r.runner, "VODKA");
    assert_eq!(r.build.as_deref(), Some("1.0.2.1"));
    assert_eq!(r.component("vise").version.as_deref(), Some("0.9.0"));
    assert_eq!(
        r.component("vise-vicehook").version.as_deref(),
        Some("0.17.0")
    );
    assert_eq!(
        r.component("kerosene").version.as_deref(),
        Some("v0.13.5-alpha")
    );
    assert_eq!(r.component("kerosene").status, "detected");
    assert_eq!(r.file("VanIty.asi").status, "loaded");
    assert_eq!(
        r.file("ExtendedShops.asi").version.as_deref(),
        Some("1.2.1")
    );
    assert_eq!(
        r.file("StashBag.asi").dependencies[0].provider.as_deref(),
        Some("vise-vicehook")
    );
    assert_eq!(r.file("StashBag.asi").path, "{mods}/StashBag.asi");
    assert_eq!(r.file("sample.luau").dependencies[0].id, "vise-luau");
    assert_eq!(r.file("sample.luau").path, "{exe}/scripts/sample.luau");
    assert_eq!(r.issues.len(), 2);
    assert!(
        r.issues
            .iter()
            .any(|i| i.id.starts_with("wardrobe_vise_090:"))
    );
    assert!(
        r.issues
            .iter()
            .any(|i| i.id.starts_with("stash_gameinput:"))
    );
    assert!(!r.components.iter().any(|c| c.id == "vicehook"));
    assert!(
        !serde_json::to_string(&(r, log))
            .unwrap()
            .contains("private")
    );
    w.put("mods/ViceHook.dll", "secondary host");
    let r = w.scan();
    assert!(
        r.issues
            .iter()
            .any(|i| i.id.starts_with("loader_conflict:"))
    );
    assert_eq!(
        r.component("vicehook").path.as_deref(),
        Some("{exe}/mods/ViceHook.dll")
    );
}

#[test]
fn missing_disabled_unknown_and_optional_are_distinct() {
    let w = World::new();
    w.put("plugins/VanIty.asi.off", "off");
    w.put("plugins/ExtendedShops.asi", "on");
    w.put("custom/Unknown.dll", "MZ not an image");
    w.put("custom/Foo.asi", "ViceHook.dll vise_plugin_init");
    let r = w.scan();
    assert_eq!(r.issues.len(), 1);
    assert_eq!(r.component("vise").status, "missing");
    assert_eq!(r.file("VanIty.asi").status, "disabled");
    assert_eq!(r.file("Unknown.dll").dependencies[0].status, "unconfirmed");
    assert!(r.file("Foo.asi").dependencies.is_empty());
    assert!(r.file("ExtendedShops.asi").dependencies[1].optional);
    w.put("vise_core.dll", "unknown version");
    let r = w.scan();
    assert!(r.issues.is_empty());
    assert_eq!(
        r.file("ExtendedShops.asi").dependencies[0].status,
        "unconfirmed"
    );
    w.vise("0.6.0");
    let r = w.scan();
    assert_eq!(r.issues.len(), 1);
    assert!(r.issues[0].id.starts_with("minimum:"));
    w.vise("0.7.1");
    assert!(w.scan().issues.is_empty());
}

#[test]
fn competing_loaders_and_duplicate_modules_do_not_count_disabled_copies() {
    let w = World::new();
    w.vise("0.9.1");
    w.put("custom/ViceHook.dll", "standalone");
    w.put("custom/duplicate.asi", "first");
    w.put("plugins/Duplicate.asi", "second");
    let r = w.scan();
    assert_eq!(r.issues.len(), 1);
    assert_eq!(r.inventory.conflicts.len(), 1);
    assert_eq!(r.inventory.conflicts[0].kind, "version");
    assert!(r.inventory.conflicts[0].disable.is_none());
    assert!(
        r.issues
            .iter()
            .any(|i| i.id.starts_with("loader_conflict:"))
    );
    for name in ["ViceHook.dll", "duplicate.asi"] {
        fs::rename(w.mods.join(name), w.mods.join(format!("{name}.off"))).unwrap();
    }
    let r = w.scan();
    assert!(r.issues.is_empty());
    assert!(r.inventory.conflicts.is_empty());
    assert_eq!(r.component("vicehook").status, "disabled");
    w.put("plugins/ViceHook.dll", "bridge");
    let r = w.scan();
    assert_eq!(r.issues.len(), 1);
    assert!(r.issues[0].id.starts_with("loader_conflict:vise-vicehook:"));
}

#[test]
fn sessions_do_not_cross_games_or_reuse_an_old_startup() {
    let mut w = World::new();
    w.vise("0.9.1");
    w.put("plugins/VanIty.asi", "demo");
    w.put("custom/StashBag.asi", "demo");
    w.put(
        "vise.log",
        concat!(
            "[INFO] vise_core bootstrap started; version=0.9.0; root=old\n",
            "[INFO] [ViceHook] Stash Bag: GameInput unavailable\n",
            "[INFO] loaded plugin 'VanIty.asi'\n",
            "[INFO] vise_core bootstrap started; version=0.9.1; root=new\n",
            "[ERROR] Failed to load 'VanIty.asi' from C:\\Users\\private\\games\n"
        ),
    );
    let r = w.scan();
    assert_eq!(r.file("VanIty.asi").status, "failed");
    assert_eq!(r.issues.len(), 1);
    assert!(r.issues[0].id.starts_with("failed:"));
    w.put("vise.log", [b'a'; 1024]);
    assert!(w.scan().issues.is_empty());
    assert!(scan(&w.session, "old", None).is_err());
    assert!(logs(&w.session, "old").is_err());
    w.session.config.active = None;
    assert!(scan(&w.session, &w.id, None).is_err());
}

#[test]
fn altered_files_invalidate_bundle_claims_and_stale_session_events() {
    let w = World::new();
    w.vise("0.9.1");
    w.put("plugins/Kerosene.asi", "different menu");
    w.put(
        "vise.log",
        concat!(
            "[INFO] vise_core bootstrap started; version=0.9.0; root=old\n",
            "[INFO] [ViceHook] [Kerosene] v0.11.0 ready (game 0)\n"
        ),
    );
    fs::OpenOptions::new()
        .write(true)
        .open(w.exe.join("vise.log"))
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(100000))
        .unwrap();
    let r = w.scan();
    assert_eq!(r.component("kerosene").version, None);
    assert_eq!(r.component("kerosene").status, "detected");
    assert_eq!(r.issues.len(), 1);
    assert!(r.issues[0].id.starts_with("mismatch:"));
}

#[test]
fn helper_and_main_rules_remain_distinct_when_linked_to_one_project() {
    use crate::manage::{Method, ModLink};
    let w = World::new();
    w.vise("0.9.0");
    w.put("plugins/0-WardrobeStudioRow.asi", "helper");
    w.session
        .save_match(
            &w.id,
            "{exe}/plugins/0-WardrobeStudioRow.asi",
            &sha256_bytes(b"helper"),
            Some(ModLink {
                url: "https://github.com/SirReborn/wardrobe-studio".into(),
                installer_url: None,
                method: Method::Manual,
                version: None,
            }),
        )
        .unwrap();
    let r = w.scan();
    assert!(r.issues.is_empty());
    assert_eq!(
        r.file("WardrobeStudioRow.asi").dependencies[0]
            .min
            .as_deref(),
        Some("0.6.2")
    );
}

#[test]
fn oversized_or_malformed_metadata_never_becomes_a_provider_or_log() {
    let w = World::new();
    w.put("vise-bundle.json", "{");
    w.put(".vise-install-manifest.json", "not JSON");
    w.put(
        "vise.log",
        format!(
            "vise_core bootstrap started; version=999.0.0\n{}",
            "x".repeat(1024 * 1024)
        ),
    );
    w.put("plugins/VanIty.asi", "demo");
    let report = w.scan();
    assert_eq!(report.component("vise").status, "missing");
    assert!(logs(&w.session, &w.id).unwrap().is_empty());
}

#[cfg(windows)]
#[test]
fn real_test_image_has_static_pe_imports() {
    let metadata = pe::inspect(&std::env::current_exe().unwrap()).unwrap();
    assert!(metadata.imports.iter().any(|name| name.ends_with(".dll")));
}

#[test]
fn runner_release_standalone_dll_and_bridge_interface_are_separate() {
    let world = World::new();
    world.vise("0.9.1");
    world.put("custom/ScriptHookVI.dll", "standalone");
    world.put("custom/ScriptHookVI.dll.lootgoblin.bak", "backup");
    world.put("custom/off.dll.off", "disabled");
    world.put("plugins/other.asi", "other");
    let report = world.scan();
    let native = report.component("native");
    assert_eq!(native.native_dlls, Some(1));
    assert_eq!(native.version, None);
    assert_eq!(native.path.as_deref(), Some("{mods}"));
    let dll = report.component("shvi");
    assert_eq!((dll.version.as_deref(), dll.abi.as_deref()), (None, None));
    let bridge = report.component("vise-shvi");
    assert_eq!(bridge.version, None);
    assert_eq!(bridge.abi.as_deref(), Some("1.0–1.14"));
    world.put("vise_core.dll", "changed");
    assert_eq!(world.scan().component("vise-shvi").abi, None);
    world.vise("0.9.0");
    assert_eq!(world.scan().component("vise-shvi").abi, None);
}
