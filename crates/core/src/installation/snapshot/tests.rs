use super::*;
use crate::paths::Roots;
use tempfile::TempDir;

fn fixture() -> (TempDir, Scope) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    let roots = Roots {
        exe: root.join("runner"),
        mods: root.join("redirected"),
        root: root.clone(),
    };
    fs::create_dir(&roots.exe).unwrap();
    fs::create_dir(&roots.mods).unwrap();
    (
        dir,
        Scope {
            roots,
            game: Some(root.join("game")),
            extra: vec![],
        },
    )
}

fn put(dir: &Path, rel: &str, contents: &str) {
    let path = dir.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

#[test]
fn snapshots_track_installs_and_moves_beyond_the_asi_roots() {
    let (_dir, scope) = fixture();
    let mods = &scope.roots.mods;
    let exe = &scope.roots.exe;
    put(mods, "addon.asi", "moved");
    put(mods, "same.dll", "same");
    put(mods, "modified.dll", "old");
    put(mods, "gone.txt", "removed");
    let start = capture(&scope).unwrap();
    fs::create_dir(exe.join("plugins")).unwrap();
    fs::rename(mods.join("addon.asi"), exe.join("plugins/renamed.asi")).unwrap();
    put(mods, "modified.dll", "new");
    fs::remove_file(mods.join("gone.txt")).unwrap();
    put(exe, "scripts/nested/load.luau", "print(1)");
    put(exe, "ViceHook.dll", "loader");
    put(exe, "vise.ini", "state");
    put(exe, ".vise-install-manifest.json", "{}");
    put(exe, "other.dll", "unrelated");
    put(exe, "mods/unused.dll", "default folder");
    put(mods, "rpf/common.rpf", "pack");
    put(mods, "WardrobeStudio-setup-backup/old.dll", "backup");
    put(mods, "temporary.tmp", "temporary");
    put(mods, "setup.log", "diagnostics");
    put(mods, "setup.log.1", "old diagnostics");
    let game = scope.game.as_ref().unwrap();
    put(game, "pack/wardrobe000/bundle/file.meta", "asset");
    put(game, "pack/wardrobe-old/foreign.rpf", "foreign");
    put(game, "pack/wardrobe00/foreign.rpf", "foreign");
    put(game, "pack/unrelated/game.rpf", "unrelated");
    let end = capture(&scope).unwrap();
    assert!(end.warnings.is_empty());
    let diff = diff(&start, &end);
    assert_eq!(diff.len(), 9);
    assert!(diff.iter().all(|row| !row.selected && !row.linkable));
    let file = |name: &str| diff.iter().find(|f| f.path == name).unwrap();
    let moved = file("{exe}/plugins/renamed.asi");
    assert_eq!(moved.change, "moved");
    assert_eq!(moved.from.as_deref(), Some("{mods}/addon.asi"));
    assert_eq!(moved.previous_sha256, moved.sha256);
    let modified = file("{mods}/modified.dll");
    assert_eq!(modified.change, "modified");
    assert_ne!(modified.previous_sha256, modified.sha256);
    let removed = file("{mods}/gone.txt");
    assert_eq!(removed.change, "removed");
    assert!(removed.sha256.is_none() && removed.previous_sha256.is_some());
    for path in [
        "{exe}/scripts/nested/load.luau",
        "{exe}/ViceHook.dll",
        "{exe}/vise.ini",
        "{exe}/.vise-install-manifest.json",
        "{mods}/rpf/common.rpf",
        "{game}/pack/wardrobe000/bundle/file.meta",
    ] {
        assert_eq!(file(path).change, "added");
        assert!(file(path).sha256.is_some());
    }
}

#[test]
fn duplicate_hashes_and_empty_files_do_not_prove_moves() {
    let (_dir, scope) = fixture();
    let mods = &scope.roots.mods;
    put(mods, "a.dll", "shared");
    put(mods, "b.dll", "shared");
    put(mods, "empty.txt", "");
    let start = capture(&scope).unwrap();
    fs::rename(mods.join("a.dll"), mods.join("c.dll")).unwrap();
    fs::rename(mods.join("empty.txt"), mods.join("created.txt")).unwrap();
    let end = capture(&scope).unwrap();
    let changes = diff(&start, &end);
    assert_eq!(changes.len(), 4);
    assert!(changes.iter().all(|f| f.from.is_none()));
    assert!(diff(&end, &end).is_empty());
}

#[test]
fn unreadable_or_incomplete_files_never_look_like_removals() {
    let (_dir, scope) = fixture();
    let mods = &scope.roots.mods;
    put(mods, "locked.dll", "old");
    let start = capture(&scope).unwrap();
    let mut partial = Scan {
        entries: MAX_ENTRIES,
        bytes: 2,
        out: start_snapshot(&scope),
    };
    partial.visit(mods, "{mods}", Area::Tree, 0);
    assert!(!partial.out.warnings.is_empty());
    assert!(diff(&start, &partial.out).is_empty());
    assert!(diff(&partial.out, &start).is_empty());
    let mut limited = Scan {
        entries: 0,
        bytes: MAX_TOTAL,
        out: start_snapshot(&scope),
    };
    limited.visit(mods, "{mods}", Area::Tree, 0);
    assert!(!limited.out.warnings.is_empty());
    assert!(diff(&start, &limited.out).is_empty());
    let mut wrong = start_snapshot(&scope);
    wrong.scope.game = None;
    assert!(diff(&start, &wrong).is_empty());
}

fn start_snapshot(scope: &Scope) -> Snapshot {
    Snapshot {
        files: BTreeMap::new(),
        warnings: vec![],
        scope: scope.clone(),
        gaps: BTreeSet::new(),
    }
}

#[cfg(windows)]
#[test]
fn windows_file_locked_by_installer_is_a_gap_not_a_removal() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_dir, scope) = fixture();
    let mods = &scope.roots.mods;
    put(mods, "shared.dll", "locked");
    let start = capture(&scope).unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(mods.join("shared.dll"))
        .unwrap();
    put(mods, "new.asi", "added");
    let partial = capture(&scope).unwrap();
    assert_eq!(partial.warnings.len(), 1);
    assert!(partial.warnings[0].contains("{mods}/shared.dll"));
    let changes = diff(&start, &partial);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].path, "{mods}/new.asi");
    drop(lock);
    assert!(capture(&scope).unwrap().warnings.is_empty());
}

#[test]
fn broad_or_overlapping_mod_overrides_never_start_tracking() {
    let (_dir, scope) = fixture();
    for mods in [
        scope.roots.root.clone(),
        scope.roots.exe.clone(),
        scope.roots.exe.join("plugins/extra"),
        scope.roots.exe.join("scripts"),
        scope.game.clone().unwrap(),
        scope.game.clone().unwrap().join("pack/wardrobe000"),
    ] {
        let mut wrong = scope.clone();
        wrong.roots.mods = mods;
        assert!(capture(&wrong).is_err());
        assert!(!Watch::start(&wrong, Arc::new(|_| {})).warnings().is_empty());
    }
}

#[cfg(unix)]
#[test]
fn never_traverse_a_symlink() {
    let (dir, scope) = fixture();
    let other = dir.path().join("outside");
    put(&other, "foreign.dll", "private");
    std::os::unix::fs::symlink(&other, scope.roots.mods.join("copy")).unwrap();
    std::os::unix::fs::symlink(&other, scope.roots.exe.join("scripts")).unwrap();
    let snapshot = capture(&scope).unwrap();
    assert!(snapshot.files.is_empty());
    assert_eq!(snapshot.warnings.len(), 2);
}

#[test]
fn live_notifications_ignore_unrelated_paths_and_the_diff_sees_new_folders() {
    use std::{sync::mpsc, time::Duration};
    let (_dir, scope) = fixture();
    let (tx, rx) = mpsc::channel();
    let watch = Watch::start(
        &scope,
        Arc::new(move |n| {
            let _ = tx.send(n);
        }),
    );
    let before = capture(&scope).unwrap();
    assert!(watch.warnings().is_empty());
    assert!(!relevant(
        &scope.roots.exe.join("unrelated.exe"),
        &scope.roots.exe,
        Area::Loader
    ));
    assert!(!relevant(
        &scope.roots.mods.join("noise.log"),
        &scope.roots.mods,
        Area::Tree
    ));
    put(&scope.roots.mods, "changed.dll", "installer");
    assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap() > 0);
    put(&scope.roots.exe, "plugins/copied.asi", "copy");
    let after = capture(&scope).unwrap();
    drop(watch);
    assert_eq!(diff(&before, &after).len(), 2);
}
