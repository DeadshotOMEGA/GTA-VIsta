//! Local framework files. Only a pinned Windows VISE bundle can request an
//! interactive launch. The webview supplies an opaque ID, never a path or flags.
use super::{AppState, Res, UiError, blocking, lock};
use aviary_core::{
    asi_changes,
    framework_packages::{self, FrameworkPackage},
    packages::Folder,
    session::Session,
    vise_installer,
};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_opener::OpenerExt;

fn active(s: &Session, id: &str) -> Res<()> {
    if s.install(None)?.id != id {
        return Err(UiError::from(
            "The selected game changed. Refresh Frameworks.".to_owned(),
        ));
    }
    Ok(())
}

#[derive(Serialize)]
pub(super) struct LocalPackage {
    #[serde(flatten)]
    package: FrameworkPackage,
    can_run: bool,
}

fn candidate(pkg: &FrameworkPackage) -> bool {
    cfg!(windows)
        && pkg.framework == "vise"
        && pkg.staged
        && vise_installer::supported(&pkg.version)
        && pkg
            .installers
            .iter()
            .any(|p| p.rsplit('/').next() == Some("Install-VISE.cmd"))
}

#[tauri::command]
pub(super) async fn framework_packages(
    app: AppState<'_>,
    install_id: String,
) -> Res<Vec<LocalPackage>> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        active(&s, &install_id)?;
        Ok(framework_packages::list(&s)?
            .into_iter()
            .map(|package| LocalPackage {
                can_run: candidate(&package)
                    && framework_packages::folder(&s, &package.id, Folder::Staging)
                        .is_ok_and(|dir| vise_installer::verify(&dir, &package.version).is_ok()),
                package,
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub(super) async fn stage_framework_package(
    app: AppState<'_>,
    install_id: String,
    id: String,
) -> Res<aviary_core::packages::PackageInfo> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        active(&s, &install_id)?;
        Ok(framework_packages::stage(&s, &id)?)
    })
    .await
}

#[tauri::command]
pub(super) async fn open_framework_package(
    handle: AppHandle,
    app: AppState<'_>,
    install_id: String,
    id: String,
    folder: Folder,
) -> Res<()> {
    let app = app.inner().clone();
    let path = blocking(move || {
        let s = lock(&app.session);
        active(&s, &install_id)?;
        Ok(framework_packages::folder(&s, &id, folder)?)
    })
    .await?;
    handle
        .opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| UiError::from(e.to_string()))
}

#[derive(Serialize)]
pub(super) struct InstallerResult {
    exit_code: Option<i32>,
    moved: Option<Vec<String>>,
}

#[derive(PartialEq)]
struct Target {
    dir: PathBuf,
    game: PathBuf,
    version: String,
}

fn target(s: &Session, install_id: &str, id: &str) -> Res<Target> {
    active(s, install_id)?;
    let pkg = framework_packages::list(s)?
        .into_iter()
        .find(|p| p.id == id && candidate(p))
        .ok_or_else(|| {
            UiError::from("This VISE installer is unavailable. Rescan the staged files.".to_owned())
        })?;
    let dir = framework_packages::folder(s, id, Folder::Staging)?;
    vise_installer::verify(&dir, &pkg.version)?;
    Ok(Target {
        dir,
        game: s.install(None)?.exe.clone(),
        version: pkg
            .version
            .strip_prefix('v')
            .unwrap_or(&pkg.version)
            .to_owned(),
    })
}

#[cfg(windows)]
fn installer_command(dir: &Path) -> Res<std::process::Command> {
    use std::os::windows::process::CommandExt;
    use std::path::{Component, Prefix};
    // CMD cannot use a UNC working directory and may silently fall back to another directory.
    if !dir.is_absolute()
        || !matches!(dir.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
    {
        return Err(UiError::from(
            "Choose a local drive for Staging before running VISE.".to_owned(),
        ));
    }
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| UiError::from("Windows system directory unavailable.".to_owned()))?;
    let mut cmd = std::process::Command::new(root.join(r"System32\cmd.exe"));
    // No shell interpolation of a path, no AutoRun, elevation, install switches or answers.
    cmd.current_dir(dir)
        .args(["/D", "/V:OFF", "/C", r".\Install-VISE.cmd"])
        .creation_flags(0x00000010); // CREATE_NEW_CONSOLE
    Ok(cmd)
}

#[cfg(not(windows))]
fn installer_command(_: &Path) -> Res<std::process::Command> {
    Err(UiError::from(
        "The VISE installer requires Windows.".to_owned(),
    ))
}

#[tauri::command]
pub(super) async fn run_vise_installer(
    window: WebviewWindow,
    app: AppState<'_>,
    install_id: String,
    id: String,
) -> Res<Option<InstallerResult>> {
    let app = app.inner().clone();
    blocking(move || {
        let _guard = app.installer.try_lock().map_err(|_| UiError::from("An installer is already open.".to_owned()))?;
        lock(&app.tracker).idle()?;
        let requested = {
            let s = lock(&app.session);
            target(&s, &install_id, &id)?
        };
        let game = requested.game.display();
        let file = requested.dir.join("Install-VISE.cmd");
        let path = file.display();
        let version = &requested.version;
        let message = {
            format!("Run VISE {version}?\n{path}\n\nClose the game. In the installer, choose the folder for this game:\n{game}\n\nVISE may replace files, move .asi mods and data to plugins, and set aside an older ViceHook.dll. Review each prompt. VIsta will track file changes during installation. Review them after the installer closes before saving.")
        };
        if !window.dialog().message(message).parent(&window).title("GTA VIsta · Install-VISE.cmd")
            .kind(MessageDialogKind::Warning).buttons(MessageDialogButtons::YesNo).blocking_show() {
            return Ok(None);
        }
        let (before, mut child) = {
            let s = lock(&app.session);
            if target(&s, &install_id, &id)? != requested {
                return Err(UiError::from("The game or staged package changed. Rescan before continuing.".to_owned()));
            }
            let before = asi_changes::snapshot(&s, &install_id)?;
            let mut command = installer_command(&requested.dir)?;
            let draft = aviary_core::installation::Draft {
                name: "VISE".into(),
                project: Some("https://github.com/letilav0/VISE".into()),
                version: Some(version.to_string()),
                method: "cmd".into(),
                installer: Some("Install-VISE.cmd".into()),
                package_id: None,
            };
            let mut tracker = lock(&app.tracker);
            tracker.start(&s, &install_id, draft, super::installation::progress(window.app_handle().clone(), install_id.clone()))?;
            let mut launch = || -> Res<_> {
                vise_installer::verify(&requested.dir, version)?;
                command.spawn().map_err(|e| UiError::from(e.to_string()))
            };
            let child = launch().inspect_err(|_| { let _ = tracker.cancel(&install_id); })?;
            (before, child)
        };
        // Do not hold the game session lock while the user answers the installer's prompts.
        let result = child.wait();
        let s = lock(&app.session);
        lock(&app.tracker).finish(&s, &install_id)?;
        let status = result.map_err(|e| UiError::from(e.to_string()))?;
        let moved = active(&s, &install_id).ok()
            .and_then(|_| asi_changes::snapshot(&s, &install_id).ok())
            .map(|after| asi_changes::moved(&before, &after));
        Ok(Some(InstallerResult { exit_code: status.code(), moved }))
    }).await
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn only_pinned_vise_commands_are_candidates() {
        let mut pkg = FrameworkPackage {
            digest: None,
            id: "x".into(),
            framework: "vise".into(),
            version: "v0.9.1".into(),
            filename: "VISE".into(),
            staged: true,
            downloaded: false,
            tracked: false,
            installers: vec!["VISE-Runner-Bundle-0.9.1-windows-x64/Install-VISE.cmd".into()],
        };
        assert!(candidate(&pkg));
        pkg.version = "v0.9.5".into();
        assert!(candidate(&pkg));
        pkg.version = "vv0.9.5".into();
        assert!(!candidate(&pkg));
        pkg.version = "v0.9.5".into();
        pkg.framework = "vicehook".into();
        assert!(!candidate(&pkg));
        pkg.framework = "vise".into();
        pkg.version = "v1.0.0".into();
        assert!(!candidate(&pkg));
        pkg.version = "0.9.0".into();
        pkg.installers = vec!["Install-VISE.bat".into(), "setup.exe".into()];
        assert!(!candidate(&pkg));
    }

    #[test]
    #[ignore = "Opt-in read-only check of the active game and local VISE staging folder"]
    fn local_preflight_no_launch() {
        use aviary_core::{
            engine::{Engine, SystemProbe},
            net::Net,
            paths::{DataDirs, data_home},
        };
        use std::sync::Arc;
        let dirs = DataDirs::new(data_home());
        let config = serde_json::from_slice(&std::fs::read(dirs.config_file()).unwrap()).unwrap();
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
        let game = &session.install(None).unwrap().id;
        let pkg = framework_packages::list(&session)
            .unwrap()
            .into_iter()
            .find(candidate)
            .unwrap();
        let requested = target(&session, game, &pkg.id).unwrap();
        assert!(target(&session, "different-game", &pkg.id).is_err());
        assert!(target(&session, game, "invalid-package").is_err());
        let before = asi_changes::snapshot(&session, game).unwrap();
        let command = installer_command(&requested.dir).unwrap();
        assert!(Path::new(command.get_program()).is_file());
        vise_installer::verify(&requested.dir, &requested.version).unwrap();
        let after = asi_changes::snapshot(&session, game).unwrap();
        assert!(asi_changes::moved(&before, &after).is_empty());
    }

    #[test]
    fn only_the_fixed_interactive_script_can_be_requested() {
        let folder = Path::new(r"C:\a folder %TEMP% & more\VISE");
        let cmd = installer_command(folder).unwrap();
        assert_eq!(cmd.get_current_dir(), Some(folder));
        assert!(
            cmd.get_program()
                .to_string_lossy()
                .ends_with(r"\System32\cmd.exe")
        );
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            ["/D", "/V:OFF", "/C", r".\Install-VISE.cmd"]
        );
        for dir in [
            r"\\server\stage",
            r"\\?\C:\stage",
            r"relative\path",
            r"C:relative",
        ] {
            assert!(installer_command(Path::new(dir)).is_err());
        }
    }
}
