//! Exercise the public CLI with two managers in a disposable, per-process local app data folder.
use std::fs;
use std::path::Path;
use std::process::Command;

use aviary_core::config::{AppConfig, Install, Origin};

fn cli(local: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_gtavista-cli"));
    c.env("GTAVISTA_LOCALAPPDATA", local)
        .env_remove("GTAVISTA_HOME")
        .env_remove("GTAVISTA_FAILPOINT")
        .env("AVIARY_HOME", local.join("aviary"));
    c
}

fn blocked(cmd: &mut Command) {
    let out = cmd.output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(4), "{err}");
    assert!(err.contains("managed_elsewhere"), "{err}");
}

fn configure(home: &Path, exe: &Path, build: &str, mods: Option<&Path>) {
    let mut cfg = AppConfig::default();
    cfg.upsert_install(Install {
        id: Install::id_for(exe),
        build_id: build.into(),
        exe: exe.into(),
        label: "Demo".into(),
        origin: Origin::Manual,
        mods_dir: mods.map(Path::to_owned),
        version: None,
    });
    cfg.save(&home.join("config.json")).unwrap();
}

#[test]
fn detects_only_separate_games_and_ignores_the_old_home_variable() {
    let temp = tempfile::tempdir().unwrap();
    let local = temp.path();
    let old = local.join("aviary");
    let game = local.join("Game");
    let other = local.join("Game2");
    fs::create_dir_all(game.join("bin")).unwrap();
    fs::create_dir_all(&other).unwrap();
    fs::write(game.join("bin/larp.exe"), b"test").unwrap();
    fs::write(game.join("clancy.exe"), b"test").unwrap();
    fs::write(other.join("clancy.exe"), b"test").unwrap();
    configure(&old, &local.join("GAME/bin/larp.exe"), "larpcity", None);
    let before = fs::read(old.join("config.json")).unwrap();

    blocked(cli(local).arg("detect").arg(&game));
    assert!(!local.join("GTAVista/config.json").exists());
    let out = cli(local).arg("detect").arg(&other).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let cfg = AppConfig::load(&local.join("GTAVista/config.json")).unwrap();
    assert_eq!(cfg.installs.len(), 1);
    assert_eq!(cfg.installs[0].exe, other.join("clancy.exe"));
    assert_eq!(fs::read(old.join("config.json")).unwrap(), before);
}

#[test]
fn rejects_corrupt_or_overlapping_upstream_data_without_renaming_it() {
    let temp = tempfile::tempdir().unwrap();
    let local = temp.path();
    let old = local.join("aviary");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("config.json"), b"broken").unwrap();
    fs::write(local.join("larp.exe"), b"test").unwrap();
    blocked(cli(local).arg("detect").arg(local));
    for home in [&old, &old.join("nested"), &local.join("other/../aviary")] {
        blocked(cli(local).env("GTAVISTA_HOME", home).arg("installs"));
    }
    assert_eq!(fs::read(old.join("config.json")).unwrap(), b"broken");
    assert!(!old.join("config.json.corrupt").exists());
}

#[test]
fn a_shared_default_mod_folder_blocks_previously_registered_games() {
    let temp = tempfile::tempdir().unwrap();
    let local = temp.path();
    let home = local.join("GTAVista");
    let exe = local.join("Game/darner.exe");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, b"test").unwrap();
    configure(&home, &exe, "darner", None);
    configure(
        &local.join("aviary"),
        &local.join("Other/darner.exe"),
        "darner",
        None,
    );
    for args in [&["repair"][..], &["safe-mode"], &["use", "Demo"]] {
        blocked(cli(local).args(args));
    }
    assert!(!home.join("state").exists());
}

#[test]
fn launcher_import_checks_effective_mod_directories_before_saving() {
    let temp = tempfile::tempdir().unwrap();
    let local = temp.path();
    let launcher = local.join("AmericasLauncher");
    fs::create_dir_all(launcher.join("sources/vodka/target/release")).unwrap();
    fs::write(
        launcher.join("sources/vodka/target/release/vodka.exe"),
        b"test",
    )
    .unwrap();
    fs::create_dir_all(local.join("CNF-Larp/bin")).unwrap();
    fs::write(local.join("CNF-Larp/bin/larp.exe"), b"test").unwrap();
    fs::write(launcher.join("config.json"), b"{}").unwrap();
    configure(
        &local.join("aviary"),
        &local.join("Other/larp.exe"),
        "larpcity",
        Some(&local.join("larp/mods/nested")),
    );
    blocked(cli(local).args(["americas", "--import"]));
    assert!(!local.join("GTAVista/config.json").exists());
    assert_eq!(fs::read(launcher.join("config.json")).unwrap(), b"{}");
}
