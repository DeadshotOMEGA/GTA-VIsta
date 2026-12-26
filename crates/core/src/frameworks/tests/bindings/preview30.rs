use super::*;
struct Idle;
impl crate::engine::ProcessProbe for Idle {
    fn running(&self, _: &[String]) -> Vec<String> {
        Vec::new()
    }
}
fn world() -> World {
    let mut w = super::world();
    w.session.engine.probe = Arc::new(Idle);
    w
}

#[derive(Default)]
struct MockHttp(std::sync::Mutex<Vec<String>>, std::sync::atomic::AtomicU16);
impl Http for MockHttp {
    fn get(&self, url: &str, _: &[(&str, &str)], _: Option<&str>) -> Result<Fetched> {
        self.0.lock().unwrap().push(url.to_string());
        let code = self.1.load(std::sync::atomic::Ordering::SeqCst);
        if code > 0 || url.contains("unknown") {
            return Err(crate::Error::Http(crate::net::NetworkError {
                kind: "limited".into(),
                host: "fixture".into(),
                resource: "core".into(),
                status: Some(if code == 0 { 404 } else { code }),
                retry_at: None,
                detail: "test".into(),
            }));
        }
        Ok(Fetched::Body {
            etag: None,
            bytes: r#"## Installation
Runner also uses F2. Choose another key instead, e.g. F4 or F6.
## Configuration (`Settings` Tab & `GTA6SaveManager.ini`)
Choose the in-game Settings tab or modify GTA6SaveManager.ini.
```ini
[hotkeys]
toggle = F2
autosave = F8
```
## Controls & Hotkeys
| Input | Action |
| **`F2`** (e.g. F4) | Open manager |
| **`F8`** | Toggle autosave |
| Esc | Close |
## Compatibility
Other mod uses F7.
## Troubleshooting
Press F2 to open manager.
"#
            .as_bytes()
            .to_vec(),
        })
    }
    fn download(&self, _: &str, _: &[(&str, &str)], _: &Path, _: u64, _: Progress) -> Result<()> {
        panic!()
    }
}
#[test]
fn readme_anchors_tags_cache_cooldown_and_privacy() {
    let mut w = world();
    let http = Arc::new(MockHttp::default());
    w.session.engine.http = http.clone();
    for project in [
        "https://github.com/fixture/save",
        "https://git.gtahub.st/test/save",
    ] {
        let lookup = |s: &str, force| keys::lookup(&w.session, project, Some("v4.1.1"), s, force);
        let count = http.0.lock().unwrap().len();
        let r = lookup(&format!("{project}#controls--hotkeys"), false).unwrap();
        assert_eq!(r.findings.len(), 3);
        assert!(r.sections[0].matched);
        assert_eq!(r.reference, "v4.1.1");
        assert!(
            r.findings
                .iter()
                .all(|v| matches!(v.chord.as_str(), "F2" | "F8" | "Escape"))
        );
        assert!(r.warnings.len() >= 2 && !r.alternatives.is_empty());
        for clue in [
            "Configuration (`Settings` Tab & `GTA6SaveManager.ini`)",
            "GTA6SaveManager.ini",
            "modify gta6savemanager.INI",
            "F8",
            "private-clipboard-value",
        ] {
            let f = lookup(clue, false).unwrap();
            assert!(f.cached);
            if clue.starts_with("Config") {
                assert!(
                    f.sections[0]
                        .lines
                        .iter()
                        .any(|l| l.contains("toggle = F2"))
                )
            }
        }
        assert_eq!(http.0.lock().unwrap().len(), count + 1);
        assert!(lookup("https://github.com/other/project#keys", false).is_err());
        for status in [403, 429] {
            http.1.store(status, std::sync::atomic::Ordering::SeqCst);
            assert!(lookup("x", true).unwrap().offline)
        }
        http.1.store(0, std::sync::atomic::Ordering::SeqCst);
        let fallback = keys::lookup(&w.session, project, Some("unknown"), "", false).unwrap();
        assert!(fallback.reference.is_empty());
    }
    for p in fs::read_dir(w.session.dirs.cache()).unwrap().flatten() {
        if p.path().is_file() {
            assert!(
                !fs::read_to_string(p.path())
                    .unwrap()
                    .contains("private-clipboard-value")
            )
        }
    }
    assert!(
        http.0
            .lock()
            .unwrap()
            .iter()
            .all(|url| !url.contains("private-clipboard-value"))
    );
}
struct Playing;
impl crate::engine::ProcessProbe for Playing {
    fn running(&self, _: &[String]) -> Vec<String> {
        vec!["fixture".into()]
    }
}
#[test]
fn running_blocks_edits_not_player_records() {
    let mut w = world();
    w.session.engine.probe = Arc::new(Playing);
    let (_, r) = desk(&w);
    let id = &menu(&r).stable;
    let q = json!({"op":"edit","stable":id,"key":"F1","kind":"save"});
    assert!(matches!(send(&w, q), Err(crate::Error::GameRunning(_))));
    send(&w,json!({"op":"observe","owner":"","name":"Radar","chord":"F10","context":"gameplay","notes":"test"})).unwrap();
    assert_eq!(desk(&w).1.workspace.data.entries.len(), 1);
}
#[test]
fn interrupted_write_reconciliation() {
    let w = world();
    let id = menu(&desk(&w).1).stable.clone();
    apply(&w, &id, "F3", "save", None);
    let path = w
        .session
        .dirs
        .home
        .join("bindings")
        .join(&w.id)
        .join("records.json");
    let mut state: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    state["pending"] = state["history"][0].clone();
    state["history"] = json!([]);
    state["backups"] = json!([]);
    let crash = || fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
    crash();
    assert_eq!(desk(&w).1.workspace.data.history.len(), 1);
    assert_eq!(desk(&w).1.workspace.data.history.len(), 1);
    crash();
    w.put(MENU, r#"{"ui":{"toggle_vk":115,"width":115}}"#);
    assert!(desk(&w).1.workspace.data.history.is_empty());
    crash();
    w.put(MENU, r#"{"ui":{"toggle_vk":116,"width":300}}"#);
    let old = w.snapshot();
    let r = desk(&w).1;
    assert!(r.warnings.contains_key("storage"));
    assert_eq!(old, w.snapshot());
}
#[test]
fn failed_backup_and_failed_journal_leave_configuration_intact() {
    let w = world();
    let id = menu(&desk(&w).1).stable.clone();
    let root = w.session.dirs.home.join("bindings").join(&w.id);
    fs::create_dir_all(&root).unwrap();
    let original = fs::read(w.exe.join(MENU)).unwrap();
    for p in [root.join("backups"), root.join("records.tmp")] {
        fs::write(&p, b"locked").unwrap();
        let mut q = json!({"op":"edit","stable":id,"key":"F3","kind":"save"});
        q["commit"] = send(&w, q.clone()).unwrap().unwrap().token.into();
        assert!(send(&w, q).is_err());
        assert_eq!(original, fs::read(w.exe.join(MENU)).unwrap());
        fs::remove_file(p).unwrap()
    }
}

use crate::key_bindings::{Proposal, Request, enrich, perform};

fn desk(w: &World) -> (Context, Report) {
    let ctx = Context::new(&w.session, &w.scan(), "fixture".into()).unwrap();
    let mut r = keys::scan(&ctx, &mut Cache::default());
    enrich(&w.session, &ctx, &mut r, true);
    (ctx, r)
}
fn send(w: &World, q: serde_json::Value) -> Result<Option<Proposal>> {
    let (c, r) = desk(w);
    perform(
        &w.session,
        &c,
        &r,
        &r.workspace.stamp,
        serde_json::from_value::<Request>(q).unwrap(),
    )
}
fn apply(w: &World, id: &str, key: &str, kind: &str, backup: Option<&str>) -> Proposal {
    let mut q = json!({"op":"edit","stable":id,"key":key,"kind":kind,"backup":backup});
    let p = send(w, q.clone()).unwrap().unwrap();
    q["commit"] = p.token.clone().into();
    send(w, q).unwrap();
    p
}
const MENU: &str = "plugins/vise-menu-settings.json";
fn menu(r: &Report) -> &keys::Action {
    r.actions.iter().find(|a| a.name == "viseMenu").unwrap()
}
#[test]
fn numeric_rebind_stale_undo_reapply_and_recover() {
    let w = world();
    let (_, r) = desk(&w);
    assert!(r.complete, "{:?}", r.warnings);
    let a = menu(&r);
    assert!(a.edit.as_ref().unwrap().reset.is_none());
    let id = &a.stable;
    let snapshot = w.snapshot();
    let mut q = json!({"op":"edit","stable":id,"key":"F3","kind":"save"});
    let p = send(&w, q.clone()).unwrap().unwrap();
    assert_eq!((p.from.as_str(), p.to.as_str()), ("115", "114"));
    assert_eq!(snapshot, w.snapshot());
    w.put(MENU, r#"{"ui":{"toggle_vk":115,"width":120}}"#);
    q["commit"] = p.token.into();
    assert!(send(&w, q).is_err());
    apply(&w, id, "F3", "save", None);
    let (_, r) = desk(&w);
    assert_eq!(menu(&r).stable, *id);
    assert_eq!(menu(&r).chord, "F3");
    let original = &r.workspace.data.backups[0];
    w.put(MENU, r#"{"ui":{"toggle_vk":114,"width":333}}"#);
    apply(&w, id, "F4", "undo", None);
    assert_eq!(
        fs::read_to_string(w.exe.join(MENU)).unwrap(),
        r#"{"ui":{"toggle_vk":115,"width":333}}"#
    );
    w.put(MENU, r#"{"ui":{"toggle_vk":116,"width":333}}"#);
    assert_eq!(menu(&desk(&w).1).issue.as_deref(), Some("external"));
    apply(&w, id, "F4", "reapply", None);
    let restored = apply(&w, id, "F4", "recover", Some(&original.id));
    assert!(!restored.differences.is_empty());
    assert_eq!(
        fs::read_to_string(w.exe.join(MENU)).unwrap(),
        r#"{"ui":{"toggle_vk":115,"width":120}}"#
    );
    w.put(MENU, r#"{"ui":{"width":115}}"#);
    assert!(desk(&w).1.workspace.missing.contains(id));
}
#[test]
fn original_and_recent_twenty() {
    let w = world();
    let id = menu(&desk(&w).1).stable.clone();
    for i in 0..23 {
        apply(&w, &id, if i % 2 == 0 { "F3" } else { "F4" }, "save", None);
    }
    let r = desk(&w).1;
    let data = r.workspace.data;
    assert_eq!(data.backups.len(), 21);
    assert_eq!(data.backups[0].id, data.history[0].id);
    assert_eq!(
        fs::read_dir(keys::backup_dir(&w.session, &w.id).unwrap())
            .unwrap()
            .count(),
        21
    );
    send(&w, json!({"op":"clear"})).unwrap();
    assert!(desk(&w).1.workspace.data.history.is_empty());
}
#[test]
fn support_layouts() {
    let w = world();
    w.put("plugins/keys.asi", "test");
    w.put(
        "plugins/keys.ini",
        "\u{feff}[hotkeys]\r\nToggleKey = 'Ctrl+F5'   ; old\r\nother=hello\r\n",
    );
    w.put(
        "scripts/status-hud.json",
        r#"{"menu_key":{"key":"F3","default":"F12"}}"#,
    );
    let (_, r) = desk(&w);
    let hud = r.actions.iter().find(|a| a.name == "hudMenu").unwrap();
    assert_eq!(hud.edit.as_ref().unwrap().reset.as_deref(), Some("F12"));
    apply(&w, &hud.stable, "F12", "default", None);
    let a = r.actions.iter().find(|a| a.chord == "Ctrl+F5").unwrap();
    apply(&w, &a.stable, "Shift+F7", "save", None);
    assert_eq!(
        fs::read_to_string(w.exe.join("plugins/keys.ini")).unwrap(),
        "\u{feff}[hotkeys]\r\nToggleKey = 'Shift+F7'   ; old\r\nother=hello\r\n"
    );
    w.put("plugins/keys.ini", "toggleKey=F5\ntogglekey=F6");
    w.put("plugins/keys.cfg", "[keyboard]\nkey=F2\nshift=true");
    w.put(MENU, r#"{"ui":{"toggle_vk":115,"toggle_vk":116}}"#);
    w.put("scripts/status-hud.ini", "menu_key=F4");
    let (_, r) = desk(&w);
    assert!(r.actions.iter().all(|a| a.edit.is_none()));
}
#[test]
fn observations_and_discrepancy() {
    let w = world();
    let (_, r) = desk(&w);
    let a = menu(&r);
    let owner = r
        .workspace
        .owners
        .iter()
        .find(|o| Some(&o.id) == a.project.as_ref() || o.label == "vise-menu.asi")
        .unwrap();
    let cmd = json!({"op":"observe","owner":owner.id,"name":"Toggle","chord":"F3","context":"menu","notes":"fixture","target":a.stable});
    send(&w, cmd.clone()).unwrap();
    let (_, r) = desk(&w);
    assert_eq!(menu(&r).alternate.as_deref(), Some("F3"));
    let id = &r.workspace.data.entries[0].id;
    send(&w, json!({"op":"confirm","id":id,"choice":"F3"})).unwrap();
    assert_eq!(menu(&desk(&w).1).chord, "F3");
    let mut edit = cmd;
    edit["id"] = id.clone().into();
    edit["notes"] = "revised note".into();
    send(&w, edit).unwrap();
    assert_eq!(menu(&desk(&w).1).chord, "F3");
    w.put(MENU, r#"{"ui":{"toggle_vk":116}}"#);
    assert_eq!(menu(&desk(&w).1).issue.as_deref(), Some("discrepancy"));
    send(&w, json!({"op":"delete","id":id})).unwrap();
    assert!(desk(&w).1.workspace.data.entries.is_empty());
}

#[test]
fn hud_discrepancy_reserves_both_keys_and_keeps_the_script_default() {
    let w = world();
    w.put("scripts/status-hud.json", r#"{"menu_key":"F4"}"#);
    let r = desk(&w).1;
    let owner = r
        .workspace
        .owners
        .iter()
        .find(|o| o.label == "status-hud.luau")
        .unwrap();
    let hud = r.actions.iter().find(|a| a.name == "hudMenu").unwrap();
    send(&w,json!({"op":"observe","owner":owner.id,"target":hud.stable,"chord":"F3","context":"global","notes":"","name":"HUD"})).unwrap();
    let r = desk(&w).1;
    let hud = r.actions.iter().find(|a| a.name == "hudMenu").unwrap();
    assert_eq!(hud.chord, "F4");
    assert_eq!(hud.alternate.as_deref(), Some("F3"));
    assert_eq!(hud.default.as_deref(), Some("F12"));
    assert_eq!(
        r.actions.iter().filter(|a| a.stable == hud.stable).count(),
        1
    );
    for n in [3, 4, 12] {
        let q = serde_json::from_value(
            json!({"format":"html","current":true,"available":[n],"ids":[]}),
        )
        .unwrap();
        assert_eq!(keys::render(&r, &q).is_ok(), n == 12);
    }
    send(
        &w,
        json!({"op":"confirm","id":hud.records[0],"choice":"F4"}),
    )
    .unwrap();
    assert!(
        desk(&w)
            .1
            .actions
            .iter()
            .find(|a| a.name == "hudMenu")
            .unwrap()
            .alternate
            .is_none()
    );
    assert_eq!(
        fs::read_to_string(w.exe.join("scripts/status-hud.json")).unwrap(),
        r#"{"menu_key":"F4"}"#
    );
}

#[test]
fn preexisting_overlap_preserved_on_preview_and_game_sharing_blocked() {
    let mut w = world();
    let mut legacy = observe(&w);
    let group = legacy
        .groups
        .iter()
        .find(|g| g.key == 10)
        .unwrap()
        .id
        .clone();
    keys::decide(&w.session, &mut legacy, &group, "keep").unwrap();
    let mut r = desk(&w).1;
    keys::apply_reviews(&w.session, &mut r, true).unwrap();
    assert!(r.groups.iter().any(|g| g.id == group && g.reviewed));
    let request = json!({"op":"edit","stable":menu(&r).stable,"key":"F10","kind":"save"});
    let snapshot = w.snapshot();
    let p = send(&w, request.clone()).unwrap().unwrap();
    assert!(!p.conflicts.is_empty());
    assert_eq!(snapshot, w.snapshot());
    let mut other = w.session.install(None).unwrap().clone();
    other.exe = w.exe.join("other.exe");
    other.label = "Shared game".into();
    other.id = Install::id_for(&other.exe);
    w.session.config.installs.push(other);
    assert!(send(&w, request).is_err());
    assert_eq!(snapshot, w.snapshot());
}

#[test]
fn unsupported_formats_and_incompatible_backups_never_replace_settings() {
    let w = world();
    let id = menu(&desk(&w).1).stable.clone();
    apply(&w, &id, "F3", "save", None);
    let copy = desk(&w).1.workspace.data.backups[0].id.clone();
    w.put(MENU, r#"{"version":1,"ui":{"toggle_vk":114}}"#);
    let snapshot = w.snapshot();
    assert!(
        send(
            &w,
            json!({"op":"edit","stable":id,"key":"F4","kind":"recover","backup":copy})
        )
        .is_err()
    );
    assert_eq!(snapshot, w.snapshot());
    for text in [
        r#"{"version":99,"ui":{"toggle_vk":114}}"#,
        r#"{"ui":{"toggle_vk":1}}"#,
        r#"{"ui":{"toggle_vk":"F4"}}"#,
    ] {
        w.put(MENU, text);
        assert!(
            !desk(&w)
                .1
                .actions
                .iter()
                .any(|a| a.name == "viseMenu" && a.edit.is_some())
        );
    }
}

#[test]
fn alias_readme_restrictions_and_cached_search_retry() {
    let mut w = world();
    let http = Arc::new(MockHttp::default());
    w.session.engine.http = http.clone();
    let project = "https://git.gtahub.st/seven/homestead";
    let find = |clue: &str| keys::lookup(&w.session, project, None, clue, false);
    assert!(find("https://git.gtahub.st/seven/homestead-installer#controls").is_err());
    assert!(find("https://github.com.evil.invalid/seven/homestead").is_err());
    assert!(http.0.lock().unwrap().is_empty());
    http.1.store(429, std::sync::atomic::Ordering::SeqCst);
    assert!(find("").is_err());
    http.1.store(0, std::sync::atomic::Ordering::SeqCst);
    let result = find("https://github.com/svnvs/homestead#controls--hotkeys").unwrap();
    assert_eq!(result.project, project);
    assert!(result.sections[0].matched);
    assert!(find("").unwrap().cached);
    assert!(
        http.0
            .lock()
            .unwrap()
            .iter()
            .all(|url| url.starts_with("https://git.gtahub.st/"))
    );
}
#[test]
fn exports_and_observation_isolation() {
    let w = world();
    send(&w,json!({"op":"observe","owner":"","name":"=SUM(1,2)<script>","chord":"F10","context":"unknown","notes":r"C:\private\secret"})).unwrap();
    let (_, r) = desk(&w);
    assert!(
        r.groups
            .iter()
            .any(|g| g.key == 10 && g.participants.len() >= 3)
    );
    let id = &r.workspace.data.entries[0].id;
    for format in ["json", "csv", "html"] {
        let q = serde_json::from_value(json!({"format":format,"ids":[id],"current":true})).unwrap();
        let out = String::from_utf8(keys::render(&r, &q).unwrap()).unwrap();
        assert!(!out.contains("secret"));
        match format {
            "json" => assert_eq!(
                serde_json::from_str::<serde_json::Value>(&out).unwrap()["entries"][0]["chord"],
                "F10"
            ),
            "csv" => assert!(out.contains("'=SUM") && !out.contains("VISE")),
            _ => assert!(out.contains("&lt;script&gt;") && !out.contains("<script>")),
        }
    }
    let w2 = world();
    assert!(desk(&w2).1.workspace.data.entries.is_empty());
}

#[test]
fn same_profile_two_games_corrupt_records_and_stale_requests() {
    let mut w = world();
    let (c, r) = desk(&w);
    let cmd =
        json!({"op":"observe","owner":"","name":"Map","chord":"F8","context":"global","notes":"x"});
    send(&w, cmd.clone()).unwrap();
    let old = || serde_json::from_value::<Request>(cmd.clone()).unwrap();
    assert!(perform(&w.session, &c, &r, &r.workspace.stamp, old()).is_err());
    let mut other = w.session.install(None).unwrap().clone();
    let second = world();
    other.exe = second.exe.join("vodka.exe");
    other.mods_dir = Some(second.mods.clone());
    other.id = Install::id_for(&other.exe);
    let first = w.id.clone();
    w.id = w.session.config.upsert_install(other);
    w.session.config.active = Some(w.id.clone());
    assert!(desk(&w).1.workspace.data.entries.is_empty());
    assert!(perform(&w.session, &c, &r, &r.workspace.stamp, old()).is_err());
    w.id = first;
    w.session.config.active = Some(w.id.clone());
    assert_eq!(desk(&w).1.workspace.data.entries.len(), 1);
    let path = w
        .session
        .dirs
        .home
        .join("bindings")
        .join(&w.id)
        .join("records.json");
    fs::write(&path, b"broken").unwrap();
    assert!(desk(&w).1.warnings.contains_key("storage"));
    assert!(send(&w, cmd).is_err());
    assert_eq!(fs::read(path).unwrap(), b"broken");
}

#[test]
fn inactive_simulation_and_open_reviews() {
    let w = world();
    w.put("plugins/test.asi", "plugin");
    w.put("plugins/test.ini", "[keys]\nenabled=false\ntoggleKey=0x70");
    let r = desk(&w).1;
    let a = r.actions.iter().find(|a| a.chord == "F1").unwrap();
    assert!(!a.active);
    let p = apply(&w, &a.stable, "F10", "save", None);
    assert!(!p.conflicts.is_empty());
    let r = desk(&w).1;
    assert!(
        r.actions
            .iter()
            .any(|b| b.stable == a.stable && !b.active && b.key == 10)
    );
    assert!(r.groups.iter().all(|g| !g.reviewed));
}

#[test]
fn documented_actions_follow_verified_settings_without_mutating_the_mod() {
    let mut w = world();
    let project = "https://github.com/fixture/save";
    w.put("plugins/save.asi", "fixture");
    w.put("plugins/save.cfg", "[hotkeys]\r\ntoggle=VK_F3 ; click\r\n");
    let file = w
        .scan()
        .inventory
        .files
        .into_iter()
        .find(|f| f.name == "save.asi")
        .unwrap();
    w.session
        .save_match(
            &w.id,
            &file.path,
            &file.sha256.unwrap(),
            Some(crate::manage::ModLink {
                url: project.into(),
                version: Some("4.1.1".into()),
                method: crate::manage::Method::Bat,
                installer_url: None,
            }),
        )
        .unwrap();
    w.session.engine.http = Arc::new(MockHttp::default());
    let r = desk(&w).1;
    let a = r
        .actions
        .iter()
        .find(|a| a.project.as_deref() == Some(project))
        .unwrap();
    let source = keys::lookup(&w.session, project, Some("4.1.1"), project, false).unwrap();
    assert_eq!(desk(&w).1.workspace.stamp, r.workspace.stamp);
    let menu = source.findings.iter().find(|f| f.chord == "F2").unwrap();
    assert_eq!(menu.setting.as_deref(), Some("toggle"));
    let mut request = json!({"op":"accept","project":project,"token":source.token,"selected":source.findings.iter().map(|f|&f.id).collect::<Vec<_>>(),"targets":{(menu.id.clone()):a.stable}});
    let fresh = keys::lookup(&w.session, project, Some("4.1.1"), "Controls", true).unwrap();
    assert!(send(&w, request.clone()).is_err());
    request["token"] = fresh.token.into();
    send(&w, request).unwrap();
    let next = desk(&w).1;
    let rows = next
        .actions
        .iter()
        .filter(|v| v.project.as_deref() == Some(project))
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().any(|a| {
        a.chord == "F3"
            && a.edit.is_some()
            && a.evidence
                .iter()
                .any(|e| e.source == "documented" && e.value == "F2")
    }));
    assert!(
        rows.iter()
            .any(|a| a.chord == "F8" && a.confidence == "documented" && a.edit.is_none())
    );
    assert!(
        next.groups
            .iter()
            .any(|g| g.key == 8 && g.kind == "possible")
    );
    assert_eq!(
        fs::read(w.exe.join("plugins/save.cfg")).unwrap(),
        b"[hotkeys]\r\ntoggle=VK_F3 ; click\r\n"
    );
    apply(&w, &a.stable, "F5", "save", None);
    assert_eq!(
        fs::read(w.exe.join("plugins/save.cfg")).unwrap(),
        b"[hotkeys]\r\ntoggle=VK_F5 ; click\r\n"
    );
}

#[test]
fn observation_relink_disable_partial_remove_and_restore() {
    let w = world();
    w.put("plugins/probe.asi", "blind");
    let owner = desk(&w)
        .1
        .workspace
        .owners
        .into_iter()
        .find(|p| p.label == "probe.asi")
        .unwrap();
    let mut cmd = json!({"op":"observe","owner":"","name":"Brightness","chord":"F10","context":"unknown","notes":"test"});
    send(&w, cmd.clone()).unwrap();
    let id = desk(&w).1.workspace.data.entries[0].id.clone();
    cmd["id"] = id.clone().into();
    cmd["owner"] = owner.id.clone().into();
    send(&w, cmd).unwrap();
    let active = || {
        desk(&w)
            .1
            .actions
            .into_iter()
            .find(|a| a.id == id)
            .unwrap()
            .active
    };
    assert!(active());
    let path = w.exe.join("plugins/probe.asi");
    let off = w.exe.join("plugins/probe.asi.off");
    fs::rename(&path, &off).unwrap();
    assert!(!active());
    fs::rename(&off, &path).unwrap();
    assert!(active());
    fs::remove_file(&path).unwrap();
    w.put("plugins/broken.ini", [0xff, 0xfe, 0]);
    let partial = desk(&w).1;
    assert!(!partial.complete && !partial.workspace.data.entries[0].archived);
    fs::remove_file(w.exe.join("plugins/broken.ini")).unwrap();
    assert!(desk(&w).1.workspace.data.entries[0].archived);
    w.put("plugins/probe.asi", "blind");
    assert!(!active());
    send(&w, json!({"op":"confirm","id":id,"choice":"restore"})).unwrap();
    assert!(active());
    send(&w, json!({"op":"confirm","id":id,"choice":"verified"})).unwrap();
    assert!(!desk(&w).1.workspace.data.entries[0].verify);
}

#[test]
fn update_reapply_keep_and_safe_mode() {
    let w = world();
    let id = menu(&desk(&w).1).stable.clone();
    apply(&w, &id, "F3", "save", None);
    w.vise("0.9.8");
    w.put(MENU, r#"{"ui":{"toggle_vk":115}}"#);
    assert_eq!(menu(&desk(&w).1).issue.as_deref(), Some("update"));
    send(&w, json!({"op":"keep","stable":id})).unwrap();
    assert!(menu(&desk(&w).1).issue.is_none());
    let mut state = crate::state::InstallState::load(&w.session.dirs, &w.id).unwrap();
    state.safe_mode = Some(crate::state::SafeMode {
        ours: vec![],
        foreign: vec![],
        since: "now".into(),
    });
    state.save(&w.session.dirs).unwrap();
    let before = w.snapshot();
    assert!(
        send(
            &w,
            json!({"op":"edit","stable":id,"key":"F5","kind":"save"})
        )
        .is_err()
    );
    assert_eq!(before, w.snapshot());
}

#[cfg(windows)]
#[test]
fn denied_replacement_never_claims_success() {
    let w = world();
    let id = menu(&desk(&w).1).stable.clone();
    let mut q = json!({"op":"edit","stable":id,"key":"F10","kind":"save"});
    let preview = send(&w, q.clone()).unwrap().unwrap();
    assert!(!preview.conflicts.is_empty());
    q["commit"] = preview.token.into();
    let dest = w.exe.join(MENU);
    let bytes = fs::read(&dest).unwrap();
    let extra = w.temp.path().join("extra");
    fs::hard_link(&dest, &extra).unwrap();
    assert!(send(&w, q).is_err());
    assert_eq!(bytes, fs::read(&dest).unwrap());
    assert!(desk(&w).1.workspace.data.history.is_empty());
}

#[test]
fn export_scope_and_destinations() {
    let w = world();
    let r = desk(&w).1;
    let q =
        serde_json::from_value(json!({"format":"csv","current":true,"ids":[],"available":[1,2]}))
            .unwrap();
    let out = keys::render(&r, &q).unwrap();
    assert_eq!(std::str::from_utf8(&out).unwrap().lines().count(), 3);
    for name in [
        w.exe.join("test.csv"),
        w.session.dirs.home.join("test.csv"),
        w.temp.path().join("export.json"),
        w.temp.path().join("missing/export.csv"),
    ] {
        assert!(keys::save_export(&w.session, &name, &q, &out).is_err());
        assert!(!name.exists());
    }
    let path = w.temp.path().join("test.csv");
    keys::save_export(&w.session, &path, &q, &out).unwrap();
    assert_eq!(fs::read(&path).unwrap(), out);
    let q=serde_json::from_value(json!({"format":"csv","current":true,"ids":[menu(&r).id],"labels":{(menu(&r).id.clone()):["Pétrole","α, \"β\"\nγ"]}})).unwrap();
    assert!(
        String::from_utf8(keys::render(&r, &q).unwrap())
            .unwrap()
            .contains("\"α, \"\"β\"\"\nγ\"")
    );
}

#[test]
fn expanded_numeric_rebind_round_trip_and_unsupported_key() {
    let w = world();
    let id = menu(&desk(&w).1).stable.clone();
    let snapshot = w.snapshot();
    assert!(
        send(
            &w,
            json!({"op":"edit","stable":id,"key":"NumpadEnter","kind":"save"})
        )
        .is_err()
    );
    assert_eq!(snapshot, w.snapshot());
    apply(&w, &id, "Backspace", "save", None);
    assert_eq!(menu(&desk(&w).1).chord, "Backspace");
    apply(&w, &id, "1", "save", None);
    assert_eq!(menu(&desk(&w).1).chord, "1");
    apply(&w, &id, "Numpad1", "save", None);
    assert_eq!(menu(&desk(&w).1).chord, "Numpad1");
    apply(&w, &id, "1", "undo", None);
    assert_eq!(menu(&desk(&w).1).chord, "1");
}
