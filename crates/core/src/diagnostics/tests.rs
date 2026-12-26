//! Tests for local-only checks.

use super::*;
use crate::engine::{Engine, SystemProbe};
use crate::net::Net;
use crate::paths::{DataDirs, data_home};
use std::sync::Arc;

pub(super) fn runtime() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .join("app/src-tauri/resources/diagnostics")
}

#[test]
#[ignore = "Explicit read-only inspection of active VISE runner with disposable report storage"]
fn local_reports() {
    let temp = tempfile::tempdir().unwrap();
    let dirs = DataDirs::new(data_home());
    let config = serde_json::from_slice(&fs::read(dirs.config_file()).unwrap()).unwrap();
    let engine = Engine::new(
        dirs.clone(),
        Arc::new(Net::new().unwrap()),
        Arc::new(SystemProbe),
    );
    let session = Session {
        dirs,
        config,
        engine,
    };
    let id = &session.install(None).unwrap().id;
    let mut service = Inspector::open(&session, id, runtime()).unwrap();
    service.store = temp.path().join("diagnostics").join("test-game");
    let stop = AtomicBool::new(false);
    let initial = service.results();
    println!(
        "Ready: {:?}, {:?}, {:?}, scripts {}",
        initial.build,
        initial.vise,
        initial.unavailable,
        initial.eligible.len()
    );
    let first = service
        .run(
            Operation::One(service.eligible[0].clone()),
            &stop,
            &|_, _| {},
        )
        .unwrap();
    assert_eq!(first.scripts.len(), 1);
    let batch = service.run(Operation::All, &stop, &|_, _| {}).unwrap();
    println!(
        "Script results: {:?}",
        batch
            .scripts
            .iter()
            .map(|r| (&r.path, &r.status, r.findings.len()))
            .collect::<Vec<_>>()
    );
    let mut result = service.run(Operation::Doctor, &stop, &|_, _| {}).unwrap();
    let d = result.doctor.as_ref().unwrap();
    assert!(!d.stale);
    assert!(result.scripts.iter().all(|r| !r.stale));
    assert_eq!(result.eligible.len(), result.scripts.len());
    assert!(
        !fs::read_to_string(service.store.join("scripts.json"))
            .unwrap()
            .contains("math.floor(os.clock()")
    );
    println!(
        "Doctor: {} ok, {} warnings, {} errors.",
        d.ok, d.warnings, d.errors
    );
    result.install_id = "example".into();
    println!("{}", serde_json::to_string(&result).unwrap());
}

use crate::config::{Install, Origin};
use serde_json::json;

struct Fixture {
    _temp: tempfile::TempDir,
    session: Session,
    id: String,
    root: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        // The bundled validator resolves Windows 8.3 aliases in the CI temp path.
        let resolved = temp.path().canonicalize().unwrap();
        let dir = resolved.to_str().unwrap();
        let root = Path::new(dir.strip_prefix(r"\\?\").unwrap_or(dir)).join("Runner with spaces");
        for folder in [
            "scripts/lib",
            "scripts/examples",
            "scripts/.disabled",
            "mods",
            "plugins",
            "profiles",
            "tools",
        ] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        for (file, data) in [
            ("vodka.exe", "fixture"),
            ("scripts/Alpha.luau", "local x = 42\n"),
            ("scripts/Bravo.luau", "local z = os.clock()\n"),
            ("scripts/Off.luau.off", "error('disabled')"),
            ("scripts/.disabled/Skip.luau", ""),
            ("scripts/lib/helper.luau", "return true"),
            ("scripts/examples/Demo.luau", ""),
            ("tools/vise-manage.py", "raise SystemExit(99)"),
            ("tools/validate-luau-scripts.py", "raise SystemExit(99)"),
            ("scripts/evil.py", "raise SystemExit(99)"),
            ("mods/foreign.luau", ""),
            ("plugins/foreign.luau", ""),
        ] {
            fs::write(root.join(file), data).unwrap();
        }
        let exe = root.join("vodka.exe");
        let home = temp.path().join("local");
        fs::create_dir(&home).unwrap();
        let dirs = DataDirs::new(home);
        let mut session = Session {
            config: Default::default(),
            engine: Engine::new(
                dirs.clone(),
                Arc::new(Net::new().unwrap()),
                Arc::new(SystemProbe),
            ),
            dirs,
        };
        let id = session.config.upsert_install(Install {
            id: Install::id_for(&exe),
            build_id: "vodka".into(),
            exe,
            label: "Test".into(),
            origin: Origin::AmericasLauncher,
            mods_dir: None,
            version: None,
        });
        let world = Self {
            _temp: temp,
            session,
            id,
            root,
        };
        world.version("0.9.0");
        world
    }
    fn version(&self, v: &str) {
        let bundle = json!({"schema":"vise.bundle_manifest.v1","version":v,"target_build":"1.0.2.1","vicehook_abi":"0.17.0","compat_libraries":["ViceHook.dll"]});
        fs::write(self.root.join("vise-bundle.json"), bundle.to_string()).unwrap();
    }
    fn service(&self) -> Inspector {
        Inspector::open(&self.session, &self.id, runtime()).unwrap()
    }
}
#[test]
fn exact_enabled_script_inventory_is_scoped_to_the_selected_game() {
    let f = Fixture::new();
    let mut s = f.service();
    assert_eq!(
        s.eligible,
        ["{exe}/scripts/Alpha.luau", "{exe}/scripts/Bravo.luau"]
    );
    for token in [
        "{exe}/scripts/../mods/foreign.luau",
        "{exe}/scripts/lib/helper.luau",
        "{exe}/scripts/Off.luau",
        "{exe}/scripts/evil.py",
        "C:/other.luau",
    ] {
        assert!(s.source(token).is_err());
    }
    assert!(Inspector::open(&f.session, "other", runtime()).is_err());
    assert!(!s.store.exists());
    s.build = Some("9.9.9.9".into());
    assert!(s.results().unavailable.is_some());
    f.version("1.1.0");
    assert!(f.service().results().unavailable.is_some());
}

#[test]
fn integrity_missing_or_unexpected_resource_disables_checks() {
    let f = Fixture::new();
    let mut service = f.service();
    service.resources = f.root.join("tools");
    assert!(service.results().unavailable.is_some());
    service.resources = f.root.join("missing");
    assert!(
        service
            .run(Operation::Doctor, &AtomicBool::new(false), &|_, _| {})
            .is_err()
    );
    assert!(!service.store.exists());
}

#[test]
fn protected_storage_does_not_follow_a_planted_cache_file() {
    let f = Fixture::new();
    let service = f.service();
    fs::create_dir_all(&service.store).unwrap();
    let path = service.store.join("doctor.tmp");
    fs::write(&path, b"keep").unwrap();
    assert!(service.save("doctor.json", &Doctor::default()).is_err());
    assert_eq!(fs::read(path).unwrap(), b"keep");
}

#[cfg(windows)]
#[test]
fn packaged_validators_and_cache_invalidation_in_both_versions() {
    // Build prep stages these files for Windows CI. A source-only checkout
    // still exercises the engine's synthetic tests without external software.
    if !runtime().join("python/python.exe").is_file() {
        return;
    }
    let f = Fixture::new();
    let service = f.service();
    assert!(service.results().scripts.is_empty());
    let stop = AtomicBool::new(false);
    let check = service.run(Operation::All, &stop, &|_, _| {}).unwrap();
    assert_eq!(check.scripts.len(), 2);
    assert_eq!(check.scripts[0].status, "passed");
    assert!(
        check.scripts[1].findings.iter().any(
            |hit| hit.line == Some(1) && hit.excerpt.as_deref() == Some("local z = os.clock()")
        )
    );
    let cache = service.store.join("scripts.json");
    let saved = fs::read_to_string(&cache).unwrap();
    assert!(!saved.contains("local z = os.clock()"));
    let first = &service.eligible[0];
    fs::write(f.root.join("scripts/Alpha.luau"), "local x = 45\n").unwrap();
    let current = f.service().results();
    assert!(current.scripts[0].stale);
    assert!(!current.scripts[1].stale);
    let report = service
        .run(Operation::One(first.clone()), &stop, &|_, _| {})
        .unwrap();
    assert!(report.scripts.iter().all(|s| !s.stale));
    assert_eq!(report.scripts[1].checked_at, check.scripts[1].checked_at);
    fs::write(f.root.join("scripts/lib/helper.luau"), "return false").unwrap();
    assert!(service.results().scripts.iter().all(|s| s.stale));
    f.version("0.9.1");
    let service = f.service();
    let check = service.run(Operation::All, &stop, &|_, _| {}).unwrap();
    assert_eq!(check.vise.as_deref(), Some("0.9.1"));
    let saved = fs::read(&cache).unwrap();
    let cancelled = service.run(Operation::All, &stop, &|done, _| {
        if done > 0 {
            stop.store(true, Ordering::Release)
        }
    });
    assert!(cancelled.is_err());
    assert_eq!(fs::read(cache).unwrap(), saved);
    assert!(service.run(Operation::Doctor, &stop, &|_, _| {}).is_err());
    // Doctor should report fixture errors successfully even though no game
    // or valid plugins are present, and ignore the fake game-side .py files.
    let d = service
        .run(Operation::Doctor, &AtomicBool::new(false), &|_, _| {})
        .unwrap()
        .doctor
        .unwrap();
    assert!(d.errors > 0 && !d.stale);
    fs::write(f.root.join("vise.log"), "new log").unwrap();
    let current = f.service().results();
    assert!(current.doctor.unwrap().stale);
    assert!(current.scripts.iter().all(|s| !s.stale));
}
