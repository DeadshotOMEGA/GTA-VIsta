use super::*;
mod preview23;
use crate::installation::{Draft, Tracker};
use crate::inventory::review_duplicate;

const NESTED: &str = "{mods}/shvi/plugins/auto_tracker.asi";
const EXTRA: &str = "{exe}/plugins/auto_tracker.asi";

struct GameRunning(bool);
impl crate::engine::ProcessProbe for GameRunning {
    fn running(&self, names: &[String]) -> Vec<String> {
        if self.0 { names.to_vec() } else { Vec::new() }
    }
}

fn tracker() -> World {
    let mut w = World::new();
    w.session.engine.probe = Arc::new(GameRunning(false));
    w.vise("0.9.5");
    fs::create_dir_all(w.mods.join("shvi/plugins")).unwrap();
    w.put("custom/ScriptHookVI.dll", "runtime");
    w.put("custom/shvi/plugins/auto_tracker.asi", "plugin");
    w.put("plugins/vise-luau.asi", "lua host");
    w.put("scripts/auto_tracker.luau", "script");
    w
}

#[test]
fn prelaunch_nested_plugin_can_be_reviewed_but_not_toggled() {
    let w = tracker();
    let before = w.snapshot();
    let r = w.scan();
    assert_eq!(before, w.snapshot());
    assert!(
        r.inventory.warnings.is_empty(),
        "{:?}",
        r.inventory.warnings
    );
    assert!(r.inventory.conflicts.is_empty());
    let f = r.inventory.files.iter().find(|f| f.path == NESTED).unwrap();
    assert_eq!(f.loader, "shvi");
    assert!(f.eligible && f.linkable && !f.toggle);
    assert_eq!(r.component("shvi").status, "detected");
    assert_eq!(r.file("auto_tracker.asi").status, "detected");
    let builds = w.session.builds_offline();
    let t = w.session.target(&builds, None).unwrap();
    assert!(
        w.session
            .engine
            .set_foreign_enabled(t, NESTED, false)
            .is_err()
    );
    assert_eq!(before, w.snapshot());
    let link = crate::manage::ModLink {
        url: "https://github.com/Matotoru/LootGoblinTracker".into(),
        version: Some("1.6.3".into()),
        method: crate::manage::Method::Bat,
        installer_url: None,
    };
    w.session
        .save_match(&w.id, NESTED, &sha256_bytes(b"plugin"), Some(link))
        .unwrap();
    let r = w.scan();
    let m = r
        .inventory
        .managed
        .as_ref()
        .unwrap()
        .iter()
        .find(|m| m.path == NESTED)
        .unwrap();
    assert_eq!(m.link.as_ref().unwrap().version.as_deref(), Some("1.6.3"));
    assert_eq!(
        r.file("auto_tracker.asi").project.as_deref(),
        Some("https://github.com/Matotoru/LootGoblinTracker")
    );
    w.session.engine.safe_mode_on(t).unwrap();
    assert!(w.mods.join("shvi/plugins/auto_tracker.asi").is_file());
    assert!(!w.scan().inventory.files.iter().any(|f| f.eligible));
    w.session.engine.safe_mode_off(t).unwrap();
}

#[test]
fn exact_pair_is_reviewable_and_disable_is_narrow_and_reversible() {
    let w = tracker();
    w.put("plugins/auto_tracker.asi", "plugin");
    w.put(
        "vise.log",
        concat!(
            "[INFO] vise_core bootstrap started; version=0.9.5; root=current\n",
            "[INFO] loaded plugin 'auto_tracker.asi'\n"
        ),
    );
    let before = w.snapshot();
    let report = w.scan();
    assert_eq!(w.snapshot(), before);
    assert_eq!(
        report
            .mods
            .iter()
            .find(|r| r.path == NESTED)
            .unwrap()
            .status,
        "detected"
    );
    assert_eq!(
        report.mods.iter().find(|r| r.path == EXTRA).unwrap().status,
        "loaded"
    );
    assert_eq!(report.inventory.conflicts.len(), 1);
    let c = &report.inventory.conflicts[0];
    assert_eq!(c.kind, "duplicate");
    assert_eq!(c.disable.as_deref(), Some(EXTRA));
    assert!(!c.reviewed);
    let id = &c.id;
    assert!(review_duplicate(&w.session, "other", id, "disable").is_err());
    assert!(review_duplicate(&w.session, &w.id, "stale", "disable").is_err());
    assert_eq!(before, w.snapshot());
    review_duplicate(&w.session, &w.id, id, "keep").unwrap();
    assert!(w.scan().inventory.conflicts[0].reviewed);
    assert!(review_duplicate(&w.session, &w.id, id, "disable").is_err());
    review_duplicate(&w.session, &w.id, id, "reopen").unwrap();
    assert!(!w.scan().inventory.conflicts[0].reviewed);
    review_duplicate(&w.session, &w.id, id, "disable").unwrap();
    assert!(w.scan().inventory.conflicts.is_empty());
    assert!(w.exe.join("plugins/auto_tracker.asi.off").is_file());
    assert!(w.mods.join("shvi/plugins/auto_tracker.asi").is_file());
    assert!(w.mods.join("ScriptHookVI.dll").is_file());
    assert!(w.exe.join("scripts/auto_tracker.luau").is_file());
    let builds = w.session.builds_offline();
    let t = w.session.target(&builds, None).unwrap();
    w.session
        .engine
        .set_foreign_enabled(t, EXTRA, true)
        .unwrap();
    assert_eq!(w.scan().inventory.conflicts.len(), 1);
    fs::remove_file(w.exe.join("plugins/auto_tracker.asi")).unwrap();
    assert!(w.scan().inventory.conflicts.is_empty());
}

#[test]
fn review_expires_when_new_alias_makes_a_preference_ambiguous() {
    let w = tracker();
    w.put("plugins/auto_tracker.asi", "plugin");
    let id = w.scan().inventory.conflicts.remove(0).id;
    for alias in ["aaa.asi", "zzz.asi"] {
        w.put(&format!("plugins/{alias}"), "plugin");
        let report = w.scan();
        assert_eq!(report.inventory.conflicts.len(), 3);
        assert!(
            report
                .inventory
                .conflicts
                .iter()
                .all(|c| c.disable.is_none())
        );
        assert!(review_duplicate(&w.session, &w.id, &id, "disable").is_err());
        fs::remove_file(w.exe.join("plugins").join(alias)).unwrap();
    }
    assert_eq!(w.scan().inventory.conflicts[0].id, id);
}

#[test]
fn vicehook_preference_needs_a_reviewed_rule_and_a_confirmed_bridge() {
    let w = tracker();
    w.put("custom/ViceHook.dll", "standalone");
    for file in ["Gloves.asi", "StashBag.asi", "Unknown.asi"] {
        w.put(&format!("plugins/{file}"), file);
        w.put(&format!("custom/{file}"), file);
    }
    let r = w.scan();
    assert_eq!(r.inventory.conflicts.len(), 3);
    let mut disables = r
        .inventory
        .conflicts
        .iter()
        .filter_map(|c| c.disable.as_deref())
        .collect::<Vec<_>>();
    disables.sort();
    assert_eq!(disables, ["{mods}/Gloves.asi", "{mods}/StashBag.asi"]);
    let id = &r
        .inventory
        .conflicts
        .iter()
        .find(|c| c.disable.as_deref() == Some("{mods}/Gloves.asi"))
        .unwrap()
        .id;
    w.put("ViceHook.dll", "unconfirmed bridge");
    assert!(
        w.scan()
            .inventory
            .conflicts
            .iter()
            .all(|c| c.disable.is_none())
    );
    assert!(review_duplicate(&w.session, &w.id, id, "disable").is_err());
    assert!(w.mods.join("Gloves.asi").is_file());
    fs::remove_file(w.exe.join("ViceHook.dll")).unwrap();
    let r = w.scan();
    assert!(r.inventory.roots.vicehook && !r.inventory.roots.vise_vicehook);
    assert!(r.inventory.conflicts.iter().all(|c| c.disable.is_none()));
}

#[test]
fn changes_to_either_copy_or_runtime_expire_reviews() {
    let w = tracker();
    w.put("plugins/auto_tracker.asi", "plugin");
    let original = w.scan().inventory.conflicts.remove(0);
    review_duplicate(&w.session, &w.id, &original.id, "keep").unwrap();
    w.put("custom/ScriptHookVI.dll", "replaced");
    let changed = w.scan().inventory.conflicts.remove(0);
    assert!(!changed.reviewed);
    assert_ne!(original.id, changed.id);
    assert!(review_duplicate(&w.session, &w.id, &original.id, "disable").is_err());
    w.put("custom/shvi/plugins/auto_tracker.asi", "update");
    assert!(review_duplicate(&w.session, &w.id, &changed.id, "disable").is_err());
    let current = w.scan().inventory.conflicts.remove(0);
    assert_eq!(current.kind, "version");
    assert!(current.disable.is_none());
    assert!(review_duplicate(&w.session, &w.id, &current.id, "disable").is_err());
    fs::rename(
        w.mods.join("ScriptHookVI.dll"),
        w.mods.join("ScriptHookVI.dll.off"),
    )
    .unwrap();
    assert!(w.scan().inventory.conflicts.is_empty());
}

#[test]
fn renamed_duplicates_ignore_backups_inactive_files_and_support_trees() {
    let w = tracker();
    for sub in ["scripts/lib", "scripts/examples", "plugins/.disabled"] {
        fs::create_dir_all(w.exe.join(sub)).unwrap();
    }
    for sub in ["backups", "staging", "Downloads", "drivehud"] {
        fs::create_dir_all(w.mods.join(sub)).unwrap();
        w.put(&format!("custom/{sub}/auto_tracker.asi"), "plugin");
    }
    for path in [
        "scripts/lib/main.luau",
        "scripts/examples/demo.luau",
        "plugins/.disabled/auto_tracker.asi",
        "plugins/auto_tracker.asi.off",
    ] {
        w.put(path, "plugin")
    }
    assert!(w.scan().inventory.conflicts.is_empty());
    let r = w.scan();
    let library = r
        .inventory
        .files
        .iter()
        .find(|f| f.path == "{exe}/scripts/lib/main.luau")
        .unwrap();
    assert_eq!(library.role, "support");
    assert!(library.sha256.is_some() && library.enabled);
    assert!(!library.eligible && !library.linkable && !library.toggle);
    w.put("plugins/renamed.asi", "plugin");
    let r = w.scan();
    assert_eq!(r.inventory.conflicts.len(), 1);
    let c = &r.inventory.conflicts[0];
    assert_eq!(c.kind, "renamed");
    assert!(c.disable.is_none());
    assert!(!r.inventory.files.iter().any(|f| f.eligible
        && (f.path.contains("drivehud")
            || f.path.contains("/lib/")
            || f.path.contains("/.disabled/"))));
}

#[test]
fn tracking_recognizes_nested_plugin_and_preserves_unreviewed_history() {
    let w = tracker();
    w.put("vise.ini", "[core]\nplugins_dir = extensions\n");
    let mut tr = Tracker::default();
    tr.start(
        &w.session,
        &w.id,
        Draft {
            name: "Tracker".into(),
            project: Some("https://github.com/Matotoru/LootGoblinTracker".into()),
            method: "bat".into(),
            ..Default::default()
        },
        Arc::new(|_| {}),
    )
    .unwrap();
    w.put("custom/shvi/plugins/auto_tracker.asi", "updated");
    fs::create_dir(w.exe.join("extensions")).unwrap();
    fs::create_dir(w.exe.join("mods")).unwrap();
    w.put("extensions/special.asi", "redirected plugin");
    w.put("mods/second.dll", "native");
    let r = tr.finish(&w.session, &w.id).unwrap().record.unwrap();
    assert!(r.files.iter().any(|f| f.path == NESTED && f.linkable));
    assert!(
        r.files
            .iter()
            .any(|f| f.path == "{exe}/extensions/special.asi" && f.linkable)
    );
    assert!(
        r.files
            .iter()
            .any(|f| f.path == "{exe}/mods/second.dll" && f.linkable)
    );
    tr.cancel(&w.id).unwrap();
    assert!(w.scan().inventory.installation.unwrap().history.is_empty());
}

#[test]
fn redirected_vise_folders_are_read_only_and_loader_specific() {
    let mut w = World::new();
    w.session.config.installs[0].build_id = "victory-bogdy".into();
    w.vise("0.9.5");
    w.put("plugins/auto_tracker.asi", "plugin");
    let project = "https://github.com/Matotoru/LootGoblinTracker";
    w.session
        .save_match(
            &w.id,
            EXTRA,
            &sha256_bytes(b"plugin"),
            Some(crate::manage::ModLink {
                url: project.into(),
                version: Some("1.6.3".into()),
                method: crate::manage::Method::Bat,
                installer_url: None,
            }),
        )
        .unwrap();
    w.put("vise.ini","[core]\nplugins_dir = custom/plugins\nscripts_dir = custom/lua\nenable_plugin_watch = false\n");
    fs::create_dir_all(w.exe.join("custom/plugins/shvi/plugins")).unwrap();
    fs::create_dir_all(w.exe.join("custom/lua")).unwrap();
    fs::write(
        w.exe.join("custom/plugins/LootGoblinScriptHookVI.asi"),
        "bridge",
    )
    .unwrap();
    fs::write(
        w.exe.join("custom/plugins/shvi/plugins/auto_tracker.asi"),
        "plugin",
    )
    .unwrap();
    fs::write(w.exe.join("custom/plugins/vise-luau.asi"), "lua host").unwrap();
    fs::write(w.exe.join("custom/lua/auto_tracker.luau"), "script").unwrap();
    let r = w.scan();
    assert!(r.inventory.roots.bridge && r.inventory.roots.luau);
    assert!(
        r.inventory
            .files
            .iter()
            .any(|f| f.path == EXTRA && !f.eligible && f.linkable)
    );
    assert!(!r.mods.iter().any(|m| m.path == EXTRA));
    let inactive = r.inventory.files.iter().find(|f| f.path == EXTRA).unwrap();
    assert_eq!(inactive.project.as_deref(), Some(project));
    assert!(inactive.version.is_none());
    assert!(r.inventory.conflicts.is_empty());
    assert_eq!(
        r.inventory
            .files
            .iter()
            .filter(|f| f.eligible && f.name.starts_with("auto_tracker") && !f.toggle)
            .count(),
        2
    );
    w.put("vise.ini", "plugins_dir = ../game\n");
    let r = w.scan();
    assert!(!r.inventory.warnings.is_empty());
    assert!(!r.inventory.roots.vise);
}

#[test]
fn aliases_and_collisions_do_not_authorize_new_paths() {
    let mut w = World::new();
    w.session.config.installs[0].mods_dir = Some(w.exe.join("mods"));
    fs::create_dir(w.exe.join("mods")).unwrap();
    w.put("mods/mod.dll", "mod");
    let r = w.scan();
    assert_eq!(r.inventory.roots.native.len(), 1);
    assert_eq!(r.inventory.files.len(), 1);
    w.put("mods/mod.dll.off", "backup");
    let r = w.scan();
    assert!(!r.inventory.warnings.is_empty());
    assert!(r.inventory.conflicts.is_empty());
    assert!(!r.inventory.files.iter().any(|f| f.toggle));
}

#[test]
fn running_or_colliding_targets_are_never_renamed() {
    let mut w = tracker();
    w.put("plugins/auto_tracker.asi", "plugin");
    let id = w.scan().inventory.conflicts.remove(0).id;
    w.session.engine.probe = Arc::new(GameRunning(true));
    let before = w.snapshot();
    assert!(matches!(
        review_duplicate(&w.session, &w.id, &id, "disable"),
        Err(crate::Error::GameRunning(_))
    ));
    assert_eq!(before, w.snapshot());
    w.session.engine.probe = Arc::new(GameRunning(false));
    w.put("plugins/auto_tracker.asi.off", "other");
    let before = w.snapshot();
    assert!(review_duplicate(&w.session, &w.id, &id, "disable").is_err());
    assert_eq!(before, w.snapshot());
}

#[test]
fn existing_deployment_owns_nested_plugin_without_granting_manual_file_operations() {
    let w = tracker();
    let mut state = InstallState::new(&w.id);
    state.mods.insert(
        "tracker".into(),
        serde_json::from_value(json!({
            "key":"tracker","id":"tracker","name":"Tracker","source":"official","version":"1.6.3",
            "enabled":true, "installed_at":"2026-12-20T00:00:00Z",
            "files":[{"path":NESTED,"size":6,"sha256":sha256_bytes(b"plugin")}]
        }))
        .unwrap(),
    );
    state.save(&w.session.dirs).unwrap();
    let r = w.scan();
    let file = r.inventory.files.iter().find(|f| f.path == NESTED).unwrap();
    assert_eq!(file.owner.as_deref(), Some("tracker"));
    assert!(file.eligible && !file.linkable && !file.toggle);
    assert!(
        !r.inventory
            .managed
            .as_ref()
            .unwrap()
            .iter()
            .any(|m| m.path == NESTED)
    );
    assert_eq!(r.file("auto_tracker.asi").version.as_deref(), Some("1.6.3"));
    w.put("custom/shvi/plugins/auto_tracker.asi", "new");
    assert_eq!(w.scan().file("auto_tracker.asi").version, None);
}

#[cfg(windows)]
#[test]
fn locked_files_are_reported_as_gaps() {
    use std::os::windows::fs::OpenOptionsExt;
    let w = tracker();
    w.put("plugins/auto_tracker.asi", "plugin");
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(w.exe.join("plugins/auto_tracker.asi"))
        .unwrap();
    let r = w.scan();
    assert!(!r.inventory.warnings.is_empty());
    assert!(r.inventory.conflicts.is_empty());
    assert!(
        r.inventory
            .files
            .iter()
            .any(|f| f.path == EXTRA && f.sha256.is_none() && !f.toggle && !f.linkable)
    );
    drop(lock);
    assert_eq!(w.scan().inventory.conflicts.len(), 1);
}

use crate::{
    installation::Confirmation,
    locations,
    manage::{Method, ModLink, recovery},
};

fn catalog() -> Catalog {
    Catalog {
        builds: vec![],
        mods: vec![],
        problems: vec![],
        offline: true,
        generated: None,
    }
}
fn loot() -> ModLink {
    ModLink {
        url: "https://github.com/Matotoru/LootGoblinTracker".into(),
        method: Method::Bat,
        version: Some("1.6.3".into()),
        installer_url: None,
    }
}
#[test]
fn missing_link_repair_rechecks_survivor_and_preserves_script_and_version() {
    let w = tracker();
    w.put("plugins/auto_tracker.asi", "plugin");
    let script = "{exe}/scripts/auto_tracker.luau";
    let h = sha256_bytes(b"plugin");
    for (p, sha) in [(script, sha256_bytes(b"script")), (EXTRA, h.clone())] {
        w.session.save_match(&w.id, p, &sha, Some(loot())).unwrap();
    }
    w.session
        .save_version(&w.id, EXTRA, &h, Some("custom".into()))
        .unwrap();
    fs::remove_file(w.exe.join("plugins/auto_tracker.asi")).unwrap();
    let snap = w.snapshot();
    let r = w.scan();
    assert_eq!(r.repairs.len(), 1);
    let id = &r.repairs[0].id;
    assert_eq!(r.repairs[0].new, NESTED);
    assert_eq!(snap, w.snapshot());
    w.put("plugins/second.asi", "plugin");
    assert!(w.scan().repairs.is_empty());
    assert!(recovery::repair(&w.session, &w.id, id, &catalog()).is_err());
    fs::remove_file(w.exe.join("plugins/second.asi")).unwrap();
    w.put("custom/shvi/plugins/auto_tracker.asi", "changed");
    assert!(recovery::repair(&w.session, &w.id, id, &catalog()).is_err());
    w.put("custom/shvi/plugins/auto_tracker.asi", "plugin");
    recovery::repair(&w.session, &w.id, id, &catalog()).unwrap();
    let scan = w.scan();
    let rows = scan.inventory.managed.unwrap();
    assert!(rows.iter().any(|r| r.path == script && r.link.is_some()));
    assert!(rows.iter().any(|r| r.path == NESTED
        && r.link.is_some()
        && r.installed_version.as_deref() == Some("custom")));
    assert!(scan.repairs.is_empty());
    assert!(scan.inventory.installation.unwrap().history.is_empty());
}
#[test]
fn compare_restores_only_explicit_matching_project_associations() {
    let mut w = tracker();
    w.session
        .save_match(&w.id, NESTED, &sha256_bytes(b"plugin"), Some(loot()))
        .unwrap();
    let new = w.temp.path().join("new");
    fs::create_dir_all(new.join("mods/shvi/plugins")).unwrap();
    let exe = new.join("vodka.exe");
    fs::write(&exe, "new").unwrap();
    fs::write(new.join("mods/ScriptHookVI.dll"), "runtime").unwrap();
    let file = new.join("mods/shvi/plugins/auto_tracker.asi");
    fs::write(&file, "plugin").unwrap();
    let id = w.session.config.upsert_install(Install {
        id: Install::id_for(&exe),
        exe,
        mods_dir: Some(new.join("mods")),
        ..w.session.config.installs[0].clone()
    });
    w.session.config.active = Some(id.clone());
    let compare = || recovery::compare(&w.session, &id, &w.id, &catalog()).unwrap();
    let before = w.snapshot();
    let comp = compare();
    assert_eq!(before, w.snapshot());
    let group = comp.groups.iter().find(|g| g.review.is_some()).unwrap();
    let token = group.review.as_deref().unwrap();
    let restore = || recovery::restore(&w.session, &id, &w.id, token, &[NESTED.into()], &catalog());
    fs::write(&file, "replacement").unwrap();
    assert!(restore().is_err());
    fs::write(&file, "plugin").unwrap();
    restore().unwrap();
    assert!(restore().is_err());
    assert!(compare().groups.iter().all(|g| g.review.is_none()));
    assert!(
        crate::installation::previous(&w.session, &id)
            .unwrap()
            .is_empty()
    );
}
#[test]
fn complete_inventory_detects_new_overwritten_reenabled_and_existing_conflicts() {
    for change in ["added", "overwrite", "enabled", "existing"] {
        let w = tracker();
        match change {
            "overwrite" => w.put("plugins/auto_tracker.asi", "old bytes"),
            "enabled" => w.put("plugins/auto_tracker.asi.off", "plugin"),
            "existing" => w.put("plugins/auto_tracker.asi", "plugin"),
            _ => {}
        }
        let draft = || Draft {
            name: "Loot".into(),
            project: Some(loot().url),
            method: "bat".into(),
            ..Default::default()
        };
        let mut tr = Tracker::default();
        tr.start(&w.session, &w.id, draft(), Arc::new(|_| {}))
            .unwrap();
        if change == "enabled" {
            fs::remove_file(w.exe.join("plugins/auto_tracker.asi.off")).unwrap()
        }
        w.put("plugins/auto_tracker.asi", "plugin");
        w.put("scripts/extra.luau", "extra");
        let r = tr.finish(&w.session, &w.id).unwrap();
        assert_eq!(r.conflicts[0].change, change);
        if change == "existing" {
            assert!(r.review_token.is_none());
            tr.cancel(&w.id).unwrap();
            continue;
        }
        assert_eq!(r.conflicts[0].original, NESTED);
        let record = r.record.unwrap();
        assert!(
            record
                .files
                .iter()
                .all(|f| f.path != EXTRA || (!f.selected && !f.linkable))
        );
        let choice = |link| Confirmation {
            id: record.id.clone(),
            draft: draft(),
            paths: vec!["{exe}/scripts/extra.luau".into()],
            link,
        };
        for link in [true, false] {
            assert!(tr.save(&w.session, &w.id, choice(link)).is_err())
        }
        assert!(
            crate::installation::previous(&w.session, &w.id)
                .unwrap()
                .is_empty()
        );
        tr.save_reviewed(&w.session, &w.id, choice(false), r.review_token.as_deref())
            .unwrap();
        assert_eq!(
            crate::installation::previous(&w.session, &w.id)
                .unwrap()
                .len(),
            1
        );
    }
}
#[test]
fn stores_separate_locations_without_moving_files_and_rejects_stale_updates() {
    let mut w = tracker();
    let saves = w.temp.path().join("saves");
    fs::create_dir(&saves).unwrap();
    fs::write(saves.join("keep"), "untouched").unwrap();
    let stamp = locations::current(&w.session, &w.id).unwrap().fingerprint;
    assert!(locations::launcher(&w.session, &w.id, &stamp).is_err());
    assert!(locations::save(&mut w.session, &w.id, &stamp, "game", Some(saves.clone())).is_err());
    locations::save(&mut w.session, &w.id, &stamp, "saves", Some(saves.clone())).unwrap();
    assert!(locations::save(&mut w.session, &w.id, &stamp, "saves", None).is_err());
    assert!(
        w.session
            .set_storage(crate::packages::Folder::Applications, Some(saves.clone()))
            .is_err()
    );
    let stamp = locations::current(&w.session, &w.id).unwrap().fingerprint;
    assert!(
        locations::save(
            &mut w.session,
            &w.id,
            &stamp,
            "plugins",
            Some(saves.clone())
        )
        .is_err()
    );
    let folder = w.exe.join("redirect");
    fs::create_dir(&folder).unwrap();
    w.put("redirect/other.asi", "other");
    locations::save(
        &mut w.session,
        &w.id,
        &stamp,
        "plugins",
        Some(folder.clone()),
    )
    .unwrap();
    let scan = w.scan();
    assert_eq!(scan.inventory.roots.plugins, folder);
    assert!(scan.inventory.files.iter().any(|f| f.name == "other.asi"));
    assert_eq!(fs::read_to_string(saves.join("keep")).unwrap(), "untouched");
}
#[cfg(windows)]
#[test]
fn explicit_harmless_launcher_uses_selected_cwd() {
    let mut w = tracker();
    let exe = std::env::current_exe().unwrap();
    let wd = w.temp.path().join("working folder");
    fs::create_dir(&wd).unwrap();
    for (key, path) in [("launcher", exe), ("working", wd.clone())] {
        let stamp = locations::current(&w.session, &w.id).unwrap().fingerprint;
        locations::save(&mut w.session, &w.id, &stamp, key, Some(path)).unwrap();
    }
    let loc = locations::current(&w.session, &w.id).unwrap();
    let output = locations::launcher(&w.session, &w.id, &loc.fingerprint)
        .unwrap()
        .args([
            "--exact",
            "frameworks::tests::inventory::launcher_child_echo",
            "--nocapture",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success()
            && String::from_utf8_lossy(&output.stdout).contains(&wd.display().to_string()),
        "{output:?}"
    );
}
#[test]
fn launcher_child_echo() {
    println!("{}", std::env::current_dir().unwrap().display());
}
#[test]
fn preview_21_settings_and_offline_portwatch_link_survive_a_round_trip() {
    let mut w = tracker();
    let cfg = w.session.dirs.config_file();
    let mut value = serde_json::to_value(&w.session.config).unwrap();
    for k in ["locations", "portwatch", "applications_dir"] {
        value.as_object_mut().unwrap().remove(k);
    }
    crate::config::write_json_atomic(&cfg, &value).unwrap();
    w.session.config = crate::config::AppConfig::load(&cfg).unwrap();
    assert!(w.session.config.locations.is_empty());
    let feed = json!({"rows":[{"id":"extendedshops","repo":"iMex6K/ExtendedShops","name":"Extended Shops"}],"etag":null,"until":0,"updated":1,"stale":true});
    for key in ["snapshot", "lab"] {
        crate::config::write_json_atomic(
            &w.session.dirs.cache().join(format!("portwatch-{key}.json")),
            &feed,
        )
        .unwrap();
    }
    let url = "https://portwatch-vi.xyz/mods/#extendedshops";
    let repo = "https://github.com/iMex6K/ExtendedShops";
    let prior = w.snapshot();
    let preview = crate::portwatch::view(&w.session, Some(url), false)
        .unwrap()
        .preview
        .unwrap();
    assert!(!preview.existing);
    assert_eq!(w.snapshot(), prior);
    assert!(crate::portwatch::link(&mut w.session, &loot().url, Some(url), true).is_err());
    assert!(
        crate::portwatch::link(&mut w.session, repo, Some(url), true)
            .unwrap()
            .is_some()
    );
    assert!(
        crate::portwatch::link(&mut w.session, repo, Some(url), true)
            .unwrap()
            .is_none()
    );
    w.session.config = crate::config::AppConfig::load(&cfg).unwrap();
    assert_eq!(
        crate::portwatch::view(&w.session, None, false)
            .unwrap()
            .entries
            .len(),
        1
    );
    crate::portwatch::link(&mut w.session, repo, None, false).unwrap();
    assert!(w.session.config.portwatch.is_empty());
    assert_eq!(w.session.config.sources.len(), 1);
    assert_eq!(w.session.config.active.as_ref(), Some(&w.id));
}
#[test]
fn matches_three_bundles_without_guessing_runtime_version() {
    let w = tracker();
    for version in ["1.6.1", "1.6.2", "1.6.3"] {
        let id = sha256_bytes(version.as_bytes());
        let receipt = json!({"download":"none","size":0,"stage":null,"entries":[],"payloads":{"build/ScriptHookVI.dll":sha256_bytes(b"runtime")},
            "info":{"id":id,"key":"sample","name":"Loot","project":loot().url,"version":version,"url":"https://example.org/one","status":"staged","downloads":false,
            "filename":"fixture.zip","digest":"x","files":[],"method":"manual","downloaded_at":"2026"}});
        crate::config::write_json_atomic(
            &w.session.dirs.home.join(format!("packages/{id}.json")),
            &receipt,
        )
        .unwrap();
    }
    let r = w.scan();
    assert_eq!(
        r.distributions.len(),
        3,
        "{:?} / {:?} / {}",
        r.component("shvi"),
        r.inventory
            .files
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case("ScriptHookVI.dll")),
        crate::packages::payload_matches(&w.session.dirs).len()
    );
    assert!(r.component("shvi").version.is_none());
}
