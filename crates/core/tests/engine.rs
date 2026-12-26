//! End-to-end engine tests on fake build folders. No network, no real game or build files.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use aviary_core::catalog::{Catalog, CatalogMod, Trust, default_builds};
use aviary_core::config::{Install, Origin};
use aviary_core::crypto::sha256_file;
use aviary_core::engine::{Action, Engine, ProcessProbe, Target};
use aviary_core::model::*;
use aviary_core::net::{Net, file_url};
use aviary_core::paths::DataDirs;

struct FakeProbe(AtomicBool);
impl ProcessProbe for FakeProbe {
    fn running(&self, names: &[String]) -> Vec<String> {
        if self.0.load(Ordering::Relaxed) {
            vec![names[0].clone()]
        } else {
            vec![]
        }
    }
}

fn zip(path: &Path, files: &[(&str, &[u8])]) -> Asset {
    let f = fs::File::create(path).unwrap();
    let mut z = zip::ZipWriter::new(f);
    for (n, d) in files {
        z.start_file(*n, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(d).unwrap();
    }
    z.finish().unwrap();
    Asset {
        url: file_url(path),
        sha256: sha256_file(path).unwrap(),
        size: fs::metadata(path).unwrap().len(),
    }
}

fn text(s: &str) -> Text {
    BTreeMap::from([("en".to_string(), s.to_string())])
}

fn version(v: &str, asset: Asset, install: &[(&str, &str)], keep: &[&str]) -> ModVersion {
    ModVersion {
        identity: None,
        version: v.into(),
        released: "2026-12-12".into(),
        asset,
        builds: BTreeMap::new(),
        install: install
            .iter()
            .map(|(f, t)| InstallRule {
                from: (*f).into(),
                to: (*t).into(),
                program: false,
            })
            .collect(),
        keep_on_update: keep.iter().map(|s| s.to_string()).collect(),
        launch: vec![],
        installer: None,
        ini: vec![],
        extras: vec![],
        reviewed: None,
        changelog: None,
        provides: vec![],
        available: true,
    }
}

fn entry(
    id: &str,
    kind: ModKind,
    claims: &[&str],
    requires: &[&str],
    versions: Vec<ModVersion>,
) -> CatalogMod {
    CatalogMod {
        fit: Default::default(),
        key: id.into(),
        source_id: "official".into(),
        source_name: "GTA VIsta".into(),
        trust: Trust::Checked,
        entry: ModEntry {
            schema: 1,
            id: id.into(),
            name: id.to_uppercase(),
            author: "test".into(),
            homepage: format!("https://github.com/test/{id}"),
            license: "MIT".into(),
            kind,
            category: vec![],
            summary: text("test mod"),
            description: Text::new(),
            how_to_use: text("Press F4"),
            images: vec![],
            claims: Claims {
                files: claims.iter().map(|s| s.to_string()).collect(),
                hotkeys: vec![],
            },
            requires: requires
                .iter()
                .map(|r| Requirement {
                    id: (*r).into(),
                    min: None,
                })
                .collect(),
            conflicts: vec![],
            versions,
            downloads: None,
            repo_created: None,
            stars: None,
            forks: None,
            external_stats: None,
        },
    }
}

/// Every file under `dir` with its hash: a byte-for-byte picture of a folder.
fn snapshot(dir: &Path) -> BTreeMap<String, String> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .map(|e| {
            let rel = e
                .path()
                .strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let v = if e.file_type().is_file() {
                sha256_file(e.path()).unwrap()
            } else {
                "<dir>".into()
            };
            (rel, v)
        })
        .collect()
}

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    engine: Engine,
    catalog: Catalog,
    install: Install,
    probe: Arc<FakeProbe>,
}

impl World {
    fn new(build_id: &str) -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        // SAFETY of the test env: each test sets the same value; mods dirs that use {localappdata} stay in tmp.
        let build_dir = root.join("Builds").join("MyBuild");
        let exe_name = match build_id {
            "larpcity" => "bin/larp.exe",
            "vodka" => "vodka.exe",
            "clancy" => "bin/clancy.exe",
            _ => "darner.exe",
        };
        let exe = build_dir.join(exe_name);
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"fake exe").unwrap();
        fs::write(
            exe.parent().unwrap().join("vcruntime140.dll"),
            b"build file",
        )
        .unwrap();
        // A manually placed proxy dll that a mod will replace.
        fs::write(
            exe.parent().unwrap().join("xinput1_4.dll"),
            b"someone else's loader",
        )
        .unwrap();

        let z = root.join("zips");
        fs::create_dir_all(&z).unwrap();
        let k1 = zip(
            &z.join("k1.zip"),
            &[
                ("bin/xinput1_4.dll", b"kerosene loader v1"),
                ("mods/Kerosene/kerosene.asi", b"kerosene v1"),
                ("mods/Kerosene/settings.json", b"{\"default\":1}"),
                ("install.bat", b"echo never run"),
            ],
        );
        let k2 = zip(
            &z.join("k2.zip"),
            &[
                ("bin/xinput1_4.dll", b"kerosene loader v2"),
                ("mods/Kerosene/kerosene.asi", b"kerosene v2"),
                ("mods/Kerosene/settings.json", b"{\"default\":2}"),
                ("mods/Kerosene/new-in-v2.dat", b"new"),
            ],
        );
        let vise = zip(
            &z.join("vise.zip"),
            &[
                ("xinput1_4.dll", b"vise loader"),
                ("vise_core.dll", b"core"),
                ("vise.ini", b"[vise]"),
            ],
        );
        let interiors = zip(
            &z.join("oai.zip"),
            &[("plugins/open_interiors.dll", b"oai")],
        );
        let cam = zip(&z.join("cam.zip"), &[("camera.asi", b"cam")]);

        let kero_rules: &[(&str, &str)] = &[
            ("bin/xinput1_4.dll", "{exe}/xinput1_4.dll"),
            ("mods/**", "{mods}/"),
        ];
        let catalog = Catalog {
            builds: default_builds(),
            mods: vec![
                entry(
                    "kerosene",
                    ModKind::Mod,
                    &["{exe}/xinput1_4.dll"],
                    &[],
                    vec![
                        version("0.10.1", k1, kero_rules, &["{mods}/Kerosene/settings.json"]),
                        version("0.10.2", k2, kero_rules, &["{mods}/Kerosene/settings.json"]),
                    ],
                ),
                entry(
                    "vise",
                    ModKind::Framework,
                    &["{exe}/xinput1_4.dll"],
                    &[],
                    vec![version(
                        "1.3.0",
                        vise,
                        &[
                            ("xinput1_4.dll", "{exe}/"),
                            ("vise_core.dll", "{exe}/"),
                            ("vise.ini", "{exe}/"),
                        ],
                        &[],
                    )],
                ),
                entry(
                    "open-all-interiors",
                    ModKind::Mod,
                    &[],
                    &["vise"],
                    vec![version(
                        "1.0.0",
                        interiors,
                        &[("plugins/**", "{exe}/plugins/")],
                        &[],
                    )],
                ),
                entry(
                    "camera",
                    ModKind::Mod,
                    &[],
                    &[],
                    vec![version("1.0.0", cam, &[("camera.asi", "{mods}/")], &[])],
                ),
            ],
            problems: vec![],
            offline: false,
            generated: None,
        };
        let probe = Arc::new(FakeProbe(AtomicBool::new(false)));
        let engine = Engine::new(
            DataDirs::new(root.join("gtavista-home")),
            Arc::new(Net::new().unwrap()),
            probe.clone(),
        );
        let install = Install {
            id: Install::id_for(&exe),
            build_id: build_id.into(),
            exe,
            label: "MyBuild".into(),
            origin: Origin::Manual,
            // Builds whose mods folder lives in %LOCALAPPDATA% get a temp folder instead.
            mods_dir: (build_id == "darner").then(|| root.join("lad-darner-mods")),
            version: None,
        };
        World {
            _tmp: tmp,
            root,
            engine,
            catalog,
            install,
            probe,
        }
    }

    fn build(&self) -> BuildDef {
        self.catalog.build(&self.install.build_id).unwrap().clone()
    }

    fn builds_dir(&self) -> PathBuf {
        self.root.join("Builds")
    }
}

fn noop(_: u64, _: Option<u64>) {}

#[test]
fn gta_hub_zip_places_companion_files_and_restores_existing_manual_copy() {
    let mut w = World::new("vodka");
    let asset = zip(
        &w.root.join("homestead.zip"),
        &[
            ("homestead.dll", b"new dll"),
            ("Homestead/coats.tsv", b"new data"),
            ("Homestead/properties/example.txt", b"new property"),
            ("Homestead/optional.exe", b"skip"),
        ],
    );
    let mut project = entry(
        "homestead",
        ModKind::Mod,
        &[],
        &[],
        vec![version("v0.2.0-rc.23", asset, &[], &[])],
    );
    let key = "list-337cfa3d/homestead";
    project.key = key.into();
    project.source_id = "list-337cfa3d".into();
    project.source_name = "git.gtahub.st/seven/homestead".into();
    project.trust = Trust::Unverified;
    w.catalog.mods.push(project);
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    let mods = t.roots().mods;
    fs::create_dir_all(mods.join("Homestead")).unwrap();
    fs::write(mods.join("homestead.dll"), b"old dll").unwrap();
    fs::write(mods.join("Homestead/coats.tsv"), b"old data").unwrap();
    fs::write(mods.join("Homestead/player-data.json"), b"keep").unwrap();
    let before = snapshot(&w.builds_dir());
    w.engine.install(t, &w.catalog, key, None, &noop).unwrap();
    assert_eq!(fs::read(mods.join("homestead.dll")).unwrap(), b"new dll");
    assert_eq!(
        fs::read(mods.join("Homestead/coats.tsv")).unwrap(),
        b"new data"
    );
    assert!(mods.join("Homestead/properties/example.txt").is_file());
    assert!(!mods.join("Homestead/optional.exe").exists());
    assert_eq!(
        fs::read(mods.join("Homestead/player-data.json")).unwrap(),
        b"keep"
    );
    w.engine.uninstall(t, key, false).unwrap();
    assert_eq!(snapshot(&w.builds_dir()), before);
}

#[test]
fn full_cycle_leaves_folder_byte_for_byte() {
    let w = World::new("larpcity");
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    let before = snapshot(&w.builds_dir());
    let exe_dir = w.install.exe_dir();

    // Install 0.10.1: the foreign xinput1_4.dll is moved aside, install.bat is never placed.
    let r = w
        .engine
        .install(t, &w.catalog, "kerosene", Some("0.10.1"), &noop)
        .unwrap();
    assert_eq!(r.backed_up, vec!["{exe}/xinput1_4.dll"]);
    assert_eq!(
        fs::read(exe_dir.join("xinput1_4.dll")).unwrap(),
        b"kerosene loader v1"
    );
    assert!(exe_dir.join("mods/Kerosene/kerosene.asi").is_file());
    assert!(!exe_dir.join("install.bat").exists());
    assert_eq!(r.how_to_use["kerosene"]["en"], "Press F4");

    // Off: every file renamed to .off.
    w.engine
        .set_enabled(t, "kerosene", false, false, &[])
        .unwrap();
    assert!(exe_dir.join("xinput1_4.dll.off").is_file());
    assert!(exe_dir.join("mods/Kerosene/kerosene.asi.off").is_file());
    assert!(!exe_dir.join("mods/Kerosene/kerosene.asi").exists());

    // On again.
    w.engine
        .set_enabled(t, "kerosene", true, false, &[])
        .unwrap();
    assert!(exe_dir.join("mods/Kerosene/kerosene.asi").is_file());

    // The user changes the settings file; update keeps it.
    fs::write(
        exe_dir.join("mods/Kerosene/settings.json"),
        b"{\"mine\":true}",
    )
    .unwrap();
    w.engine
        .update(t, &w.catalog, "kerosene", None, &noop)
        .unwrap();
    assert_eq!(
        fs::read(exe_dir.join("mods/Kerosene/kerosene.asi")).unwrap(),
        b"kerosene v2"
    );
    assert_eq!(
        fs::read(exe_dir.join("mods/Kerosene/settings.json")).unwrap(),
        b"{\"mine\":true}"
    );
    assert!(exe_dir.join("mods/Kerosene/new-in-v2.dat").is_file());

    // Restore previous version.
    let prev = w
        .engine
        .previous_version(t, &w.catalog, "kerosene")
        .unwrap()
        .unwrap();
    assert_eq!(prev, "0.10.1");
    w.engine
        .update(t, &w.catalog, "kerosene", Some(&prev), &noop)
        .unwrap();
    assert_eq!(
        fs::read(exe_dir.join("mods/Kerosene/kerosene.asi")).unwrap(),
        b"kerosene v1"
    );
    assert!(!exe_dir.join("mods/Kerosene/new-in-v2.dat").exists());
    // Going back on purpose keeps that version: no update is offered for it.
    assert!(w.engine.state(t).unwrap().pinned.contains("kerosene"));
    w.engine.set_pinned(t, "kerosene", false).unwrap();
    assert!(w.engine.state(t).unwrap().pinned.is_empty());
    w.engine.set_pinned(t, "kerosene", true).unwrap();

    // Put the settings back as shipped so the final folder can match byte for byte.
    fs::write(
        exe_dir.join("mods/Kerosene/settings.json"),
        b"{\"default\":1}",
    )
    .unwrap();

    // Uninstall: everything gone, the foreign dll is back.
    w.engine.uninstall(t, "kerosene", false).unwrap();
    assert_eq!(snapshot(&w.builds_dir()), before);
    assert!(w.engine.state(t).unwrap().mods.is_empty());
    assert!(w.engine.state(t).unwrap().pinned.is_empty());
}

#[test]
fn changed_files_are_never_deleted() {
    let w = World::new("larpcity");
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    let exe_dir = w.install.exe_dir();
    w.engine
        .install(t, &w.catalog, "camera", None, &noop)
        .unwrap();
    fs::write(exe_dir.join("mods/camera.asi"), b"user edited").unwrap();

    // Switching off leaves the changed file alone and says so.
    let r = w
        .engine
        .set_enabled(t, "camera", false, false, &[])
        .unwrap();
    assert_eq!(r.changed_files, vec!["{mods}/camera.asi"]);
    assert!(exe_dir.join("mods/camera.asi").is_file());

    // Uninstall moves it to backups instead of deleting.
    let r = w.engine.uninstall(t, "camera", false).unwrap();
    assert_eq!(r.changed_files, vec!["{mods}/camera.asi"]);
    assert!(!exe_dir.join("mods/camera.asi").exists());
    let backups = snapshot(&w.engine.dirs.backups());
    assert!(
        backups
            .values()
            .any(|h| h == &aviary_core::crypto::sha256_bytes(b"user edited")),
        "{backups:?}"
    );
}

#[test]
fn conflicts_are_blocked_and_resolvable() {
    let w = World::new("larpcity");
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    w.engine
        .install(t, &w.catalog, "kerosene", None, &noop)
        .unwrap();

    // VISE claims the same file: install refuses, plan names the conflict.
    let err = w
        .engine
        .install(t, &w.catalog, "vise", None, &noop)
        .unwrap_err();
    assert_eq!(err.kind(), "conflict");
    let plan = w.engine.plan_install(t, &w.catalog, "vise", None).unwrap();
    assert_eq!(plan.conflicts.len(), 1);
    assert_eq!(plan.conflicts[0].other_key, "kerosene");

    // "Use VISE": Kerosene goes off, VISE goes in.
    w.engine
        .apply(t, &w.catalog, &plan.steps, &["kerosene".into()], &noop)
        .unwrap();
    let st = w.engine.state(t).unwrap();
    assert!(!st.mods["kerosene"].enabled);
    assert!(st.mods["vise"].enabled);
    assert_eq!(
        fs::read(w.install.exe_dir().join("xinput1_4.dll")).unwrap(),
        b"vise loader"
    );

    // Switching Kerosene back on while VISE is on is refused.
    assert_eq!(
        w.engine
            .set_enabled(t, "kerosene", true, false, &[])
            .unwrap_err()
            .kind(),
        "conflict"
    );
}

#[test]
fn dependencies_come_along_and_cascade() {
    let w = World::new("larpcity");
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    let plan = w
        .engine
        .plan_install(t, &w.catalog, "open-all-interiors", None)
        .unwrap();
    let keys: Vec<(&str, Action)> = plan
        .steps
        .iter()
        .map(|s| (s.key.as_str(), s.action))
        .collect();
    assert_eq!(
        keys,
        [
            ("vise", Action::Install),
            ("open-all-interiors", Action::Install)
        ]
    );
    w.engine
        .apply(t, &w.catalog, &plan.steps, &[], &noop)
        .unwrap();
    assert!(
        w.install
            .exe_dir()
            .join("plugins/open_interiors.dll")
            .is_file()
    );

    // Switching VISE off needs confirmation; with cascade both go off.
    assert_eq!(
        w.engine
            .set_enabled(t, "vise", false, false, &[])
            .unwrap_err()
            .kind(),
        "conflict"
    );
    w.engine.set_enabled(t, "vise", false, true, &[]).unwrap();
    let st = w.engine.state(t).unwrap();
    assert!(!st.mods["vise"].enabled && !st.mods["open-all-interiors"].enabled);

    // Switching the mod on brings its helper back.
    w.engine
        .set_enabled(t, "open-all-interiors", true, false, &[])
        .unwrap();
    assert!(w.engine.state(t).unwrap().mods["vise"].enabled);

    // Uninstalling the helper with cascade removes both and leaves no plugins folder.
    w.engine.uninstall(t, "vise", true).unwrap();
    assert!(!w.install.exe_dir().join("plugins").exists());
    assert!(!w.install.exe_dir().join("vise.ini").exists());
}

#[test]
fn game_running_blocks_changes() {
    let w = World::new("vodka");
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    w.probe.0.store(true, Ordering::Relaxed);
    assert_eq!(
        w.engine
            .install(t, &w.catalog, "camera", None, &noop)
            .unwrap_err()
            .kind(),
        "game_running"
    );
    w.probe.0.store(false, Ordering::Relaxed);
    w.engine
        .install(t, &w.catalog, "camera", None, &noop)
        .unwrap();
}

#[test]
fn darner_refuses_files_beside_the_game() {
    let w = World::new("darner");
    let build = w.build();
    assert!(!build.exe_files);
    let t = Target {
        install: &w.install,
        build: &build,
    };
    let plan = w
        .engine
        .plan_install(t, &w.catalog, "kerosene", None)
        .unwrap();
    assert!(plan.blocked.is_some());
    let err = w
        .engine
        .install(t, &w.catalog, "kerosene", None, &noop)
        .unwrap_err();
    assert_eq!(err.kind(), "invalid");
}

#[test]
fn foreign_files_and_safe_mode() {
    let w = World::new("larpcity");
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    let exe_dir = w.install.exe_dir();
    fs::create_dir_all(exe_dir.join("mods")).unwrap();
    fs::write(exe_dir.join("mods/manual.asi"), b"hand placed").unwrap();
    w.engine
        .install(t, &w.catalog, "camera", None, &noop)
        .unwrap();

    let foreign = w.engine.foreign(t).unwrap();
    let paths: Vec<&str> = foreign.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        ["{exe}/xinput1_4.dll", "{mods}/manual.asi"],
        "build files like vcruntime140.dll are never listed"
    );

    w.engine
        .set_foreign_enabled(t, "{mods}/manual.asi", false)
        .unwrap();
    assert!(exe_dir.join("mods/manual.asi.off").is_file());
    assert!(
        !w.engine
            .foreign(t)
            .unwrap()
            .iter()
            .find(|f| f.name == "manual.asi")
            .unwrap()
            .enabled
    );
    assert!(
        w.engine
            .set_foreign_enabled(t, "{exe}/vcruntime140.dll", false)
            .is_err()
    );
    w.engine
        .set_foreign_enabled(t, "{mods}/manual.asi", true)
        .unwrap();

    // Safe mode switches everything off and back on.
    let sm = w.engine.safe_mode_on(t).unwrap();
    assert_eq!(sm.ours, vec!["camera"]);
    assert_eq!(sm.foreign.len(), 2);
    assert!(exe_dir.join("mods/camera.asi.off").is_file());
    assert!(exe_dir.join("xinput1_4.dll.off").is_file());
    w.engine.safe_mode_off(t).unwrap();
    assert!(exe_dir.join("mods/camera.asi").is_file());
    assert!(exe_dir.join("mods/manual.asi").is_file());
    assert!(exe_dir.join("xinput1_4.dll").is_file());
}

#[test]
fn vodka_manual_files_follow_the_launcher_paths_and_round_trip() {
    let mut w = World::new("vodka");
    w.install.mods_dir = Some(w.root.join("launcher/release/mods"));
    w.install.origin = Origin::AmericasLauncher;
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    let roots = t.roots();
    w.engine
        .install(t, &w.catalog, "open-all-interiors", None, &noop)
        .unwrap();
    w.engine
        .install(t, &w.catalog, "camera", None, &noop)
        .unwrap();
    for (dir, names) in [
        (
            &roots.mods,
            &["Manual.LuAu", "Pack/extra.asi", "lib/skip.dll"][..],
        ),
        (
            &roots.exe,
            &[
                "plugins/Manual.DLL",
                "plugins/old.ASI.off",
                "scripts/Script.luau",
                "scripts/other.asi",
                "scripts/lib/ignored.luau",
                "scripts/examples/example.luau",
                "plugins/.disabled/unused.dll",
                "mods/wrong.dll",
                "scripts/notes.txt",
            ][..],
        ),
    ] {
        for name in names {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"manual").unwrap();
        }
    }
    let before = (snapshot(&roots.exe), snapshot(&roots.mods));
    let files = w.engine.foreign(t).unwrap();
    assert_eq!(
        files
            .iter()
            .map(|f| (f.path.as_str(), f.enabled))
            .collect::<Vec<_>>(),
        [
            ("{exe}/plugins/Manual.DLL", true),
            ("{exe}/plugins/old.ASI", false),
            ("{exe}/scripts/Script.luau", true),
            ("{exe}/scripts/other.asi", true),
            ("{mods}/Manual.LuAu", true),
            ("{mods}/Pack/extra.asi", true),
        ]
    );
    for file in &files {
        w.engine
            .set_foreign_enabled(t, &file.path, !file.enabled)
            .unwrap();
        let changed = w
            .engine
            .foreign(t)
            .unwrap()
            .into_iter()
            .find(|f| f.path == file.path)
            .unwrap();
        assert_ne!(changed.enabled, file.enabled);
        w.engine
            .set_foreign_enabled(t, &file.path, file.enabled)
            .unwrap();
    }
    let sm = w.engine.safe_mode_on(t).unwrap();
    assert_eq!(sm.foreign.len(), 5);
    assert!(roots.exe.join("scripts/Script.luau.off").is_file());
    assert!(roots.exe.join("plugins/Manual.DLL.off").is_file());
    assert!(roots.mods.join("Manual.LuAu.off").is_file());
    assert!(roots.exe.join("plugins/.disabled/unused.dll").is_file());
    assert!(w.engine.foreign(t).unwrap().iter().all(|f| !f.enabled));
    w.engine.safe_mode_off(t).unwrap();
    assert_eq!((snapshot(&roots.exe), snapshot(&roots.mods)), before);
}

#[test]
fn manual_toggles_reject_unlisted_paths_owned_aliases_and_collisions() {
    let mut w = World::new("vodka");
    let mut build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    w.engine
        .install(t, &w.catalog, "camera", None, &noop)
        .unwrap();
    let exe = t.roots().exe;
    // The same physical path can have a second token spelling.
    let mut state = w.engine.state(t).unwrap();
    let files = &mut state.mods.get_mut("camera").unwrap().files;
    files[0].path = aviary_core::paths::TokenPath::parse("{exe}/mods/camera.asi").unwrap();
    let mut packaged = files[0].clone();
    packaged.path = aviary_core::paths::TokenPath::parse("{exe}/plugins/owned.dll.off").unwrap();
    files.push(packaged);
    state.save(&w.engine.dirs).unwrap();
    for name in [
        "plugins/ok.dll",
        "plugins/owned.dll.off",
        "scripts/ok.luau",
        "scripts/examples/example.luau",
        "plugins/lib/sub.dll",
        "unrelated/xinput1_4.dll",
        "mods/.disabled/no.asi",
        "mods/pack/sub/deep.luau",
        "mods/both.dll",
        "mods/both.dll.off",
        "mods/loose.asi",
        "scripts/odd.asi.off.off",
    ] {
        let path = exe.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"untouched").unwrap();
    }
    let before = snapshot(&exe);
    assert_eq!(w.engine.foreign(t).unwrap().len(), 4);
    for bad in [
        "{exe}/vcruntime140.dll",
        "{exe}/mods/loose.asi",
        "{exe}/unrelated/xinput1_4.dll",
        "{exe}/scripts/examples/example.luau",
        "{exe}/plugins/lib/sub.dll",
        "{exe}/plugins/owned.dll",
        "{exe}/scripts/../vcruntime140.dll",
        "{exe}/scripts/ok.luau/",
        "{exe}/scripts/odd.asi",
        "{mods}/camera.asi",
        "{mods}/.disabled/no.asi",
        "{mods}/pack/sub/deep.luau",
        "{mods}/both.dll",
        "{mods}/missing.dll",
    ] {
        assert!(
            w.engine.set_foreign_enabled(t, bad, false).is_err(),
            "{bad}"
        );
    }
    w.install.mods_dir = Some(exe.join("plugins"));
    let t = Target {
        install: &w.install,
        build: &build,
    };
    assert_eq!(w.engine.foreign(t).unwrap().len(), 3);
    assert!(
        w.engine
            .set_foreign_enabled(t, "{mods}/ok.dll", false)
            .is_err()
    );
    build.exe_files = false;
    let t = Target {
        install: &w.install,
        build: &build,
    };
    assert!(w.engine.foreign(t).unwrap().is_empty());
    assert!(
        w.engine
            .set_foreign_enabled(t, "{exe}/scripts/ok.luau", false)
            .is_err()
    );
    assert!(
        w.engine
            .set_foreign_enabled(t, "{mods}/ok.dll", false)
            .is_err()
    );
    assert_eq!(snapshot(&exe), before);
}

#[test]
#[cfg(any(windows, unix))]
fn manual_files_never_follow_a_replaced_scripts_folder() {
    let w = World::new("vodka");
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    let exe = t.roots().exe;
    let scripts = exe.join("scripts");
    fs::create_dir(&scripts).unwrap();
    fs::write(scripts.join("example.luau"), b"original").unwrap();
    w.engine.safe_mode_on(t).unwrap();
    fs::rename(&scripts, exe.join("previous")).unwrap();

    let outside = w.builds_dir().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("example.luau.off"), b"not ours").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &scripts).unwrap();
    #[cfg(windows)]
    {
        // Directory junctions work without administrator or Developer Mode privileges.
        let result = std::process::Command::new("cmd.exe")
            .current_dir(&exe)
            .args(["/D", "/C", "mklink", "/J", "scripts", r"..\outside"])
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    assert_eq!(
        scripts.canonicalize().unwrap(),
        outside.canonicalize().unwrap()
    );
    assert!(
        !w.engine
            .foreign(t)
            .unwrap()
            .iter()
            .any(|f| f.name == "example.luau")
    );
    assert!(
        w.engine
            .set_foreign_enabled(t, "{exe}/scripts/example.luau", true)
            .is_err()
    );
    w.engine.safe_mode_off(t).unwrap();
    assert_eq!(
        fs::read(outside.join("example.luau.off")).unwrap(),
        b"not ours"
    );
    assert!(!outside.join("example.luau").exists());
    assert!(exe.join("previous/example.luau.off").is_file());
}

#[test]
fn repair_finds_and_fixes_missing_files() {
    let w = World::new("clancy");
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    w.engine
        .install(t, &w.catalog, "kerosene", None, &noop)
        .unwrap();
    let asi = w.install.exe_dir().join("mods/Kerosene/kerosene.asi");
    fs::remove_file(&asi).unwrap();
    let r = w.engine.repair(t).unwrap();
    assert_eq!(r.problems.len(), 1);
    w.engine.fix(t, &w.catalog, "kerosene", &noop).unwrap();
    assert!(asi.is_file());
    assert!(w.engine.repair(t).unwrap().problems.is_empty());
}

#[test]
fn bad_hash_is_refused_before_extracting() {
    let mut w = World::new("larpcity");
    let build = w.build();
    w.catalog
        .mods
        .iter_mut()
        .find(|m| m.key == "camera")
        .unwrap()
        .entry
        .versions[0]
        .asset
        .sha256 = "0".repeat(64);
    let t = Target {
        install: &w.install,
        build: &build,
    };
    let err = w
        .engine
        .install(t, &w.catalog, "camera", None, &noop)
        .unwrap_err();
    assert_eq!(err.kind(), "download_corrupt");
    assert!(!w.install.exe_dir().join("mods").exists());
}

#[test]
fn moved_build_folder_is_reported() {
    let w = World::new("larpcity");
    let build = w.build();
    let mut gone = w.install.clone();
    gone.exe = w.root.join("nowhere/bin/larp.exe");
    let t = Target {
        install: &gone,
        build: &build,
    };
    assert_eq!(
        w.engine
            .install(t, &w.catalog, "camera", None, &noop)
            .unwrap_err()
            .kind(),
        "folder_missing"
    );
    assert!(w.engine.repair(t).unwrap().roots_missing);
}

#[test]
fn programs_ini_single_files_and_installers() {
    let mut w = World::new("larpcity");
    let z = w.root.join("zips");
    // A co-op mod: a dll for the mods folder plus its launcher program and a helper script.
    let coop = zip(
        &z.join("coop.zip"),
        &[
            ("coop/coop.dll", b"coop"),
            ("coop/coop-launcher.exe", b"MZ launcher"),
            ("coop/host.bat", b"echo never"),
        ],
    );
    let mut coop_v = version("1.0.0", coop, &[], &[]);
    coop_v.install = vec![
        InstallRule {
            from: "coop/*.dll".into(),
            to: "{mods}/".into(),
            program: false,
        },
        InstallRule {
            from: "coop/coop-launcher.exe".into(),
            to: "{mods}/".into(),
            program: true,
        },
    ];
    coop_v.launch = vec![Launch {
        from: "coop/coop-launcher.exe".into(),
        label: text("Open co-op"),
    }];
    // A script mod that needs a value in VISE's ini.
    let patrol = zip(
        &z.join("patrol.zip"),
        &[("scripts/patrol.luau", b"-- patrol")],
    );
    let mut patrol_v = version("1.0.0", patrol, &[("scripts/**", "{exe}/scripts/")], &[]);
    patrol_v.ini = vec![IniSetting {
        file: "{exe}/vise.ini".into(),
        section: "vise".into(),
        key: "max_source_bytes".into(),
        value: "262144".into(),
    }];
    // A single dll download (not a zip).
    let dll = z.join("dxgi.dll");
    fs::write(&dll, b"MZ ultrawide").unwrap();
    let uw = Asset {
        url: file_url(&dll),
        sha256: sha256_file(&dll).unwrap(),
        size: fs::metadata(&dll).unwrap().len(),
    };
    // A mod only its own installer can place: a single .exe download.
    let setup = z.join("Radio-Setup.exe");
    fs::write(&setup, b"MZ setup").unwrap();
    let mut radio_v = version(
        "2.0.0",
        Asset {
            url: file_url(&setup),
            sha256: sha256_file(&setup).unwrap(),
            size: fs::metadata(&setup).unwrap().len(),
        },
        &[],
        &[],
    );
    radio_v.installer = Some(Installer {
        file: "Radio-Setup.exe".into(),
        install_args: vec![],
        uninstall_args: vec!["-Uninstall".into()],
        uninstall_help: Text::new(),
    });
    w.catalog.mods.extend([
        entry("coop", ModKind::Mod, &[], &[], vec![coop_v]),
        entry("patrol", ModKind::Mod, &[], &["vise"], vec![patrol_v]),
        entry(
            "ultrawide",
            ModKind::Mod,
            &[],
            &[],
            vec![version("0.1.0", uw, &[("dxgi.dll", "{exe}/")], &[])],
        ),
        entry("radio", ModKind::Mod, &[], &[], vec![radio_v]),
    ]);
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    let before = snapshot(&w.builds_dir());
    let exe_dir = w.install.exe_dir();
    let mods_dir = exe_dir.join("mods");
    for key in ["coop", "patrol", "ultrawide", "radio"] {
        let plan = w.engine.plan_install(t, &w.catalog, key, None).unwrap();
        assert!(plan.blocked.is_none(), "{key}: {:?}", plan.blocked);
        let r = w
            .engine
            .apply(t, &w.catalog, &plan.steps, &[], &noop)
            .unwrap();
        assert_eq!(
            r.run_installers,
            if key == "radio" {
                vec!["radio"]
            } else {
                vec![]
            }
        );
    }

    // The program is placed and can be started; the script never is.
    assert!(mods_dir.join("coop-launcher.exe").is_file());
    assert!(!mods_dir.join("host.bat").exists());
    let p = w.engine.program(t, "coop", 0).unwrap();
    assert_eq!(p.path, mods_dir.join("coop-launcher.exe"));
    // A changed program is refused.
    fs::write(mods_dir.join("coop-launcher.exe"), b"MZ evil").unwrap();
    assert_eq!(
        w.engine.program(t, "coop", 0).unwrap_err().kind(),
        "invalid"
    );
    fs::write(mods_dir.join("coop-launcher.exe"), b"MZ launcher").unwrap();
    // Switched off, it cannot be started.
    w.engine.set_enabled(t, "coop", false, false, &[]).unwrap();
    assert!(w.engine.program(t, "coop", 0).is_err());
    w.engine.set_enabled(t, "coop", true, false, &[]).unwrap();

    // The ini value is set while the mod is on and taken out when it is off.
    let ini = || fs::read_to_string(exe_dir.join("vise.ini")).unwrap();
    assert!(ini().contains("max_source_bytes = 262144"), "{}", ini());
    w.engine
        .set_enabled(t, "patrol", false, false, &[])
        .unwrap();
    assert!(!ini().contains("max_source_bytes"), "{}", ini());
    w.engine.set_enabled(t, "patrol", true, false, &[]).unwrap();
    assert!(ini().contains("max_source_bytes = 262144"));

    // The single dll landed under its own name.
    assert_eq!(fs::read(exe_dir.join("dxgi.dll")).unwrap(), b"MZ ultrawide");

    // The installer mod places nothing, cannot be switched, and its installer comes from the library.
    let st = w.engine.state(t).unwrap();
    assert!(st.mods["radio"].files.is_empty() && st.mods["radio"].installer.is_some());
    assert_eq!(
        w.engine
            .set_enabled(t, "radio", false, false, &[])
            .unwrap_err()
            .kind(),
        "invalid"
    );
    let un = w.engine.installer(t, &w.catalog, "radio", true).unwrap();
    assert_eq!(un.args, vec!["-Uninstall"]);
    assert_eq!(fs::read(&un.path).unwrap(), b"MZ setup");
    // Safe mode leaves it alone.
    w.engine.safe_mode_on(t).unwrap();
    assert!(w.engine.state(t).unwrap().mods["radio"].enabled);
    w.engine.safe_mode_off(t).unwrap();

    // Everything out again: the folder is exactly as before (vise.ini went with VISE).
    for key in ["radio", "ultrawide", "coop", "vise"] {
        w.engine.uninstall(t, key, true).unwrap();
    }
    assert_eq!(snapshot(&w.builds_dir()), before);
}

#[test]
fn mod_lists_switch_sets_and_share() {
    let w = World::new("larpcity");
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    let before = snapshot(&w.root.join("builds"));
    for key in ["open-all-interiors", "camera"] {
        let plan = w.engine.plan_install(t, &w.catalog, key, None).unwrap();
        w.engine
            .apply(t, &w.catalog, &plan.steps, &[], &noop)
            .unwrap();
    }
    let on = |k: &str| w.engine.state(t).unwrap().mods[k].enabled;
    // The default list holds what is on now.
    let v = w.engine.lists(t).unwrap();
    assert_eq!(v.active, "Default");
    assert_eq!(v.lists[0].mods, ["camera", "open-all-interiors", "vise"]);

    // A list with only the camera, switched to: the rest goes off.
    w.engine
        .save_list(t, "Photo mode", Some(vec!["camera".into()]))
        .unwrap();
    let r = w.engine.switch_list(t, "Photo mode").unwrap();
    assert!(r.done.contains(&"off:vise".to_string()));
    assert!(on("camera") && !on("vise") && !on("open-all-interiors"));

    // Switching mods by hand while a list is active changes that list.
    w.engine
        .set_enabled(t, "open-all-interiors", true, false, &[])
        .unwrap();
    assert!(on("vise"), "helpers come along");
    w.engine.switch_list(t, "Default").unwrap();
    let v = w.engine.lists(t).unwrap();
    let photo = v.lists.iter().find(|l| l.name == "Photo mode").unwrap();
    assert_eq!(photo.mods, ["camera", "open-all-interiors", "vise"]);

    // Lists name helpers they need; switching brings them back.
    w.engine.set_enabled(t, "vise", false, true, &[]).unwrap();
    w.engine
        .save_list(t, "Interiors", Some(vec!["open-all-interiors".into()]))
        .unwrap();
    w.engine.switch_list(t, "Interiors").unwrap();
    assert!(on("open-all-interiors") && on("vise") && !on("camera"));

    // Rename, refuse deleting the active one, delete another.
    w.engine.rename_list(t, "Interiors", "Inside").unwrap();
    assert_eq!(w.engine.lists(t).unwrap().active, "Inside");
    assert!(w.engine.delete_list(t, "Inside").is_err());
    w.engine.delete_list(t, "Photo mode").unwrap();
    assert!(w.engine.switch_list(t, "Photo mode").is_err());

    // Sharing and reading back: everything is already installed here.
    let st = w.engine.state(t).unwrap();
    let shared = aviary_core::lists::share(
        "Inside",
        &aviary_core::lists::current(&st),
        &w.catalog,
        &[],
        &st,
        "larp",
    );
    let code = aviary_core::lists::encode(&shared);
    let p = aviary_core::lists::preview(
        aviary_core::lists::decode(&code).unwrap(),
        &w.catalog,
        &[],
        &st,
    );
    assert!(
        p.items
            .iter()
            .all(|i| i.status == aviary_core::lists::ImportStatus::Installed)
    );
    assert!(p.missing_sources.is_empty());

    // Uninstalling drops the mod from every list; the folder ends as it began.
    let keys: Vec<String> = st.mods.keys().cloned().collect();
    for k in keys {
        let _ = w.engine.uninstall(t, &k, true);
    }
    assert!(
        w.engine
            .lists(t)
            .unwrap()
            .lists
            .iter()
            .all(|l| l.mods.is_empty())
    );
    assert_eq!(snapshot(&w.root.join("builds")), before);
}

#[test]
fn mods_that_ship_the_same_file_each_keep_their_copy() {
    // Several mods ship their own ViceHook.dll; only one can be on, but every switched-off copy must
    // survive and none may be taken for a stranger's file.
    let mut w = World::new("vodka");
    let z = w.root.join("zips");
    for (id, body) in [
        ("hook-a", "hook A"),
        ("hook-b", "hook B"),
        ("hook-c", "hook C"),
    ] {
        let a = zip(
            &z.join(format!("{id}.zip")),
            &[
                ("mods/ViceHook.dll", body.as_bytes()),
                (&format!("mods/{id}.asi"), b"plugin"),
            ],
        );
        w.catalog.mods.push(entry(
            id,
            ModKind::Mod,
            &["{mods}/ViceHook.dll"],
            &[],
            vec![version("1.0.0", a, &[("mods/**", "{mods}/")], &[])],
        ));
    }
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    let mods = w.install.exe_dir().join("mods");
    let hook = || fs::read_to_string(mods.join("ViceHook.dll")).ok();
    let clean = || {
        let r = w.engine.repair(t).unwrap();
        assert!(r.problems.is_empty(), "{:?}", r.problems);
    };
    w.engine
        .install(t, &w.catalog, "hook-a", None, &noop)
        .unwrap();
    for (id, other) in [("hook-b", "hook-a"), ("hook-c", "hook-b")] {
        let plan = w.engine.plan_install(t, &w.catalog, id, None).unwrap();
        w.engine
            .apply(t, &w.catalog, &plan.steps, &[other.into()], &noop)
            .unwrap();
        clean();
    }
    assert_eq!(hook().as_deref(), Some("hook C"));
    assert!(w.engine.state(t).unwrap().backups.is_empty());

    w.engine
        .set_enabled(t, "hook-c", false, false, &[])
        .unwrap();
    clean();
    assert_eq!(hook(), None);

    for (on, off) in [
        ("hook-b", None),
        ("hook-a", Some("hook-b")),
        ("hook-c", Some("hook-a")),
    ] {
        if let Some(off) = off {
            w.engine.set_enabled(t, off, false, false, &[]).unwrap();
        }
        w.engine.set_enabled(t, on, true, false, &[]).unwrap();
        clean();
        let want = format!("hook {}", on.chars().last().unwrap().to_ascii_uppercase());
        assert_eq!(hook().as_deref(), Some(want.as_str()));
    }

    for id in ["hook-a", "hook-b", "hook-c"] {
        w.engine.uninstall(t, id, false).unwrap();
        clean();
    }
    assert!(!mods.join("ViceHook.dll").exists());
    assert!(!mods.join("ViceHook.dll.off").exists());
    let st = w.engine.state(t).unwrap();
    assert!(st.backups.is_empty() && st.mods.is_empty());
}

#[test]
fn fix_brings_back_copies_set_aside_by_an_earlier_clash() {
    // State left by aVIary 0.1.5: two switched-off owners of one name, the second one's copy in the
    // backups as if it were a stranger's file.
    let mut w = World::new("vodka");
    let z = w.root.join("zips");
    for (id, body) in [("hook-a", "hook A"), ("hook-b", "hook B")] {
        let a = zip(
            &z.join(format!("{id}.zip")),
            &[("ViceHook.dll", body.as_bytes())],
        );
        w.catalog.mods.push(entry(
            id,
            ModKind::Mod,
            &["{mods}/ViceHook.dll"],
            &[],
            vec![version("1.0.0", a, &[("ViceHook.dll", "{mods}/")], &[])],
        ));
    }
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    let mods = w.install.exe_dir().join("mods");
    w.engine
        .install(t, &w.catalog, "hook-a", None, &noop)
        .unwrap();
    w.engine
        .set_enabled(t, "hook-a", false, false, &[])
        .unwrap();
    w.engine
        .install(t, &w.catalog, "hook-b", None, &noop)
        .unwrap();
    w.engine
        .set_enabled(t, "hook-b", false, false, &[])
        .unwrap();
    // Make it look like the old clash: hook-b's parked copy went to the backups instead.
    let home = w.root.join("gtavista-home");
    let parked: Vec<_> = walkdir::WalkDir::new(home.join("parked"))
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().to_path_buf())
        .collect();
    assert_eq!(parked.len(), 1);
    let stored = "foreign/old/mods/ViceHook.dll";
    let dest = home
        .join("backups")
        .join(&w.install.id)
        .join("foreign/old/mods/ViceHook.dll");
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::rename(&parked[0], &dest).unwrap();
    let sf = home.join("state").join(format!("{}.json", w.install.id));
    let mut st: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&sf).unwrap()).unwrap();
    st["backups"] = serde_json::json!([{
        "original": "{mods}/ViceHook.dll",
        "stored": stored,
        "sha256": sha256_file(&dest).unwrap(),
        "for_mod": "hook-a"
    }]);
    fs::write(&sf, serde_json::to_string(&st).unwrap()).unwrap();
    let r = w.engine.repair(t).unwrap();
    assert_eq!(r.problems.len(), 1);
    assert_eq!(r.problems[0].key, "hook-b");
    w.engine.fix(t, &w.catalog, "hook-b", &noop).unwrap();
    assert!(w.engine.repair(t).unwrap().problems.is_empty());
    assert!(w.engine.state(t).unwrap().backups.is_empty());
    assert!(!dest.exists());
    w.engine.set_enabled(t, "hook-b", true, false, &[]).unwrap();
    assert_eq!(
        fs::read_to_string(mods.join("ViceHook.dll")).unwrap(),
        "hook B"
    );
}

/// Live (network): sets up a small Python extra with uv, then removes it with the mod.
#[test]
#[ignore]
fn extra_python_env_live() {
    let mut w = World::new("vodka");
    let z = w.root.join("zips");
    let a = zip(
        &z.join("voices.zip"),
        &[
            ("mods/Voices.asi", b"plugin"),
            ("mods/Voices/service/server.py", b"print('hi')\n"),
        ],
    );
    let mut v = version("1.0.0", a, &[("mods/**", "{mods}/")], &[]);
    v.extras = vec![Extra {
        id: "local-voices".into(),
        label: text("Local voices"),
        about: text("test"),
        disk_mb: 1,
        copy: vec![ExtraCopy {
            from: "{mods}/Voices/service/server.py".into(),
            to: "server.py".into(),
        }],
        python: Some(PythonEnv {
            version: "3.12".into(),
            venv: "venv".into(),
            groups: vec![PackageGroup {
                index: "https://pypi.org/simple".into(),
                packages: vec![
                    "six==1.17.0 --hash=sha256:4721f391ed90541fddacab5acf947aa0d3dc7d27b2e1e8eda2be8970586c3274".into(),
                ],
            }],
        }),
        files: vec![ExtraFile {
            url: "https://huggingface.co/rhasspy/piper-voices/resolve/8906ee338f2b6ae9049217f711d93875525f4eb6/en/en_US/amy/medium/en_US-amy-medium.onnx.json".into(),
            sha256: "27490c2197e3e7b566b051fc0b1dae21200e72b44c209731419effdbbe0789e5".into(),
            size: 6289,
            to: "piper/en_US-amy-medium.onnx.json".into(),
        }],
        ini: vec![
            IniSetting {
                file: "{mods}/Voices.ini".into(),
                section: "voice".into(),
                key: "engine".into(),
                value: "local".into(),
            },
            IniSetting {
                file: "{mods}/Voices.ini".into(),
                section: "local".into(),
                key: "home".into(),
                value: "{extra}".into(),
            },
        ],
    }];
    let problems = aviary_core::validate::check_entry(
        &entry("voices", ModKind::Mod, &[], &[], vec![v.clone()]).entry,
        &[],
        None,
    );
    let problems: Vec<_> = problems.iter().filter(|p| p.contains("extra")).collect();
    assert!(problems.is_empty(), "{problems:?}");
    w.catalog
        .mods
        .push(entry("voices", ModKind::Mod, &[], &[], vec![v]));
    let build = w.build();
    let t = Target {
        install: &w.install,
        build: &build,
    };
    w.engine
        .install(t, &w.catalog, "voices", None, &noop)
        .unwrap();
    let plan = w
        .engine
        .extra_plan(t, &w.catalog, "voices", "local-voices")
        .unwrap();
    assert!(plan.enough_space, "{plan:?}");
    let cancel = AtomicBool::new(false);
    let log = |l: &str| eprintln!("  | {l}");
    w.engine
        .install_extra(t, &w.catalog, "voices", "local-voices", &log, &cancel)
        .unwrap();
    let st = w.engine.state(t).unwrap();
    let rec = &st.mods["voices"].extras[0];
    let py = rec.dir.join("venv").join("Scripts").join("python.exe");
    let out = std::process::Command::new(&py)
        .args([
            "-c",
            "import six, sys; print(six.__version__, sys.version_info[:2])",
        ])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        said.contains("1.17.0") && said.contains("(3, 12)"),
        "{said}"
    );
    assert!(rec.dir.join("server.py").is_file());
    assert!(rec.dir.join("piper/en_US-amy-medium.onnx.json").is_file());
    let ini_path = w.install.exe_dir().join("mods/Voices.ini");
    let ini = fs::read_to_string(&ini_path).unwrap();
    assert!(ini.contains("engine = local"), "{ini}");
    assert!(
        ini.contains(&format!("home = {}", rec.dir.display())),
        "{ini}"
    );

    let dir = rec.dir.clone();
    w.engine.uninstall(t, "voices", false).unwrap();
    assert!(!dir.exists());
    let ini = fs::read_to_string(&ini_path).unwrap_or_default();
    assert!(!ini.contains("engine = local"), "{ini}");
}
