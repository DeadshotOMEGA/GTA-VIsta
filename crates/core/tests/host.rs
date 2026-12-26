//! ViceHook mods on VISE's own ViceHook: while VISE is on, they run from its plugins folder and
//! ViceHook itself stays off; once VISE goes, they move back. Fake build folders only.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use aviary_core::catalog::{Catalog, CatalogMod, Trust, default_builds};
use aviary_core::config::{Install, Origin};
use aviary_core::crypto::sha256_file;
use aviary_core::engine::{Action, Engine, PlanWarning, ProcessProbe, Target};
use aviary_core::model::*;
use aviary_core::net::{Net, file_url};
use aviary_core::paths::DataDirs;

struct NoGame;
impl ProcessProbe for NoGame {
    fn running(&self, _: &[String]) -> Vec<String> {
        vec![]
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
        released: "2026-12-19".into(),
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
    name: &str,
    kind: ModKind,
    claims: &[&str],
    requires: &[(&str, Option<&str>)],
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
            name: name.into(),
            author: "test".into(),
            homepage: format!("https://github.com/test/{id}"),
            license: "MIT".into(),
            kind,
            category: vec![],
            summary: text("test mod"),
            description: Text::new(),
            how_to_use: Text::new(),
            images: vec![],
            claims: Claims {
                files: claims.iter().map(|s| s.to_string()).collect(),
                hotkeys: vec![],
            },
            requires: requires
                .iter()
                .map(|(r, min)| Requirement {
                    id: (*r).into(),
                    min: min.map(String::from),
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
    build: BuildDef,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let exe = root.join("Builds/Larp/bin/larp.exe");
        fs::create_dir_all(exe.parent().unwrap().join("mods")).unwrap();
        fs::write(&exe, b"fake exe").unwrap();
        let z = root.join("zips");
        fs::create_dir_all(&z).unwrap();

        let vh = zip(
            &z.join("vicehook.zip"),
            &[
                ("bin/ViceHook.dll", b"vicehook 0.20"),
                ("bin/ViceMenu.asi", b"vicemenu"),
            ],
        );
        let mut vise_v = version(
            "0.9.0",
            zip(
                &z.join("vise.zip"),
                &[
                    ("xinput1_4.dll", b"vise loader"),
                    ("vise_core.dll", b"vise core"),
                    ("ViceHook.dll", b"vise bridge"),
                    ("plugins/vise-menu.asi", b"vise menu"),
                ],
            ),
            &[
                ("xinput1_4.dll", "{exe}/"),
                ("vise_core.dll", "{exe}/"),
                ("ViceHook.dll", "{exe}/"),
                ("plugins/*.asi", "{exe}/plugins/"),
            ],
            &[],
        );
        vise_v.provides = vec![Provide {
            id: "vicehook".into(),
            version: "0.17.0".into(),
            plugins: "{exe}/plugins/".into(),
        }];
        let kero = |v: &str, n: &str| {
            zip(
                &z.join(format!("kerosene-{v}.zip")),
                &[
                    ("Kerosene.asi", format!("kerosene {v}").as_bytes()),
                    ("Kerosene/settings.json", b"{\"default\":1}"),
                    ("Kerosene/themes/dark.json", n.as_bytes()),
                ],
            )
        };
        let kero_rules: &[(&str, &str)] = &[
            ("Kerosene.asi", "{mods}/"),
            ("Kerosene/**", "{mods}/Kerosene/"),
        ];
        let catalog = Catalog {
            builds: default_builds(),
            mods: vec![
                entry(
                    "vicehook",
                    "ViceHook",
                    ModKind::Framework,
                    &["{mods}/ViceHook.dll"],
                    &[],
                    vec![version(
                        "0.20.0",
                        vh,
                        &[
                            ("bin/ViceHook.dll", "{mods}/"),
                            ("bin/ViceMenu.asi", "{mods}/"),
                        ],
                        &[],
                    )],
                ),
                entry(
                    "vise",
                    "VISE",
                    ModKind::Framework,
                    &["{exe}/xinput1_4.dll", "{exe}/vise_core.dll"],
                    &[],
                    vec![vise_v],
                ),
                entry(
                    "kerosene",
                    "Kerosene",
                    ModKind::Mod,
                    &[],
                    &[("vicehook", None)],
                    vec![
                        version(
                            "1.0.0",
                            kero("1.0.0", "dark 1"),
                            kero_rules,
                            &["{mods}/Kerosene/settings.json"],
                        ),
                        version(
                            "1.1.0",
                            kero("1.1.0", "dark 2"),
                            kero_rules,
                            &["{mods}/Kerosene/settings.json"],
                        ),
                    ],
                ),
                entry(
                    "turf",
                    "Turf",
                    ModKind::Mod,
                    &[],
                    &[("vicehook", Some("0.14.0"))],
                    vec![version(
                        "1.0.0",
                        zip(&z.join("turf.zip"), &[("Turf.asi", b"turf")]),
                        &[("Turf.asi", "{mods}/")],
                        &[],
                    )],
                ),
                entry(
                    "new-api",
                    "NewApi",
                    ModKind::Mod,
                    &[],
                    &[("vicehook", Some("0.20.0"))],
                    vec![version(
                        "1.0.0",
                        zip(&z.join("newapi.zip"), &[("NewApi.asi", b"new")]),
                        &[("NewApi.asi", "{mods}/")],
                        &[],
                    )],
                ),
                entry(
                    "hud-dll",
                    "HudDll",
                    ModKind::Mod,
                    &[],
                    &[("vicehook", None)],
                    vec![version(
                        "1.0.0",
                        zip(
                            &z.join("huddll.zip"),
                            &[("Hud.dll", b"hud"), ("Hud.ini", b"[hud]")],
                        ),
                        &[("Hud.dll", "{mods}/"), ("Hud.ini", "{mods}/")],
                        &[],
                    )],
                ),
                entry(
                    "luau-thing",
                    "LuauThing",
                    ModKind::Mod,
                    &[],
                    &[("vise", None)],
                    vec![version(
                        "1.0.0",
                        zip(&z.join("luau.zip"), &[("thing.luau", b"print(1)")]),
                        &[("thing.luau", "{exe}/scripts/")],
                        &[],
                    )],
                ),
            ],
            problems: vec![],
            offline: false,
            generated: None,
        };
        let engine = Engine::new(
            DataDirs::new(root.join("gtavista-home")),
            Arc::new(Net::new().unwrap()),
            Arc::new(NoGame),
        );
        let install = Install {
            id: Install::id_for(&exe),
            build_id: "larpcity".into(),
            exe,
            label: "Larp".into(),
            origin: Origin::Manual,
            mods_dir: None,
            version: None,
        };
        let build = catalog.build("larpcity").unwrap().clone();
        World {
            _tmp: tmp,
            root,
            engine,
            catalog,
            install,
            build,
        }
    }

    fn t(&self) -> Target<'_> {
        Target {
            install: &self.install,
            build: &self.build,
        }
    }

    fn bin(&self) -> PathBuf {
        self.install.exe_dir()
    }

    fn install(&self, key: &str) -> aviary_core::engine::Report {
        self.engine
            .install(self.t(), &self.catalog, key, None, &noop)
            .unwrap()
    }

    fn on(&self, key: &str) -> bool {
        self.engine.state(self.t()).unwrap().mods[key].enabled
    }
}

fn noop(_: u64, _: Option<u64>) {}

#[test]
fn vicehook_mods_move_onto_vise_and_vicehook_goes_off() {
    let w = World::new();
    w.install("kerosene");
    let bin = w.bin();
    fs::write(bin.join("mods/Mine.asi"), b"placed by hand").unwrap();
    assert!(bin.join("mods/ViceHook.dll").is_file());
    assert!(bin.join("mods/Kerosene.asi").is_file());

    let plan = w
        .engine
        .plan_install(w.t(), &w.catalog, "luau-thing", None)
        .unwrap();
    let keys: Vec<&str> = plan.steps.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["vise", "luau-thing"]);
    assert!(plan.warnings.contains(&PlanWarning::Host {
        host: "VISE".into(),
        helper: "ViceHook".into(),
        mods: vec!["Kerosene".into()],
        off: Some("ViceHook".into()),
        own: vec![],
        loose: vec!["Mine.asi".into()],
    }));

    let r = w.install("luau-thing");
    assert_eq!(r.moved_on["VISE"], ["Kerosene"]);
    assert!(r.done.contains(&"off:vicehook".to_string()));
    // Kerosene and its folder are in VISE's plugins folder; the mods folder holds only ViceHook, off.
    assert_eq!(
        fs::read(bin.join("plugins/Kerosene.asi")).unwrap(),
        b"kerosene 1.1.0"
    );
    assert!(bin.join("plugins/Kerosene/themes/dark.json").is_file());
    assert!(!bin.join("mods/Kerosene.asi").exists());
    assert!(!bin.join("mods/Kerosene").exists());
    assert!(!bin.join("mods/ViceHook.dll").exists());
    assert!(bin.join("mods/ViceHook.dll.off").is_file());
    assert_eq!(fs::read(bin.join("ViceHook.dll")).unwrap(), b"vise bridge");
    let s = w.engine.state(w.t()).unwrap();
    let h = s.mods["kerosene"].host.as_ref().unwrap();
    assert_eq!((h.key.as_str(), h.helper.as_str()), ("vise", "vicehook"));
    assert!(!w.on("vicehook"));

    // Nothing is out of place for repair.
    assert!(w.engine.repair(w.t()).unwrap().problems.is_empty());
}

#[test]
fn a_vicehook_mod_installed_while_vise_is_on_needs_no_vicehook() {
    let w = World::new();
    w.install("vise");
    let plan = w
        .engine
        .plan_install(w.t(), &w.catalog, "turf", None)
        .unwrap();
    let keys: Vec<&str> = plan.steps.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["turf"]);
    assert!(plan.warnings.contains(&PlanWarning::Host {
        host: "VISE".into(),
        helper: "ViceHook".into(),
        mods: vec!["Turf".into()],
        off: None,
        own: vec![],
        loose: vec![],
    }));
    w.install("turf");
    let bin = w.bin();
    assert!(bin.join("plugins/Turf.asi").is_file());
    assert!(!bin.join("mods/Turf.asi").exists());
    assert!(!w.engine.state(w.t()).unwrap().mods.contains_key("vicehook"));

    // ViceHook itself cannot come in beside VISE.
    let p = w
        .engine
        .plan_install(w.t(), &w.catalog, "vicehook", None)
        .unwrap();
    assert!(p.blocked.unwrap().contains("VISE is on"));

    // A mod that needs a newer ViceHook than VISE's own is refused, with the reason.
    let p = w
        .engine
        .plan_install(w.t(), &w.catalog, "new-api", None)
        .unwrap();
    assert!(p.blocked.unwrap().contains("0.20.0 or newer"));
}

#[test]
fn a_mod_with_a_dll_in_the_mods_folder_stays_there() {
    let w = World::new();
    w.install("vise");
    w.install("hud-dll");
    let bin = w.bin();
    assert!(bin.join("mods/Hud.dll").is_file());
    assert!(bin.join("mods/Hud.ini").is_file());
    assert!(!bin.join("plugins/Hud.dll").exists());
    assert!(
        w.engine.state(w.t()).unwrap().mods["hud-dll"]
            .host
            .is_none()
    );
}

#[test]
fn switching_vise_off_and_on_again() {
    let w = World::new();
    w.install("kerosene");
    w.install("vise");
    w.install("luau-thing");
    let bin = w.bin();
    assert!(bin.join("plugins/Kerosene.asi").is_file());

    // VISE off: Kerosene goes back to ViceHook, which comes on; what needs VISE itself goes off.
    let err = w
        .engine
        .set_enabled(w.t(), "vise", false, false, &[])
        .unwrap_err();
    assert!(err.to_string().contains("LUAU-THING") || err.to_string().contains("LuauThing"));
    assert!(!err.to_string().contains("Kerosene"));
    let r = w
        .engine
        .set_enabled(w.t(), "vise", false, true, &[])
        .unwrap();
    assert_eq!(r.moved_back, ["Kerosene"]);
    assert!(w.on("kerosene") && w.on("vicehook") && !w.on("luau-thing"));
    assert!(bin.join("mods/Kerosene.asi").is_file());
    assert!(bin.join("mods/Kerosene/settings.json").is_file());
    assert!(bin.join("mods/ViceHook.dll").is_file());
    assert!(!bin.join("plugins/Kerosene.asi").exists());
    assert!(!bin.join("plugins/Kerosene.asi.off").exists());

    // VISE on again: Kerosene moves over and ViceHook goes off.
    let r = w
        .engine
        .set_enabled(w.t(), "vise", true, false, &[])
        .unwrap();
    assert_eq!(r.moved_on["VISE"], ["Kerosene"]);
    assert!(!w.on("vicehook"));
    assert!(bin.join("plugins/Kerosene.asi").is_file());

    // ViceHook cannot come on while VISE is on.
    let err = w
        .engine
        .set_enabled(w.t(), "vicehook", true, false, &[])
        .unwrap_err();
    assert!(err.to_string().contains("VISE is on"));

    // Kerosene off and on again while VISE is on: it stays on VISE.
    w.engine
        .set_enabled(w.t(), "kerosene", false, false, &[])
        .unwrap();
    assert!(bin.join("plugins/Kerosene.asi.off").is_file());
    let r = w
        .engine
        .set_enabled(w.t(), "kerosene", true, false, &[])
        .unwrap();
    assert!(r.moved_on.is_empty() && r.moved_back.is_empty());
    assert!(bin.join("plugins/Kerosene.asi").is_file());
    assert!(!w.on("vicehook"));
}

#[test]
fn a_mod_that_only_ran_on_vise_goes_off_with_it_and_brings_it_back() {
    let w = World::new();
    w.install("vise");
    w.install("turf");
    let bin = w.bin();
    // No ViceHook installed: Turf has nothing else to run on.
    let err = w
        .engine
        .set_enabled(w.t(), "vise", false, false, &[])
        .unwrap_err();
    assert!(err.to_string().contains("Turf"));
    w.engine
        .set_enabled(w.t(), "vise", false, true, &[])
        .unwrap();
    assert!(!w.on("turf"));
    assert!(bin.join("plugins/Turf.asi.off").is_file());
    // Switched on again, it brings VISE back on.
    w.engine
        .set_enabled(w.t(), "turf", true, false, &[])
        .unwrap();
    assert!(w.on("turf") && w.on("vise"));
    assert!(bin.join("plugins/Turf.asi").is_file());
}

#[test]
fn a_switched_off_vicehook_mod_moves_when_switched_on() {
    let w = World::new();
    w.install("kerosene");
    w.engine
        .set_enabled(w.t(), "kerosene", false, false, &[])
        .unwrap();
    w.install("vise");
    let bin = w.bin();
    // Off, it stays where it is.
    assert!(bin.join("mods/Kerosene.asi.off").is_file());
    let r = w
        .engine
        .set_enabled(w.t(), "kerosene", true, false, &[])
        .unwrap();
    assert_eq!(r.moved_on["VISE"], ["Kerosene"]);
    assert!(bin.join("plugins/Kerosene.asi").is_file());
    assert!(!bin.join("mods/Kerosene.asi.off").exists());
    // ViceHook was not switched on on the way.
    assert!(bin.join("mods/ViceHook.dll.off").is_file());
}

#[test]
fn removing_vise_puts_vicehook_mods_back_or_takes_them_along() {
    // ViceHook installed: Kerosene goes back to it.
    let w = World::new();
    w.install("kerosene");
    w.install("vise");
    let r = w.engine.uninstall(w.t(), "vise", false).unwrap();
    assert_eq!(r.moved_back, ["Kerosene"]);
    let bin = w.bin();
    assert!(w.on("kerosene") && w.on("vicehook"));
    assert!(bin.join("mods/Kerosene.asi").is_file());
    assert!(bin.join("mods/ViceHook.dll").is_file());
    assert!(!bin.join("plugins").exists());
    assert!(!bin.join("ViceHook.dll").exists());

    // No ViceHook installed: Turf only ran on VISE, so it goes with it.
    let w = World::new();
    w.install("vise");
    w.install("turf");
    let err = w.engine.uninstall(w.t(), "vise", false).unwrap_err();
    assert!(err.to_string().contains("Turf"));
    w.engine.uninstall(w.t(), "vise", true).unwrap();
    assert!(w.engine.state(w.t()).unwrap().mods.is_empty());
}

#[test]
fn updating_a_mod_on_vise_keeps_its_settings() {
    let w = World::new();
    w.engine
        .install(w.t(), &w.catalog, "kerosene", Some("1.0.0"), &noop)
        .unwrap();
    w.install("vise");
    let bin = w.bin();
    fs::write(bin.join("plugins/Kerosene/settings.json"), b"{\"mine\":1}").unwrap();
    let r = w
        .engine
        .update(w.t(), &w.catalog, "kerosene", None, &noop)
        .unwrap();
    // Updated where it runs: nothing moved, as far as the player can tell.
    assert!(r.moved_back.is_empty() && r.moved_on.is_empty());
    assert_eq!(
        fs::read(bin.join("plugins/Kerosene.asi")).unwrap(),
        b"kerosene 1.1.0"
    );
    assert_eq!(
        fs::read(bin.join("plugins/Kerosene/settings.json")).unwrap(),
        b"{\"mine\":1}"
    );
    assert_eq!(
        fs::read(bin.join("plugins/Kerosene/themes/dark.json")).unwrap(),
        b"dark 2"
    );
    assert!(!bin.join("mods/Kerosene.asi").exists());
    let s = w.engine.state(w.t()).unwrap();
    assert_eq!(s.mods["kerosene"].version, "1.1.0");
    assert!(s.mods["kerosene"].host.is_some());
}

#[test]
fn someone_elses_file_in_the_plugins_folder_is_set_aside_and_put_back() {
    let w = World::new();
    let bin = w.bin();
    fs::create_dir_all(bin.join("plugins")).unwrap();
    fs::write(bin.join("plugins/Turf.asi"), b"a hand-placed turf").unwrap();
    w.install("turf");
    let r = w.install("vise");
    assert_eq!(r.moved_on["VISE"], ["Turf"]);
    assert_eq!(fs::read(bin.join("plugins/Turf.asi")).unwrap(), b"turf");
    w.engine.uninstall(w.t(), "turf", false).unwrap();
    assert_eq!(
        fs::read(bin.join("plugins/Turf.asi")).unwrap(),
        b"a hand-placed turf"
    );
}

#[test]
fn safe_mode_and_lists_keep_mods_on_vise() {
    let w = World::new();
    w.install("kerosene");
    w.install("vise");
    w.engine.safe_mode_on(w.t()).unwrap();
    w.engine.safe_mode_off(w.t()).unwrap();
    let bin = w.bin();
    assert!(bin.join("plugins/Kerosene.asi").is_file());
    assert!(w.on("kerosene") && w.on("vise") && !w.on("vicehook"));

    // A list with only Kerosene: VISE goes off, so Kerosene goes back to ViceHook.
    w.engine
        .save_list(w.t(), "Only Kerosene", Some(vec!["kerosene".into()]))
        .unwrap();
    let r = w.engine.switch_list(w.t(), "Only Kerosene").unwrap();
    assert!(r.moved_back.contains(&"Kerosene".to_string()));
    assert!(w.on("kerosene") && w.on("vicehook") && !w.on("vise"));
    assert!(bin.join("mods/Kerosene.asi").is_file());
}

#[test]
fn everything_out_again_leaves_the_folder_as_it_was() {
    let w = World::new();
    let builds = w.root.join("Builds");
    let before = snapshot(&builds);
    w.install("kerosene");
    w.install("luau-thing");
    w.install("turf");
    w.engine
        .set_enabled(w.t(), "vise", false, true, &[])
        .unwrap();
    w.engine
        .set_enabled(w.t(), "turf", true, false, &[])
        .unwrap();
    for k in ["luau-thing", "turf", "kerosene", "vise", "vicehook"] {
        if w.engine.state(w.t()).unwrap().mods.contains_key(k) {
            w.engine.uninstall(w.t(), k, true).unwrap();
        }
    }
    assert!(w.engine.state(w.t()).unwrap().mods.is_empty());
    assert_eq!(snapshot(&builds), before);
    let _ = Action::Nothing;
}

/// A state written by aVIary 0.1.6: no fingerprints, no copies of helpers, VISE without its bridge.
fn as_before_0_1_7(w: &World) {
    let p = w
        .root
        .join("gtavista-home/state")
        .join(format!("{}.json", w.install.id));
    let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
    for m in v["mods"].as_object_mut().unwrap().values_mut() {
        let m = m.as_object_mut().unwrap();
        for k in ["spec", "provides", "host", "off_for"] {
            m.remove(k);
        }
    }
    fs::write(&p, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
}

fn old_vise(w: &mut World) -> ModVersion {
    let vise = w.catalog.mods.iter_mut().find(|m| m.key == "vise").unwrap();
    let new = vise.entry.versions[0].clone();
    let old = &mut vise.entry.versions[0];
    old.provides.clear();
    old.install.retain(|r| r.from != "ViceHook.dll");
    new
}

#[test]
fn upgrading_from_0_1_6_moves_vicehook_mods_onto_vise() {
    let mut w = World::new();
    let new_vise = old_vise(&mut w);
    w.install("kerosene");
    w.install("turf");
    w.engine
        .set_enabled(w.t(), "turf", false, false, &[])
        .unwrap();
    w.install("luau-thing");
    let bin = w.bin();
    // 0.1.6: both on side by side, no bridge.
    assert!(bin.join("mods/ViceHook.dll").is_file() && bin.join("mods/Kerosene.asi").is_file());
    assert!(!bin.join("ViceHook.dll").exists());
    as_before_0_1_7(&w);

    // Nothing changed in the list: a refresh only notes the fingerprints and moves no file.
    let before = snapshot(&w.root.join("Builds"));
    let r = w
        .engine
        .refresh_installed(w.t(), &w.catalog, &noop)
        .unwrap();
    assert!(r.refreshed.is_empty());
    assert_eq!(snapshot(&w.root.join("Builds")), before);
    assert!(
        w.engine
            .state(w.t())
            .unwrap()
            .mods
            .values()
            .all(|m| m.spec.is_some())
    );

    // The list now gives VISE 0.9.0 its bridge: VISE is placed again and the ViceHook mods move.
    w.catalog
        .mods
        .iter_mut()
        .find(|m| m.key == "vise")
        .unwrap()
        .entry
        .versions[0] = new_vise;
    let r = w
        .engine
        .refresh_installed(w.t(), &w.catalog, &noop)
        .unwrap();
    assert_eq!(r.refreshed, ["VISE"]);
    assert_eq!(r.moved_on["VISE"], ["Kerosene"]);
    assert_eq!(fs::read(bin.join("ViceHook.dll")).unwrap(), b"vise bridge");
    assert!(bin.join("plugins/Kerosene.asi").is_file());
    assert!(bin.join("mods/ViceHook.dll.off").is_file());
    // The one that was off stays off, where it was, and moves once switched on.
    assert!(!w.on("turf") && bin.join("mods/Turf.asi.off").is_file());
    w.engine
        .set_enabled(w.t(), "turf", true, false, &[])
        .unwrap();
    assert!(bin.join("plugins/Turf.asi").is_file());
    // A second refresh has nothing to do.
    let r = w
        .engine
        .refresh_installed(w.t(), &w.catalog, &noop)
        .unwrap();
    assert!(r.refreshed.is_empty() && r.moved_on.is_empty());
    assert!(w.engine.repair(w.t()).unwrap().problems.is_empty());
}

#[test]
fn an_old_record_missing_a_file_the_list_added_gets_it() {
    let mut w = World::new();
    // ViceHook 0.20.0 as first listed, without ViceMenu.asi.
    let vh = w
        .catalog
        .mods
        .iter_mut()
        .find(|m| m.key == "vicehook")
        .unwrap();
    let full = vh.entry.versions[0].clone();
    vh.entry.versions[0]
        .install
        .retain(|r| r.from != "bin/ViceMenu.asi");
    w.engine
        .install(w.t(), &w.catalog, "vicehook", None, &noop)
        .unwrap();
    w.engine.set_pinned(w.t(), "vicehook", true).unwrap();
    as_before_0_1_7(&w);
    let bin = w.bin();
    assert!(!bin.join("mods/ViceMenu.asi").exists());
    w.catalog
        .mods
        .iter_mut()
        .find(|m| m.key == "vicehook")
        .unwrap()
        .entry
        .versions[0] = full;
    let r = w
        .engine
        .refresh_installed(w.t(), &w.catalog, &noop)
        .unwrap();
    assert_eq!(r.refreshed, ["ViceHook"]);
    assert!(bin.join("mods/ViceMenu.asi").is_file());
    // Kept at its version on purpose before, still kept.
    assert!(w.engine.state(w.t()).unwrap().pinned.contains("vicehook"));
}

/// Reported on 0.1.7: with VISE on, "Update" on ViceHook (off while VISE is on), and so "Update all",
/// failed with "VISE is on and brings its own ViceHook".
#[test]
fn a_helper_that_is_off_for_vise_can_be_updated() {
    let mut w = World::new();
    w.install("kerosene");
    w.install("vise");
    assert!(!w.on("vicehook"));
    let bin = w.bin();
    // A newer ViceHook in the list.
    let z = w.root.join("zips");
    let vh21 = zip(
        &z.join("vicehook-0.21.zip"),
        &[
            ("bin/ViceHook.dll", b"vicehook 0.21"),
            ("bin/ViceMenu.asi", b"vicemenu 0.21"),
        ],
    );
    let vh = w
        .catalog
        .mods
        .iter_mut()
        .find(|m| m.key == "vicehook")
        .unwrap();
    let mut v = vh.entry.versions[0].clone();
    v.version = "0.21.0".into();
    v.asset = vh21;
    vh.entry.versions.push(v);

    w.engine
        .update(w.t(), &w.catalog, "vicehook", None, &noop)
        .unwrap();
    let st = w.engine.state(w.t()).unwrap();
    let m = &st.mods["vicehook"];
    assert_eq!(m.version, "0.21.0");
    // Still off, still because of VISE; Kerosene stays on VISE.
    assert!(!m.enabled && m.off_for.as_deref() == Some("vise"));
    assert_eq!(
        fs::read(bin.join("mods/ViceHook.dll.off")).unwrap(),
        b"vicehook 0.21"
    );
    assert!(bin.join("plugins/Kerosene.asi").is_file());
    assert_eq!(fs::read(bin.join("ViceHook.dll")).unwrap(), b"vise bridge");
    // VISE itself updated too ("Update all"): everything stays where it runs.
    let vise = w.catalog.mods.iter_mut().find(|m| m.key == "vise").unwrap();
    let mut v = vise.entry.versions[0].clone();
    v.version = "0.9.1".into();
    vise.entry.versions.push(v);
    w.engine
        .update(w.t(), &w.catalog, "vise", None, &noop)
        .unwrap();
    assert!(w.on("vise") && !w.on("vicehook"));
    assert!(bin.join("plugins/Kerosene.asi").is_file());
    assert!(!bin.join("mods/ViceHook.dll").exists());
    assert!(w.engine.repair(w.t()).unwrap().problems.is_empty());
    // And it comes back on, at its new version, when VISE goes.
    w.engine
        .set_enabled(w.t(), "vise", false, true, &[])
        .unwrap();
    assert!(w.on("vicehook"));
    assert_eq!(
        fs::read(bin.join("mods/ViceHook.dll")).unwrap(),
        b"vicehook 0.21"
    );
    assert!(bin.join("mods/Kerosene.asi").is_file());
    // Installing ViceHook fresh while VISE is on is still refused, with a reason.
    let w2 = World::new();
    w2.install("vise");
    let p = w2
        .engine
        .plan_install(w2.t(), &w2.catalog, "vicehook", None)
        .unwrap();
    assert!(p.blocked.unwrap().contains("brings its own"));
}

/// VIctory Bogdy ships its own ViceHook.dll and Bogdy Menu in its mods folder. VISE's README: they must
/// be off while VISE is on, or two ViceHooks run.
#[test]
fn a_build_s_own_vicehook_goes_off_while_vise_is_on() {
    let w = World::new();
    let bin = w.bin();
    fs::write(bin.join("mods/ViceHook.dll"), b"bogdy vicehook").unwrap();
    fs::write(bin.join("mods/BogdyMenu.asi"), b"bogdy menu").unwrap();
    let before = snapshot(&w.root.join("Builds"));

    // Said before.
    let plan = w
        .engine
        .plan_install(w.t(), &w.catalog, "vise", None)
        .unwrap();
    assert!(plan.warnings.contains(&PlanWarning::Host {
        host: "VISE".into(),
        helper: "ViceHook".into(),
        mods: vec![],
        off: None,
        own: vec!["ViceHook.dll".into()],
        loose: vec!["BogdyMenu.asi".into()],
    }));
    let r = w.install("vise");
    assert_eq!(r.foreign_off, ["ViceHook.dll"]);
    assert_eq!(
        fs::read(bin.join("mods/ViceHook.dll.off")).unwrap(),
        b"bogdy vicehook"
    );
    assert!(!bin.join("mods/ViceHook.dll").exists());
    assert_eq!(fs::read(bin.join("ViceHook.dll")).unwrap(), b"vise bridge");
    // My mods shows it as switched off; switching it on by hand says why not.
    let f = w.engine.foreign(w.t()).unwrap();
    assert!(f.iter().any(|f| f.name == "ViceHook.dll" && !f.enabled));
    let e = w
        .engine
        .set_foreign_enabled(w.t(), "{mods}/ViceHook.dll", true)
        .unwrap_err();
    assert!(e.to_string().contains("VISE is on"), "{e}");
    // A ViceHook mod installed now runs on VISE, and needs no ViceHook.
    w.install("kerosene");
    assert!(bin.join("plugins/Kerosene.asi").is_file());
    assert!(!w.engine.state(w.t()).unwrap().mods.contains_key("vicehook"));

    // VISE off: Bogdy's own comes back, and Kerosene, with nothing else to run on, goes off.
    let r = w
        .engine
        .set_enabled(w.t(), "vise", false, true, &[])
        .unwrap();
    assert_eq!(r.foreign_on, ["ViceHook.dll"]);
    assert_eq!(
        fs::read(bin.join("mods/ViceHook.dll")).unwrap(),
        b"bogdy vicehook"
    );
    // On again, off again.
    w.engine
        .set_enabled(w.t(), "vise", true, false, &[])
        .unwrap();
    assert!(bin.join("mods/ViceHook.dll.off").is_file());
    // Removing everything leaves the folder as it was, Bogdy's files on.
    w.engine.uninstall(w.t(), "vise", true).unwrap();
    assert_eq!(snapshot(&w.root.join("Builds")), before);
    let st = w.engine.state(w.t()).unwrap();
    assert!(st.foreign_off_for.is_empty() && st.foreign_disabled.is_empty());
}

#[test]
fn vise_installed_by_0_1_8_switches_the_build_s_own_vicehook_off_at_start() {
    let w = World::new();
    let bin = w.bin();
    fs::write(bin.join("mods/ViceHook.dll"), b"bogdy vicehook").unwrap();
    w.install("vise");
    // As 0.1.8 left it: the record does not know ViceHook's files, Bogdy's copy is on.
    let p = w
        .root
        .join("gtavista-home/state")
        .join(format!("{}.json", w.install.id));
    let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
    v["mods"]["vise"]["provides"][0]
        .as_object_mut()
        .unwrap()
        .remove("files");
    v.as_object_mut().unwrap().remove("foreign_off_for");
    v["foreign_disabled"] = serde_json::json!([]);
    fs::write(&p, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    fs::rename(
        bin.join("mods/ViceHook.dll.off"),
        bin.join("mods/ViceHook.dll"),
    )
    .unwrap();

    let r = w
        .engine
        .refresh_installed(w.t(), &w.catalog, &noop)
        .unwrap();
    assert_eq!(r.foreign_off, ["ViceHook.dll"]);
    assert!(bin.join("mods/ViceHook.dll.off").is_file());
    let r = w
        .engine
        .refresh_installed(w.t(), &w.catalog, &noop)
        .unwrap();
    assert!(r.foreign_off.is_empty());
}
