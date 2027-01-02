use super::*;
use crate::key_bindings::{self as keys, Cache, Context, Report};
use std::time::Instant;

fn observe(w: &World) -> Report {
    let ctx = Context::new(&w.session, &w.scan(), "fixture".into()).unwrap();
    let mut r = keys::scan(&ctx, &mut Cache::default());
    keys::apply_reviews(&w.session, &mut r, true).unwrap();
    r
}
mod discovery;
mod preview30;
fn world() -> World {
    let w = World::new();
    w.vise("0.9.7");
    w.put("plugins/vise-luau.asi", "host");
    w.put("plugins/vise-menu.asi", "menu");
    w.put(
        "plugins/vise-menu-settings.json",
        r#"{"ui":{"toggle_vk":115,"width":115}}"#,
    );
    w.put("scripts/auto_tracker.luau","-- F10\nprint('F10 snapshot')\nif vise.input.just_pressed(\"F10\") then\nif enabled then snapshot() end end");
    w.put(
        "scripts/status-hud.luau",
        "local CONFIG = {\n menu_key = 'F12',\n}\n-- VISE F4",
    );
    w
}
#[test]
fn kb03_04_05_examples() {
    let w = world();
    w.put(
        "custom/VarIableWeather.ini",
        "dev=0\n;F1-F12\ndevKey=F10\nNextKey=PageUp",
    );
    w.put("custom/ViceHook.ini", "reload_key=145\nwidth=115");
    w.put("custom/test.cfg", "hotkey=0x73");
    w.put("plugins/layout.toml", "toggle_key='VK_F4'");
    w.put(
        "scripts/x.lua",
        "local k = 'F4'\nif is_key_pressed(k) then end",
    );
    let before = w.snapshot();
    let r = observe(&w);
    assert_eq!(w.snapshot(), before);
    assert!(r.complete, "{:?}", r.warnings);
    assert_eq!(r.actions.iter().filter(|a| a.key == 4).count(), 4);
    assert!(
        r.actions
            .iter()
            .any(|a| a.name == "viseMenu" && a.confidence == "configured" && a.active)
    );
    let f10 = r.groups.iter().find(|g| g.key == 10).unwrap();
    assert_eq!((f10.kind, f10.participants.len()), ("possible", 3));
    assert_eq!(r.actions.iter().filter(|a| a.name == "snapshot").count(), 1);
    assert!(r.actions.iter().any(|a| a.key == 10 && !a.active));
    assert!(
        r.actions
            .iter()
            .any(|a| a.name == "hudMenu" && a.key == 12 && a.confidence == "default")
    );
    w.put("scripts/status-hud.json", r#"{"menu_key":"unknown"}"#);
    assert!(
        observe(&w)
            .actions
            .iter()
            .any(|a| a.name == "hudMenu" && a.key == 12 && a.confidence == "default")
    );
    w.put("scripts/status-hud.json", r#"{"menu_key":"F3"}"#);
    let r = observe(&w);
    assert!(
        r.actions
            .iter()
            .any(|a| a.name == "hudMenu" && a.key == 3 && a.default.as_deref() == Some("F12"))
    );
    assert!(!r.actions.iter().any(|a| a.key == 12));
}
#[test]
fn kb02_07_redirects_exclusions_and_unknown() {
    let mut w = World::new();
    w.session.config.installs[0].build_id = "victory-bogdy".into();
    w.vise("0.9.7");
    w.put(
        "vise.ini",
        "[core]\nplugins_dir = extensions\nscripts_dir = extensions/lua",
    );
    for p in [
        "extensions/shvi/plugins",
        "extensions/lua",
        "examples",
        "lib",
        "locale",
        "backups",
        "vendor",
        "saves",
        "staging",
    ] {
        fs::create_dir_all(w.exe.join(p)).unwrap();
        if !p.contains('/') {
            w.put(&format!("{p}/ignored.lua"), "is_key_down('F12')")
        }
    }
    w.put("extensions/LootGoblinScriptHookVI.asi", "bridge");
    w.put("extensions/shvi/plugins/project.asi", "plugin");
    w.put("extensions/shvi/plugins/project.ini", "ToggleKey=F2");
    w.put("extensions/vise-luau.asi", "lua");
    w.put("extensions/unknown.asi", "F12");
    w.put("extensions/lua/test.luau", "vise.input.just_pressed('F3')");
    w.put(
        "extensions/lua/off.luau.off",
        "vise.input.just_pressed('F12')",
    );
    w.put(
        "settings.xml",
        r#"<controls><command action="Open" key="F1"/></controls>"#,
    );
    w.put(
        "README.md",
        "## Compatibility\nF12 - other mod\n## Controls\n| F9 | Toggle radar |",
    );
    let r = observe(&w);
    assert!(!r.actions.iter().any(|a| a.key == 12 && a.active));
    assert!(r.actions.iter().any(|a| a.key == 12 && !a.active));
    assert_eq!(
        r.actions
            .iter()
            .filter(|a| a.key == 2 && a.loader == "shvi" && a.active)
            .count(),
        1
    );
    assert!(
        r.actions
            .iter()
            .any(|a| a.key == 3 && a.loader == "vise" && a.project.is_none())
    );
    assert!(r.actions.iter().any(|a| a.key == 1 && a.name == "Open"));
    assert!(
        r.actions
            .iter()
            .any(|a| a.key == 9 && a.name == "Toggle radar")
    );
    assert!(r.unknown.iter().any(|p| p.ends_with("unknown.asi")));
}
fn pairs() -> World {
    let mut w = World::new();
    w.session.config.installs[0].version = None;
    w.vise("0.9.8");
    for (name, key) in [
        ("A", "Ctrl+F6"),
        ("B", "Ctrl+F6"),
        ("C", "Shift+F6"),
        ("D", "Shift+F6"),
    ] {
        w.put(&format!("plugins/{name}.asi"), name);
        w.put(&format!("plugins/{name}.ini"), format!("toggle_key={key}"));
    }
    w
}
#[test]
fn kb06_08_independent_groups_and_review() {
    let w = pairs();
    let mut r = observe(&w);
    assert_eq!((r.groups.len(), r.unresolved), (2, 1));
    assert!(r.groups.iter().all(|g| g.kind == "conflict"));
    let ids = r.groups.iter().map(|g| g.id.clone()).collect::<Vec<_>>();
    keys::decide(&w.session, &mut r, &ids[0], "keep").unwrap();
    assert_eq!(observe(&w).unresolved, 1);
    keys::decide(&w.session, &mut r, &ids[1], "keep").unwrap();
    let mut restarted = observe(&w);
    assert_eq!(restarted.unresolved, 0);
    keys::decide(&w.session, &mut restarted, &ids[1], "reopen").unwrap();
    assert_eq!(observe(&w).unresolved, 1);
    w.put("plugins/A.ini", "key=F1\ncontext=menu");
    w.put("plugins/B.ini", "key=F1\ncontext=gameplay");
    w.put("plugins/C.ini", "key=Ctrl+F6");
    let r = observe(&w);
    assert!(r.groups.iter().all(|g| g.kind == "contextual"));
    assert_eq!(r.unresolved, 0);
    w.put("plugins/C.ini", "key=F6");
    assert!(
        observe(&w)
            .groups
            .iter()
            .any(|g| g.kind == "possible" && g.reason == "modifier")
    );
}
#[test]
fn kb01_09_10_11_14_expiry_and_storage() {
    let w = world();
    fs::create_dir_all(&w.session.dirs.home).unwrap();
    fs::write(
        w.session.dirs.config_file(),
        serde_json::to_vec(&w.session.config).unwrap(),
    )
    .unwrap();
    fs::write(
        w.session.dirs.home.join("prior-profile.json"),
        br#"{"version":"0.1.0-preview.27"}"#,
    )
    .unwrap();
    let other = World::new();
    let ctx = Context::new(&w.session, &w.scan(), "1".into()).unwrap();
    assert!(ctx.validate(&other.session, &w.id).is_err());
    let before = w.snapshot();
    let fingerprint = |files: &BTreeMap<PathBuf, Option<String>>| {
        let relative: BTreeMap<_, _> = files
            .iter()
            .filter_map(|(p, h)| {
                let rel = p.strip_prefix(w.temp.path()).unwrap();
                (!rel.starts_with("profile/reviewed-key-bindings")).then_some((rel, h))
            })
            .collect();
        sha256_bytes(&serde_json::to_vec(&relative).unwrap())
    };
    println!("KB14 before {}", fingerprint(&before));
    let mut r = observe(&w);
    let id = r.groups.iter().find(|g| g.key == 10).unwrap().id.clone();
    assert!(keys::decide(&other.session, &mut r, &id, "keep").is_err());
    assert_eq!(before, w.snapshot());
    keys::decide(&w.session, &mut r, &id, "keep").unwrap();
    let path = w
        .session
        .dirs
        .home
        .join("reviewed-key-bindings")
        .join(format!("{}.json", w.id));
    let restarted = Session::open_at(
        w.session.dirs.home.clone(),
        Arc::new(Offline),
        Arc::new(SystemProbe),
    )
    .unwrap();
    let context = Context::new(
        &restarted,
        &scan(&restarted, &w.id, None).unwrap(),
        "restarted".into(),
    )
    .unwrap();
    let mut next = keys::scan(&context, &mut Cache::default());
    keys::apply_reviews(&restarted, &mut next, true).unwrap();
    assert!(next.groups.iter().any(|g| g.id == id && g.reviewed));
    let after = w.snapshot();
    println!("KB14 after  {}", fingerprint(&after));
    assert_eq!(fingerprint(&before), fingerprint(&after));
    assert!(
        after
            .iter()
            .all(|(p, h)| p == &path || p == path.parent().unwrap() || before.get(p) == Some(h))
    );
    assert!(before.iter().all(|(p, h)| after.get(p) == Some(h)));
    let saved = fs::read(&path).unwrap();
    w.put("broken.json", "{");
    w.put("big.cfg", vec![b' '; 2 * 1024 * 1024 + 1]);
    w.put("scripts/auto_tracker.luau", "-- removed");
    let mut r = observe(&w);
    assert!(!r.complete && r.warnings.contains_key("size") && r.warnings.contains_key("syntax"));
    assert!(keys::decide(&w.session, &mut r, &id, "keep").is_err());
    assert_eq!(saved, fs::read(&path).unwrap());
    w.put("broken.json", "{}");
    w.put("big.cfg", "");
    let mut r = observe(&w);
    assert!(r.complete && r.unresolved == 1);
    assert!(keys::decide(&w.session, &mut r, &id, "keep").is_err());
    assert_ne!(saved, fs::read(&path).unwrap());
    fs::write(&path, "invalid").unwrap();
    let mut r = observe(&w);
    assert!(r.warnings.contains_key("storage"));
    let id = r.groups[0].id.clone();
    assert!(keys::decide(&w.session, &mut r, &id, "keep").is_err());
    assert_eq!(fs::read(&path).unwrap(), b"invalid");
    fs::write(&path, saved).unwrap();
    fs::write(path.with_extension("tmp"), "busy").unwrap();
    assert!(keys::decide(&w.session, &mut r, &id, "keep").is_err());
    assert_eq!(fs::read(path.with_extension("tmp")).unwrap(), b"busy");
}
#[test]
fn kb09_owner_and_loader_identity() {
    let w = pairs();
    let mut r = observe(&w);
    for g in r.groups.clone() {
        keys::decide(&w.session, &mut r, &g.id, "keep").unwrap()
    }
    w.put("plugins/A.asi", "replaced");
    let r = observe(&w);
    assert_eq!(r.groups.iter().filter(|g| g.reviewed).count(), 1);
    w.put("other.ini", "key=F2");
    assert_eq!(observe(&w).groups.iter().filter(|g| g.reviewed).count(), 1);
    w.put("plugins/C.ini", "toggle_key=F1");
    assert!(!observe(&w).groups.iter().any(|g| g.reviewed));
}
#[test]
fn kb13_bounded_cold_warm() {
    let w = world();
    let cache = w.exe.join("cache");
    fs::create_dir_all(&cache).unwrap();
    for i in 0..3000 {
        fs::write(cache.join(format!("{i}.json")), "malformed").unwrap()
    }
    let dir = w.exe.join("extensions/deep/config");
    fs::create_dir_all(&dir).unwrap();
    for i in 0..300 {
        fs::write(dir.join(format!("{i}.cfg")), "[other]\nwidth=115").unwrap()
    }
    let before = w.snapshot();
    let ctx = Context::new(&w.session, &w.scan(), "1".into()).unwrap();
    let mut cache = Cache::default();
    for pass in ["cold", "warm"] {
        let start = Instant::now();
        let r = keys::scan(&ctx, &mut cache);
        println!(
            "KB13 {pass} {:?} visited={} checked={} bytes={} reused={} skipped={} {:?}",
            start.elapsed(),
            r.visited,
            r.checked,
            r.bytes,
            r.reused,
            r.skipped,
            r.warnings
        );
        assert!(r.complete && r.visited < 400 && r.checked >= 300);
        if pass == "warm" {
            assert_eq!(r.checked, r.reused)
        }
    }
    assert_eq!(before, w.snapshot());
}

#[test]
fn kb03_literals_comments_data_and_modifiers() {
    let w = world();
    w.put(
        "scripts/controls.luau",
        r#"
      print("is_key_down('F1')")
      --[=[ if vise.input.just_pressed("F1") then end ]=]
      local CONFIG = { mode = "F3" }
      if vise.input.just_pressed(CONFIG.mode) then Mode() end
      if vise.input.is_down('CTRL') and vise.input.just_pressed('F2') then Panel() end
      if vise.input.just_pressed(loadSaved()) then end
    "#,
    );
    w.put(
        "plugins/vise-menu-settings.json",
        r#"{"ui":{"toggle_vk":45}}"#,
    );
    w.put(
        "loose.json",
        r#"{"apiKey":115,"name":"F1","keyboard":{"action":"Focus","key":"F2","shift":true}}"#,
    );
    let r = observe(&w);
    assert!(r.complete);
    assert!(!r.actions.iter().any(|a| matches!(a.key, 1 | 4)));
    assert!(
        r.actions
            .iter()
            .any(|a| a.chord == "Ctrl+F2" && a.name == "Panel")
    );
    assert!(
        r.actions
            .iter()
            .any(|a| a.chord == "Shift+F2" && a.name == "Focus" && a.confidence == "uncertain")
    );
    assert!(
        r.actions
            .iter()
            .any(|a| a.chord == "F3" && a.name == "Mode")
    );
    assert!(!r.uncertain.is_empty());
    assert!(
        r.groups
            .iter()
            .any(|g| g.key == 2 && g.kind == "contextual")
    );
}

#[test]
fn kb09_changes_after_inventory_and_moved_sources() {
    let w = pairs();
    let mut r = observe(&w);
    for g in r.groups.clone() {
        keys::decide(&w.session, &mut r, &g.id, "keep").unwrap()
    }
    w.put("plugins/E.asi", "E");
    w.put("plugins/E.ini", "toggle_key=Ctrl+F6");
    let mut r = observe(&w);
    assert_eq!(r.unresolved, 1);
    assert_eq!(r.groups.iter().filter(|g| g.reviewed).count(), 1);
    let id = r.groups.iter().find(|g| !g.reviewed).unwrap().id.clone();
    keys::decide(&w.session, &mut r, &id, "keep").unwrap();
    fs::rename(
        w.exe.join("plugins/E.ini"),
        w.exe.join("plugins/E-settings.ini"),
    )
    .unwrap();
    let r = observe(&w);
    assert_eq!(r.unresolved, 1);
    assert!(!r.groups.iter().any(|g| g.id == id));
    w.put("vise_core.dll", "updated host");
    assert_eq!(observe(&w).groups.iter().filter(|g| g.reviewed).count(), 0);
    let w = world();
    let ctx = Context::new(&w.session, &w.scan(), "1".into()).unwrap();
    w.put("scripts/auto_tracker.luau", "-- now different");
    let r = keys::scan(&ctx, &mut Cache::default());
    assert!(!r.complete && r.warnings.contains_key("changed"));
    assert!(observe(&w).complete);
}

#[test]
fn skipped_binding_files_can_be_ignored_and_restored_individually() {
    let w = world();
    w.put("scripts/invalid.ini", b"\xff");
    w.put("scripts/other.ini", b"\xff");
    let ctx = Context::new(&w.session, &w.scan(), "ignore".into()).unwrap();
    let mut cache = Cache::default();
    let file = "{scripts}/invalid.ini";
    let other = "{scripts}/other.ini";
    let before = keys::scan(&ctx, &mut cache);
    assert!(!before.complete);
    assert_eq!(before.warnings["syntax"], 2);
    assert!(keys::set_scan_ignore(&w.session, &ctx, &before, "{scripts}/", true).is_err());
    assert!(
        keys::set_scan_ignore(
            &w.session,
            &ctx,
            &before,
            "{scripts}/auto_tracker.luau",
            true
        )
        .is_err()
    );
    keys::set_scan_ignore(&w.session, &ctx, &before, file, true).unwrap();
    let after = keys::scan(&ctx, &mut cache);
    assert!(!after.complete);
    assert_eq!(after.ignored_files, [file]);
    assert_eq!(after.warnings["syntax"], 1);

    keys::set_scan_ignore(&w.session, &ctx, &after, other, true).unwrap();
    let fresh = Context::new(&w.session, &w.scan(), "fresh".into()).unwrap();
    let complete = keys::scan(&fresh, &mut Cache::default());
    assert!(complete.complete);
    assert_eq!(complete.ignored_files, [file, other]);
    assert_eq!(
        fs::read(w.exe.join("scripts/invalid.ini")).unwrap(),
        b"\xff"
    );

    keys::set_scan_ignore(&w.session, &fresh, &complete, file, false).unwrap();
    let restored = keys::scan(&fresh, &mut cache);
    assert!(!restored.complete);
    assert_eq!(restored.ignored_files, [other]);
    assert_eq!(restored.warnings["syntax"], 1);
}

#[test]
fn kb10_bounds_and_no_xml_expansion() {
    let w = World::new();
    let mut deep = w.exe.clone();
    for _ in 0..25 {
        deep.push("x")
    }
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("deep.ini"), "key=F1").unwrap();
    w.put(
        "entity.xml",
        r#"<!DOCTYPE x [<!ENTITY f SYSTEM 'file:///example'>]><key>&f;</key>"#,
    );
    w.put("oversized.cfg", "a".repeat(16385));
    w.put("invalid.ini", b"\xff\xfe\0\0");
    let r = observe(&w);
    assert!(!r.complete && r.warnings.contains_key("limit") && r.warnings["syntax"] == 3);
    assert!(r.scan_issues.iter().any(|issue| {
        issue.reason == "syntax"
            && issue.scope == "file"
            && issue.path.as_deref() == Some("invalid.ini")
            && issue.source.is_some()
            && issue.count == 1
    }));
    assert!(r.scan_issues.iter().any(|issue| {
        issue.reason == "limit" && issue.scope == "folder" && issue.path.is_some()
    }));
    assert_eq!(
        r.scan_issues.iter().map(|issue| issue.count).sum::<usize>(),
        r.skipped
    );
    let mut inventory = w.scan();
    inventory.inventory.warnings.push("unavailable".into());
    let ctx = Context::new(&w.session, &inventory, "gap".into()).unwrap();
    let r = keys::scan(&ctx, &mut Cache::default());
    assert!(!r.complete);
    assert!(r.scan_issues.iter().any(|issue| {
        issue.reason == "inventory"
            && issue.scope == "scan"
            && issue.source.is_none()
            && issue.path.is_none()
    }));
    assert!(!r.actions.iter().any(|a| a.key == 1));
}

#[cfg(windows)]
#[test]
fn kb10_windows_junction_and_locked_candidate() {
    use std::os::windows::{fs::OpenOptionsExt, process::CommandExt};
    let w = World::new();
    w.put("locked.cfg", "key=F2");
    let ctx = Context::new(&w.session, &w.scan(), "1".into()).unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(w.exe.join("locked.cfg"))
        .unwrap();
    let link = w.exe.join("loop");
    let status=std::process::Command::new("powershell.exe")
        .creation_flags(0x08000000)
        .args(["-NoProfile","-NonInteractive","-Command","$ErrorActionPreference='Stop'; New-Item -ItemType Junction -Path $env:TEST_LINK -Target $env:TEST_ROOT | Out-Null"])
        .env("TEST_LINK",&link).env("TEST_ROOT",&w.exe).status().unwrap();
    assert!(status.success());
    let r = keys::scan(&ctx, &mut Cache::default());
    assert!(crate::installation::snapshot::linked(
        &link.symlink_metadata().unwrap()
    ));
    fs::remove_dir(&link).unwrap();
    drop(lock);
    assert!(
        !r.complete && r.warnings.contains_key("link") && r.warnings.contains_key("access"),
        "{:?}",
        r.warnings
    );
    assert!(observe(&w).complete);
}

#[test]
fn kb02_exact_link_and_loader_change() {
    let mut w = world();
    let path = w
        .scan()
        .inventory
        .files
        .into_iter()
        .find(|f| f.name == "auto_tracker.luau")
        .unwrap();
    let url = "https://github.com/Matotoru/LootGoblinTracker";
    w.session
        .save_match(
            &w.id,
            &path.path,
            &path.sha256.unwrap(),
            Some(crate::manage::ModLink {
                url: url.into(),
                version: None,
                method: crate::manage::Method::Bat,
                installer_url: None,
            }),
        )
        .unwrap();
    let mut r = observe(&w);
    assert!(
        r.actions
            .iter()
            .any(|a| a.name == "snapshot" && a.project.as_deref() == Some(url))
    );
    let group = r.groups.iter().find(|g| g.key == 10).unwrap().id.clone();
    keys::decide(&w.session, &mut r, &group, "keep").unwrap();
    let ctx = Context::new(&w.session, &w.scan(), "old".into()).unwrap();
    let new = w.temp.path().join("new scripts");
    fs::create_dir(&new).unwrap();
    fs::write(
        new.join("auto_tracker.luau"),
        fs::read(path.location).unwrap(),
    )
    .unwrap();
    fs::write(w.temp.path().join("outside.ini"), "key=F1").unwrap();
    let stamp = crate::locations::current(&w.session, &w.id)
        .unwrap()
        .fingerprint;
    crate::locations::save(&mut w.session, &w.id, &stamp, "scripts", Some(new)).unwrap();
    assert!(ctx.validate(&w.session, &w.id).is_err());
    let r = observe(&w);
    assert!(!r.actions.iter().any(|a| a.key == 1));
    assert!(r.groups.iter().any(|g| g.key == 10 && !g.reviewed));
}

#[test]
fn kb_expanded_keys_detect_configuration_script_aliases_and_overlaps() {
    let w = world();
    w.put(
        "plugins/expanded.ini",
        "move_key=CONTROL+PageUp\nslot_key=1\ntool_key=F24",
    );
    w.put(
        "scripts/expanded.luau",
        r#"if vise.input.just_pressed("Ctrl+VK_PRIOR") then Jump() end
if vise.input.just_pressed("Numpad1") then Dial() end
if vise.input.just_pressed(A) then DynamicInput() end"#,
    );
    let r = observe(&w);
    assert!(
        r.actions
            .iter()
            .any(|a| a.chord == "Ctrl+PageUp" && a.name == "Jump")
    );
    assert!(r.actions.iter().any(|a| a.chord == "F24" && a.key == 24));
    let one = r.actions.iter().find(|a| a.chord == "1").unwrap();
    let pad = r.actions.iter().find(|a| a.chord == "Numpad1").unwrap();
    assert_ne!(one.key, pad.key);
    assert!(!r.actions.iter().any(|a| a.name == "DynamicInput"));
    assert!(
        r.groups
            .iter()
            .any(|g| g.kind != "contextual" && g.participants.len() == 2)
    );
}

#[test]
fn linked_lootgoblin_selects_native_settings_without_scanning_copy_or_other_games() {
    use serde_json::json;
    let w = world();
    let project = "https://github.com/Matotoru/LootGoblinTracker";
    w.put("plugins/auto_tracker.asi", "linked native bridge");
    let file = w
        .scan()
        .inventory
        .files
        .into_iter()
        .find(|file| file.name == "auto_tracker.asi")
        .unwrap();
    w.session
        .save_match(
            &w.id,
            &file.path,
            &file.sha256.unwrap(),
            Some(crate::manage::ModLink {
                url: project.into(),
                version: Some("1.7.0".into()),
                method: crate::manage::Method::Bat,
                installer_url: None,
            }),
        )
        .unwrap();
    let root = w.temp.path().join("lootgoblin");
    fs::create_dir_all(root.join("server")).unwrap();
    fs::write(root.join("LootGoblinTracker.exe"), b"fixture").unwrap();
    fs::create_dir(root.join("scripts")).unwrap();
    fs::write(
        root.join("scripts/auto_tracker.luau"),
        b"if is_key_down('F10') then end",
    )
    .unwrap();
    let mut cfg = json!({
        "vodkaDir": w.exe, "overlayMode": "native",
        "overlayConfig": { "gpsKey": 117, "markKey": 0, "menuKey": 65 }
    });
    let config = root.join("server/config.json");
    let store = w.session.dirs.home.join("portable-apps.json");
    let mut apps = json!({
        "schema": 1,
        "apps": { (crate::crypto::sha256_bytes(project.to_ascii_lowercase().as_bytes())): {
            "project": project, "method": "portable", "owner": "manual",
            "active": {"root":root,"exe":"LootGoblinTracker.exe","working":"server",
                "sha256":"fixture","release":"1.7.0","evidence":"fixture","confirmed_at":"now"},
            "previous": [], "games": {(&w.id): false}
        }}
    });
    let profile =
        |apps: &serde_json::Value| fs::write(&store, serde_json::to_vec(apps).unwrap()).unwrap();
    profile(&apps);
    let write =
        |cfg: &serde_json::Value| fs::write(&config, serde_json::to_vec(cfg).unwrap()).unwrap();
    write(&cfg);
    let r = observe(&w);
    assert!(r.complete, "{:?}", r.warnings);
    let gps = r.actions.iter().find(|a| a.name == "lootGps").unwrap();
    assert_eq!(gps.chord, "F6");
    assert_eq!(gps.default.as_deref(), Some("F7"));
    assert!(gps.active);
    assert!(gps.configurable && gps.edit.is_none());
    assert!(
        r.actions
            .iter()
            .any(|a| a.name == "lootMenu" && a.chord == "A")
    );
    assert!(!r.actions.iter().any(|a| a.name == "lootFound"));
    assert_eq!(r.actions.iter().filter(|a| a.name == "snapshot").count(), 1);
    assert!(r.groups.iter().any(|g| g.key == 6 && g.kind == "possible"));

    cfg["pluginPaused"] = json!(true);
    write(&cfg);
    assert!(
        observe(&w)
            .actions
            .iter()
            .any(|a| a.name == "lootGps" && !a.active)
    );

    cfg["vodkaDir"] = json!(w.temp.path().join("different-runner"));
    write(&cfg);
    assert!(
        !observe(&w)
            .actions
            .iter()
            .any(|a| a.loader == "application")
    );

    cfg["vodkaDir"] = json!(w.exe);
    cfg["overlayConfig"]["gpsKey"] = json!("unsupported");
    write(&cfg);
    assert!(observe(&w).warnings.contains_key("linkedSettings"));

    let id = crate::crypto::sha256_bytes(project.to_ascii_lowercase().as_bytes());
    apps["apps"][id]["games"] = json!({});
    profile(&apps);
    assert!(!observe(&w).warnings.contains_key("linkedSettings"));
}
