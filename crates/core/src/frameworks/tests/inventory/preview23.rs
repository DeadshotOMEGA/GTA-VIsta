use super::*;
use crate::{applications as apps, frameworks::launches, inventory::expire_absent};
use serde_json::Value;
const URL: &str = "https://github.com/Matotoru/LootGoblinTracker";
struct Probe(&'static str);
impl apps::Processes for Probe {
    fn status(&self, _: &Path, _: &str) -> &'static str {
        self.0
    }
}
fn view(w: &World) -> Value {
    serde_json::to_value(apps::list(&w.session, &Probe("stopped")).unwrap()).unwrap()[0].clone()
}

#[test]
fn standalone_executable_shortcuts_keep_the_original_and_check_updates() {
    let w = tracker();
    let path = w.temp.path().join("Homestead Utility.exe");
    fs::write(&path, "first").unwrap();
    let add = || apps::ShortcutChange::Add { path: path.clone() };
    apps::change_shortcut(&w.session, add()).unwrap();
    assert!(apps::change_shortcut(&w.session, add()).is_err());
    assert!(apps::linked_roots(&w.session).unwrap().is_empty());

    let row = view(&w);
    let id = row["id"].as_str().unwrap();
    let revision = row["revision"].as_str().unwrap();
    let runtime = apps::Runtime::default();
    let command = || runtime.command(&w.session, id, revision, &Probe("stopped"));
    let launch = command().unwrap();
    assert_eq!(launch.get_program(), path.as_os_str());
    assert_eq!(launch.get_current_dir(), path.parent());
    assert_eq!(launch.get_args().count(), 0);
    fs::write(&path, "updated").unwrap();
    assert!(command().is_err());
    let updated = view(&w);
    assert_eq!(updated["changed"], true);
    apps::change_shortcut(
        &w.session,
        apps::ShortcutChange::Confirm {
            id: id.into(),
            revision: revision.into(),
            token: updated["token"].as_str().unwrap().into(),
        },
    )
    .unwrap();
    let confirmed = view(&w);
    let revision = confirmed["revision"].as_str().unwrap();
    assert!(
        runtime
            .command(&w.session, id, revision, &Probe("stopped"))
            .is_ok()
    );
    apps::change_shortcut(
        &w.session,
        apps::ShortcutChange::Remove {
            id: id.into(),
            revision: revision.into(),
        },
    )
    .unwrap();
    assert!(
        apps::list(&w.session, &Probe("stopped"))
            .unwrap()
            .is_empty()
    );
    assert_eq!(fs::read(&path).unwrap(), b"updated");
}
fn request(w: &World, mut data: Value) -> apps::Request {
    data["project"] = json!(URL);
    data["game"] = json!(w.session.config.active);
    data["revision"] = view(w)["revision"].clone();
    serde_json::from_value(data).unwrap()
}
fn act(w: &World, data: Value) -> Result<Value> {
    let r = request(w, data);
    Ok(serde_json::to_value(apps::change(&w.session, r, &Probe("stopped"))?).unwrap())
}
fn distribution(path: &Path, version: &str) {
    for (entry, bytes) in [
        ("Tracker.exe", "program"),
        (
            "server/index.js",
            &format!("const APP_VERSION = '{version}';"),
        ),
        ("node/node.exe", "node"),
        ("python/python.exe", "python"),
        ("dashboard/main.html", "dashboard"),
        ("settings.json", "defaults"),
        ("plugin/auto_tracker.asi", version),
        ("plugin/ScriptHookVI.dll", "runtime"),
        ("plugin/auto_tracker.luau", "script"),
    ] {
        let f = path.join(entry);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, bytes).unwrap()
    }
}
fn link(w: &World) -> PathBuf {
    let root = w.temp.path().join("Tracker");
    distribution(&root, "1.6.1");
    let data =
        json!({"action":"inspect","root":root,"method":"portable_plugins","owner":"application"});
    let plan = act(w, data.clone()).unwrap();
    assert_eq!(plan["executables"], json!(["Tracker.exe"]));
    let mut r = data;
    r["action"] = json!("link");
    r["token"] = plan["token"].clone();
    r["exe"] = json!("Tracker.exe");
    act(w, r).unwrap();
    root
}
fn stage(w: &World) -> (PathBuf, String) {
    let id = "a".repeat(64);
    let stage = w
        .session
        .storage_path(crate::packages::Folder::Staging)
        .join("VIsta-test");
    distribution(&stage, "1.6.3");
    let mut tree = serde_json::Map::new();
    let mut entries = vec![];
    for e in walkdir::WalkDir::new(&stage)
        .into_iter()
        .flatten()
        .filter(|f| f.file_type().is_file())
    {
        let name = e
            .path()
            .strip_prefix(&stage)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        tree.insert(name.clone(), json!(sha256_file(e.path()).unwrap()));
        entries.push(json!({"path":name,"size":e.metadata().unwrap().len()}))
    }
    let receipt = json!({"info":{"id":id,"key":"tracker","project":URL,"name":"Tracker","version":"1.6.3","url":"https://github.com/Matotoru/LootGoblinTracker/releases/download/v1.6.3/Test.zip","status":"staged","downloads":true,"filename":"test.zip","digest":id,"method":"exe","files":[],"downloaded_at":"2026-01-01"},
 "stage":stage,"tree":tree,"entries":entries,"payloads":{},"size":100,"download":w.temp.path().join("Downloads")});
    crate::config::write_json_atomic(
        &w.session
            .dirs
            .home
            .join("packages")
            .join(format!("{id}.json")),
        &receipt,
    )
    .unwrap();
    (stage, id)
}
#[test]
fn portable_link_profile_isolation_and_external_update() {
    let mut w = tracker();
    let root = link(&w);
    let new_home = w.temp.path().join("Other apps");
    fs::create_dir(&new_home).unwrap();
    w.session
        .set_storage(crate::packages::Folder::Applications, Some(new_home))
        .unwrap();
    assert_eq!(view(&w)["active"]["root"], json!(root));
    assert_eq!(view(&w)["version"], "1.6.1");
    assert_eq!(view(&w)["games"][&w.id], false);
    act(&w, json!({"action":"associate","alongside":true})).unwrap();
    let mut install = w.session.install(None).unwrap().clone();
    install.exe = w.temp.path().join("other/vodka.exe");
    install.id = Install::id_for(&install.exe);
    let other = w.session.config.upsert_install(install);
    w.session.config.active = Some(other.clone());
    assert!(view(&w)["games"][&other].is_null());
    act(&w, json!({"action":"associate"})).unwrap();
    assert_eq!(view(&w)["games"][&other], false);
    assert_eq!(view(&w)["games"][&w.id], true);
    fs::write(root.join("server/index.js"), "const APP_VERSION = '1.6.3';").unwrap();
    fs::write(root.join("plugin/auto_tracker.asi"), "updated").unwrap();
    let app = view(&w);
    assert_eq!(app["version"], "1.6.3");
    assert_ne!(
        app["bundle"]["plugin/auto_tracker.asi"],
        sha256_file(&w.mods.join("shvi/plugins/auto_tracker.asi")).unwrap()
    );
    w.put("custom/shvi/plugins/auto_tracker.asi", "updated");
    assert_eq!(
        app["bundle"]["plugin/auto_tracker.asi"],
        sha256_file(&w.mods.join("shvi/plugins/auto_tracker.asi")).unwrap()
    );
    act(&w, json!({"action":"preferences","owner":"manual"})).unwrap();
    assert_eq!(view(&w)["owner"], "manual");
    fs::remove_file(root.join("Tracker.exe")).unwrap();
    assert_eq!(view(&w)["status"], "missing");
    assert!(act(&w, json!({"action":"inspect","root":w.mods})).is_err());
}
#[test]
fn verified_switch_recovery_and_rollback() {
    let w = tracker();
    let root = link(&w);
    fs::write(root.join("settings.json"), "custom").unwrap();
    fs::write(root.join("progress.db"), "personal").unwrap();
    let (stage, id) = stage(&w);
    let review = act(&w, json!({"action":"inspect","receipt":id})).unwrap();
    let p = json!({"action":"prepare","receipt":id,"token":review["token"],"exe":"Tracker.exe","data":["settings.json","progress.db"],"owner":"assisted"});
    assert!(apps::change(&w.session, request(&w, p.clone()), &Probe("running")).is_err());
    fs::write(stage.join("Tracker.exe"), "tamper!").unwrap();
    assert!(act(&w, p.clone()).is_err());
    fs::write(stage.join("Tracker.exe"), "program").unwrap();
    fs::remove_file(stage.join("python/python.exe")).unwrap();
    assert!(act(&w, p.clone()).is_err());
    fs::write(stage.join("python/python.exe"), "python").unwrap();
    let mut unsafe_data = p.clone();
    unsafe_data["data"] = json!(["server/index.js"]);
    assert!(act(&w, unsafe_data).is_err());
    act(&w, p.clone()).unwrap();
    let pending = view(&w);
    let dest = PathBuf::from(pending["pending"]["copy"]["root"].as_str().unwrap());
    assert_eq!(fs::read(dest.join("progress.db")).unwrap(), b"personal");
    assert_eq!(fs::read(dest.join("settings.json")).unwrap(), b"custom");
    assert!(dest.join("python/python.exe").is_file());
    fs::remove_file(dest.join("dashboard/main.html")).unwrap();
    assert!(act(&w, json!({"action":"activate"})).is_err());
    assert_eq!(view(&w)["active"]["root"], json!(root));
    act(&w, json!({"action":"cancel"})).unwrap();
    let mut retry = p;
    retry["token"] = act(&w, json!({"action":"inspect","receipt":id})).unwrap()["token"].clone();
    act(&w, retry).unwrap();
    act(&w, json!({"action":"activate"})).unwrap();
    assert_eq!(view(&w)["version"], "1.6.3");
    act(&w, json!({"action":"rollback"})).unwrap();
    assert_eq!(view(&w)["version"], "1.6.1");
    assert_eq!(fs::read(root.join("progress.db")).unwrap(), b"personal");
}
#[test]
fn launch_rechecks_the_executable_and_running_state() {
    let w = tracker();
    let root = link(&w);
    let v = view(&w);
    let runtime = apps::Runtime::default();
    let cmd = |state| {
        runtime.command(
            &w.session,
            v["id"].as_str().unwrap(),
            v["revision"].as_str().unwrap(),
            &Probe(state),
        )
    };
    assert_eq!(cmd("stopped").unwrap().get_current_dir().unwrap(), root);
    assert!(cmd("running").is_err());
    assert!(cmd("incomplete").is_err());
    fs::write(root.join("Tracker.exe"), "replaced").unwrap();
    assert!(cmd("stopped").is_err());
    let token = view(&w)["token"].clone();
    act(
        &w,
        json!({"action":"confirm","token":token,"version":"1.6.4"}),
    )
    .unwrap();
    assert_eq!(view(&w)["version"], "1.6.4");
    assert!(cmd("stopped").is_err());
}
#[test]
fn app_review_rejects_ambiguous_launchers_stale_tokens_and_future_schemas() {
    let w = tracker();
    let root = w.temp.path().join("Picker");
    distribution(&root, "1.6.1");
    fs::write(root.join("Other.exe"), b"other").unwrap();
    let mut r = json!({"action":"inspect","root":root,"method":"portable"});
    let result = act(&w, r.clone()).unwrap();
    assert_eq!(result["executables"], json!(["Other.exe", "Tracker.exe"]));
    assert_eq!(result["versions"]["Tracker.exe"], "1.6.1");
    r["action"] = json!("link");
    r["token"] = result["token"].clone();
    assert!(act(&w, r.clone()).is_err());
    r["exe"] = json!("Tracker.exe");
    r["working"] = json!("../");
    assert!(act(&w, r.clone()).is_err());
    r["working"] = json!("server");
    let mut expired = r.clone();
    expired["token"] = json!(format!(
        "0:{}",
        result["token"].as_str().unwrap().split_once(':').unwrap().1
    ));
    assert!(act(&w, expired).is_err());
    fs::write(root.join("Tracker.exe"), "change").unwrap();
    assert!(act(&w, r.clone()).is_err());
    fs::write(root.join("Tracker.exe"), "program").unwrap();
    act(&w, r).unwrap();
    let registry = w.session.dirs.home.join("portable-apps.json");
    let future = br#"{"schema":900,"apps":{}}"#;
    fs::write(&registry, future).unwrap();
    assert!(apps::list(&w.session, &Probe("stopped")).is_err());
    assert_eq!(fs::read(registry).unwrap(), future);
}

#[cfg(windows)]
#[test]
fn harmless_companion_only_starts_once_and_uses_the_reviewed_directory() {
    let w = tracker();
    let root = w.temp.path().join("Harmless app");
    let work = root.join("working");
    fs::create_dir_all(&work).unwrap();
    // A tiny local test program. No shell, game, downloaded EXE or third-party app.
    let source = w.temp.path().join("marker.rs");
    fs::write(&source,r#"#![windows_subsystem="windows"]
        use std::io::Write;
        fn main() {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open("starts").unwrap();
            f.write_all(b"x").unwrap();
        }"#).unwrap();
    let built = std::process::Command::new("rustc")
        .current_dir(w.temp.path())
        .arg(&source)
        .arg("-o")
        .arg(root.join("Marker.exe"))
        .status()
        .unwrap();
    assert!(built.success());
    let mut r = json!({"action":"inspect","root":root,"method":"portable"});
    let review = act(&w, r.clone()).unwrap();
    r["action"] = json!("link");
    r["exe"] = json!("Marker.exe");
    r["working"] = json!("working");
    r["token"] = review["token"].clone();
    act(&w, r).unwrap();
    let mut rt = apps::Runtime::default();
    assert!(rt.alongside(&w.session, "other-game").is_err());
    assert!(rt.alongside(&w.session, &w.id).unwrap().is_empty());
    act(&w, json!({"action":"associate","alongside":true})).unwrap();
    assert!(rt.alongside(&w.session, &w.id).unwrap().is_empty());
    let v = view(&w);
    let id = v["id"].as_str().unwrap();
    let rev = v["revision"].as_str().unwrap();
    assert!(rt.command(&w.session, id, rev, &Probe("stopped")).is_err());
    let marker = work.join("starts");
    for _ in 0..100 {
        if fs::read(&marker).is_ok_and(|v| !v.is_empty()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    assert_eq!(fs::read(marker).unwrap(), b"x");
}
fn shvi(w: &World, tick: u8) {
    w.put("custom/shvi/shvi.log",format!(
 "[15:51:55.134] ScriptHook VI core, ABI 1.12. Loaded from a mods folder by {}; waiting for the title image\n\
 [15:51:58.847] ScriptHook VI core, ABI 1.12. Host game.exe 0.0.0.0 (mods-folder start)\n\
 [15:52:01.582] ready: 1 plugin(s); scripts start after {tick} offline ticks\n\
 [15:52:02.201] plugin auto_tracker.asi: load returned 0\n",w.exe.join("vodka.exe").display()));
}
fn watch(w: &World, pid: u32) -> launches::Watch {
    let mut v = launches::Watch::begin(&w.session, &w.id).unwrap();
    v.process = Some((pid, 1000));
    v
}
fn observe(w: &World, v: Option<&launches::Watch>) -> launches::Report {
    let mut report = w.scan();
    launches::reconcile(&w.session, &mut report, v);
    report.launch
}
#[test]
fn session_identity_and_recurring_pair() {
    let w = tracker();
    w.put("plugins/auto_tracker.asi", "plugin");
    let id = w.scan().inventory.conflicts[0].id.clone();
    review_duplicate(&w.session, &w.id, &id, "keep").unwrap();
    let first = watch(&w, 1);
    w.put("vise.log","vise_core bootstrap started\n[INFO] loaded plain ASI 'auto_tracker.asi'\n[WARN] auto_tracker: failed to bind UDP 8767\n");
    shvi(&w, 1);
    let mapped = observe(&w, Some(&first)).last.unwrap();
    assert!(mapped.doubled.is_empty());
    assert!(mapped.events.iter().any(|e| e.kind == "port"));
    let second = watch(&w, 2);
    w.put(
        "vise.log",
        "vise_core bootstrap started\n[INFO] loaded plugin 'auto_tracker.asi'\n",
    );
    assert!(observe(&w, Some(&second)).last.unwrap().doubled.is_empty());
    shvi(&w, 2);
    let both = observe(&w, Some(&second)).last.unwrap();
    assert_eq!(both.doubled.len(), 2);
    assert!(both.complete);
    assert!(both.events.iter().all(|event| event.sha256.is_some()));
    let extra = watch(&w, 10);
    let awaiting = observe(&w, Some(&extra));
    assert!(awaiting.last.is_none());
    assert_eq!(observe(&w, None).previous.unwrap().doubled.len(), 2);
    let log = w.exe.join("vise.log");
    let old = fs::read_to_string(&log).unwrap();
    fs::write(&log, format!("{old}Stash Bag: unrelated line\n")).unwrap();
    shvi(&w, 10);
    let partial = observe(&w, Some(&extra)).last.unwrap();
    assert!(!partial.complete && partial.doubled.is_empty());
    // Observe another fresh pair before removal.
    let later = watch(&w, 11);
    w.put("vise.log","vise_core bootstrap started\n[INFO] new startup\n[INFO] loaded plugin 'auto_tracker.asi'\n");
    shvi(&w, 11);
    assert_eq!(observe(&w, Some(&later)).last.unwrap().doubled.len(), 2);
    fs::remove_file(w.exe.join("plugins/auto_tracker.asi")).unwrap();
    let report = w.scan();
    expire_absent(&w.session, &w.id, &report.inventory).unwrap();
    assert!(report.inventory.conflicts.is_empty());
    let stale = observe(&w, None);
    assert_eq!(stale.state, "awaiting");
    assert_eq!(stale.previous.unwrap().doubled.len(), 2);
    let clean = watch(&w, 3);
    w.put("vise.log", "vise_core bootstrap started\n[INFO] clean\n");
    shvi(&w, 3);
    let verified = observe(&w, Some(&clean)).last.unwrap();
    assert!(verified.complete && verified.doubled.is_empty());
    w.put("plugins/auto_tracker.asi", "plugin");
    assert!(!w.scan().inventory.conflicts[0].reviewed);
}
#[test]
fn ambiguous_boots_and_port_errors_cannot_confirm_a_second_start() {
    let w = tracker();
    w.put("plugins/auto_tracker.asi", "plugin");
    let first = watch(&w, 18);
    w.put(
        "vise.log",
        "vise_core bootstrap started\n[WARN] auto_tracker: failed to bind UDP 8767\n",
    );
    let result = observe(&w, Some(&first)).last.unwrap();
    assert_eq!(result.events.len(), 1);
    assert_eq!(result.events[0].kind, "port");
    assert!(result.doubled.is_empty());
    let next = watch(&w, 19);
    w.put("vise.log","vise_core bootstrap started\nvise_core bootstrap started\n[INFO] loaded plugin 'auto_tracker.asi'\n");
    shvi(&w, 19);
    let result = observe(&w, Some(&next)).last.unwrap();
    assert!(!result.complete && result.doubled.is_empty());
    let last = watch(&w, 20);
    w.put("vise.log","vise_core bootstrap started\n[12:00:00.000] [auto_tracker.asi] started\n[12:00:01.000] [auto_tracker.asi] started\n");
    let result = observe(&w, Some(&last)).last.unwrap();
    assert_eq!(result.events.len(), 1);
    assert!(result.doubled.is_empty());
    assert_eq!(result.events[0].kind, "started");
    w.put("vise.log", "[12:00:01.000] [auto_tracker.asi] started\n");
    assert_eq!(observe(&w, None).state, "awaiting");
}

#[test]
fn symptoms_do_not_establish_a_second_start() {
    let w = tracker();
    w.put("plugins/StashBag.asi", "stash");
    w.put("plugins/auto_tracker.asi", "plugin");
    for n in 1..=2 {
        let session = watch(&w, n);
        w.put("vise.log",format!("vise_core bootstrap started\n[INFO] {n}\nStash Bag: GameInput unavailable\nStash Bag: GameInput ready\nauto_tracker: nearby objects unavailable\nplugin auto_tracker.asi: missing module\nplugin auto_tracker.asi: initialization failed\nplugin auto_tracker.asi: crashed\nunrelated.exe crashed\n"));
        let result = observe(&w, Some(&session)).last.unwrap();
        assert!(result.doubled.is_empty());
        let kinds: Vec<_> = result.events.iter().map(|e| e.kind.as_str()).collect();
        assert!(!kinds.contains(&"input_missing"));
        assert!(kinds.contains(&"input_ready"));
        for key in [
            "module",
            "capability",
            "failure",
            if n == 2 { "crash_repeated" } else { "crash" },
        ] {
            assert!(kinds.contains(&key), "{kinds:?}")
        }
    }
}
