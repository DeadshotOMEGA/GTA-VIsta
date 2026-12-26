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
        Some(&launcher.join("sources/vodka/target/release/mods/nested")),
    );
    blocked(cli(local).args(["americas", "--import"]));
    assert!(!local.join("GTAVista/config.json").exists());
    assert_eq!(fs::read(launcher.join("config.json")).unwrap(), b"{}");
}

#[test]
fn vodka_reimport_respects_aviary_and_pending_recovery() {
    let temp = tempfile::tempdir().unwrap();
    let local = temp.path();
    let launcher = local.join("AmericasLauncher");
    let release = launcher.join("sources/vodka/target/release");
    let exe = release.join("vodka.exe");
    fs::create_dir_all(&release).unwrap();
    fs::write(&exe, b"test").unwrap();
    fs::write(launcher.join("config.json"), b"{}").unwrap();
    let upstream = local.join("aviary");
    configure(&upstream, &exe, "vodka", None);
    let original = fs::read(upstream.join("config.json")).unwrap();
    blocked(cli(local).args(["americas", "--import"]));
    assert_eq!(fs::read(upstream.join("config.json")).unwrap(), original);
    let home = local.join("GTAVista");
    assert!(!home.join("config.json").exists());

    // A separate profile that still has a transaction from the old importer.
    configure(&upstream, &local.join("other/vodka.exe"), "vodka", None);
    configure(&home, &exe, "vodka", Some(&local.join("larp/mods")));
    let dirs = aviary_core::paths::DataDirs::new(home);
    let journal = aviary_core::tx::journal_path(&dirs, &Install::id_for(&exe));
    fs::create_dir_all(dirs.state()).unwrap();
    fs::write(&journal, b"pending").unwrap();
    let before = fs::read(dirs.config_file()).unwrap();
    let out = cli(local).args(["americas", "--import"]).output().unwrap();
    assert_eq!(out.status.code(), Some(4));
    assert!(String::from_utf8_lossy(&out.stderr).contains("import_conflict"));
    assert_eq!(fs::read(journal).unwrap(), b"pending");
    assert_eq!(fs::read(dirs.config_file()).unwrap(), before);
}

#[test]
fn launcher_checks_an_external_mod_folder_independently_of_the_exe() {
    let temp = tempfile::tempdir().unwrap();
    let local = temp.path();
    let launcher = local.join("AmericasLauncher");
    let release = launcher.join("sources/vodka/target/release");
    fs::create_dir_all(&release).unwrap();
    fs::write(release.join("vodka.exe"), b"test").unwrap();
    fs::write(launcher.join("config.json"), b"{}").unwrap();
    let mods = local.join("Shared/mods");
    let options = serde_json::json!({"runners":{"vodka":{"env":{"LARP_MODS_DIR": mods}}}});
    fs::write(launcher.join("launch-options.json"), options.to_string()).unwrap();
    configure(
        &local.join("aviary"),
        &local.join("Other/larp.exe"),
        "larpcity",
        Some(&mods),
    );
    blocked(cli(local).args(["americas", "--import"]));
    assert!(!local.join("GTAVista/config.json").exists());
}

#[test]
fn linked_vodka_cannot_share_mods_with_another_install_or_a_vise_folder() {
    let temp = tempfile::tempdir().unwrap();
    let local = temp.path();
    let launcher = local.join("AmericasLauncher");
    let managed = launcher.join("sources/vodka/target/release");
    let linked = local.join("Standalone");
    for bin in [&linked, &managed] {
        fs::create_dir_all(bin).unwrap();
        fs::write(bin.join("vodka.exe"), b"test").unwrap();
    }
    let config = serde_json::json!({"LinkedRunners":{"vodka":linked.join("vodka.exe")}});
    fs::write(launcher.join("config.json"), config.to_string()).unwrap();
    let import = || cli(local).args(["americas", "--import"]).output().unwrap();
    assert!(import().status.success());
    let saved = local.join("GTAVista/config.json");
    let before = fs::read(&saved).unwrap();
    let conflict = |out: std::process::Output| {
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(4), "{err}");
        assert!(err.contains("import_conflict"), "{err}");
        assert_eq!(fs::read(&saved).unwrap(), before);
    };
    conflict(cli(local).arg("detect").arg(&managed).output().unwrap());
    for dir in ["plugins", "Scripts/subfolder"] {
        let opts = serde_json::json!({"runners":{"vodka":{"env":{"LARP_MODS_DIR":dir}}}});
        fs::write(launcher.join("launch-options.json"), opts.to_string()).unwrap();
        conflict(import());
    }
}

#[test]
fn rdna_with_a_shared_exe_uses_the_selected_profile_and_isolated_roaming_folder() {
    let temp = tempfile::tempdir().unwrap();
    let local = temp.path();
    let launcher = local.join("AmericasLauncher");
    fs::create_dir_all(&launcher).unwrap();
    let exe = local.join("vodka.exe");
    fs::write(&exe, b"test").unwrap();
    let config = serde_json::json!({
        "SelectedRunnerId":"vodka-rdna",
        "LinkedRunners":{"vodka":exe, "vodka-rdna":exe}
    });
    fs::write(launcher.join("config.json"), config.to_string()).unwrap();
    let out = cli(local).args(["--json", "americas"]).output().unwrap();
    assert!(out.status.success());
    let preview: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let candidates = preview["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0]["preferred"], true);
    assert_eq!(
        Path::new(candidates[0]["mods_dir"].as_str().unwrap()),
        local.join("Roaming/app.vglalala.vodka-rdna/mods")
    );
}
