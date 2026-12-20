//! Tauri shell for GTA VIsta: a thin layer that exposes `aviary-core` to the React UI.
//!
//! Every command runs its work on a blocking thread so the window never freezes, and returns errors as
//! `{ kind, detail }`; the UI turns `kind` into one plain sentence and one button.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aviary_core::catalog::{Catalog, OFFICIAL_ID, github_source_from_url};
use aviary_core::config::{ImportChoice, Origin, SourceConfig, SourceKind};
use aviary_core::detect::{self, Detected};
use aviary_core::engine::{InstallPlan, PlannedMod, Report};
use aviary_core::session::Session;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

/// Error shape the UI understands.
#[derive(Debug, Serialize)]
pub struct UiError {
    kind: String,
    detail: String,
}

impl From<aviary_core::Error> for UiError {
    fn from(e: aviary_core::Error) -> Self {
        let detail = aviary_core::paths::redact(&e.to_string());
        log::warn!("{}: {detail}", e.kind());
        UiError {
            kind: e.kind().into(),
            detail,
        }
    }
}

impl From<String> for UiError {
    fn from(detail: String) -> Self {
        UiError {
            kind: "other".into(),
            detail,
        }
    }
}

type Res<T> = Result<T, UiError>;

struct App {
    session: Mutex<Session>,
    catalog: Mutex<Option<Arc<Catalog>>>,
    scan_stop: AtomicBool,
    /// gtavista:// links the app was opened with and the window has not picked up yet.
    links: Mutex<Vec<String>>,
    /// Set to stop the extra being set up.
    extra_stop: Arc<AtomicBool>,
    /// An extra is being set up (one at a time).
    extra_busy: AtomicBool,
}

/// The gtavista:// links among command-line arguments (Windows passes the clicked link as one).
fn links_in(args: &[String]) -> Vec<String> {
    args.iter()
        .filter(|a| a.len() < 20_000 && a.to_ascii_lowercase().starts_with("gtavista://"))
        .take(4)
        .cloned()
        .collect()
}

/// Hands the links the app was opened with to the window (once).
#[tauri::command]
fn take_links(app: AppState<'_>) -> Vec<String> {
    std::mem::take(&mut *lock(&app.links))
}

type AppState<'a> = State<'a, Arc<App>>;

/// Runs blocking work off the UI thread.
async fn blocking<T, F>(f: F) -> Res<T>
where
    T: Send + 'static,
    F: FnOnce() -> Res<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| UiError::from(e.to_string()))?
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

#[derive(Serialize)]
struct Boot {
    version: &'static str,
    first_run_done: bool,
    language: Option<String>,
    theme: String,
    safety_notice_seen: bool,
    installs: Vec<aviary_core::config::Install>,
    active: Option<String>,
    americas_found: bool,
    americas_choice: Option<ImportChoice>,
    americas_launcher_exe: bool,
}

fn boot_info(s: &Session) -> Boot {
    Boot {
        version: aviary_core::VERSION,
        first_run_done: s.config.first_run_done,
        language: s.config.language.clone(),
        theme: s.config.theme.clone(),
        safety_notice_seen: s.config.safety_notice_seen,
        installs: s.config.installs.clone(),
        active: s.config.active.clone(),
        americas_found: aviary_core::americas::detect().is_some_and(|i| !i.candidates.is_empty()),
        americas_choice: s.config.americas_import,
        americas_launcher_exe: aviary_core::americas::launcher_exe().is_some(),
    }
}

#[tauri::command]
async fn bootstrap(app: AppState<'_>) -> Res<Boot> {
    let app = app.inner().clone();
    blocking(move || Ok(boot_info(&lock(&app.session)))).await
}

#[derive(Deserialize)]
struct Prefs {
    language: Option<Option<String>>,
    theme: Option<String>,
    first_run_done: Option<bool>,
    safety_notice_seen: Option<bool>,
    americas_declined: Option<bool>,
}

#[tauri::command]
async fn set_prefs(app: AppState<'_>, prefs: Prefs) -> Res<Boot> {
    let app = app.inner().clone();
    blocking(move || {
        let mut s = lock(&app.session);
        if let Some(l) = prefs.language {
            s.config.language = l;
        }
        if let Some(t) = prefs.theme {
            s.config.theme = t;
        }
        if let Some(f) = prefs.first_run_done {
            s.config.first_run_done = f;
        }
        if let Some(n) = prefs.safety_notice_seen {
            s.config.safety_notice_seen = n;
        }
        if prefs.americas_declined == Some(true) {
            s.config.americas_import = Some(ImportChoice::Declined);
        }
        s.save()?;
        Ok(boot_info(&s))
    })
    .await
}

#[tauri::command]
async fn americas_preview() -> Res<Option<aviary_core::americas::AlImport>> {
    blocking(|| Ok(aviary_core::americas::detect())).await
}

#[tauri::command]
async fn americas_import(app: AppState<'_>) -> Res<Boot> {
    let app = app.inner().clone();
    blocking(move || {
        let mut s = lock(&app.session);
        s.import_americas()?;
        s.save()?;
        *lock(&app.catalog) = None;
        Ok(boot_info(&s))
    })
    .await
}

#[tauri::command]
async fn scan(handle: AppHandle, app: AppState<'_>) -> Res<Vec<Detected>> {
    let app = app.inner().clone();
    app.scan_stop.store(false, Ordering::Relaxed);
    blocking(move || {
        let builds = lock(&app.session).builds_offline();
        let last = Mutex::new(std::time::Instant::now());
        let found = detect::scan(
            &detect::default_scan_roots(),
            &builds,
            4,
            Duration::from_secs(10),
            &app.scan_stop,
            &|p| {
                let mut l = lock(&last);
                if l.elapsed() > Duration::from_millis(100) {
                    *l = std::time::Instant::now();
                    let _ = handle.emit(
                        "scan-progress",
                        aviary_core::paths::redact(&p.to_string_lossy()),
                    );
                }
            },
        );
        Ok(found)
    })
    .await
}

#[tauri::command]
fn scan_stop(app: AppState<'_>) {
    app.scan_stop.store(true, Ordering::Relaxed);
}

#[tauri::command]
async fn resolve_folder(app: AppState<'_>, path: PathBuf) -> Res<Vec<Detected>> {
    let app = app.inner().clone();
    blocking(move || {
        // A dropped program (larp.exe) counts as its folder.
        let path = if path.is_file() {
            path.parent().map(PathBuf::from).unwrap_or(path)
        } else {
            path
        };
        if !path.is_dir() {
            return Err(aviary_core::Error::FolderMissing(path).into());
        }
        Ok(lock(&app.session).resolve_folder(&path))
    })
    .await
}

#[tauri::command]
async fn add_install(app: AppState<'_>, detected: Detected, make_active: bool) -> Res<Boot> {
    let app = app.inner().clone();
    blocking(move || {
        let mut s = lock(&app.session);
        let id = s.add_detected(&detected, Origin::Manual, None, None)?;
        if make_active {
            s.config.active = Some(id);
        }
        s.save()?;
        *lock(&app.catalog) = None;
        Ok(boot_info(&s))
    })
    .await
}

#[tauri::command]
async fn remove_install(app: AppState<'_>, id: String) -> Res<Boot> {
    let app = app.inner().clone();
    blocking(move || {
        let mut s = lock(&app.session);
        s.remove_install(&id)?;
        s.save()?;
        Ok(boot_info(&s))
    })
    .await
}

#[tauri::command]
async fn set_active(app: AppState<'_>, id: String) -> Res<Boot> {
    let app = app.inner().clone();
    blocking(move || {
        let mut s = lock(&app.session);
        if s.config.installs.iter().any(|i| i.id == id) {
            s.target(&s.builds_offline(), Some(&id))?;
            s.config.active = Some(id);
            s.save()?;
        }
        *lock(&app.catalog) = None;
        Ok(boot_info(&s))
    })
    .await
}

fn catalog_for(app: &App, refresh: bool) -> Arc<Catalog> {
    if !refresh && let Some(c) = lock(&app.catalog).clone() {
        return c;
    }
    let c = Arc::new(lock(&app.session).catalog());
    *lock(&app.catalog) = Some(c.clone());
    c
}

#[tauri::command]
async fn catalog(app: AppState<'_>, refresh: bool) -> Res<Arc<Catalog>> {
    let app = app.inner().clone();
    blocking(move || Ok(catalog_for(&app, refresh))).await
}

/// Everything "My mods" shows for the active install.
#[derive(Serialize)]
struct Installed {
    state: aviary_core::state::InstallState,
    foreign: Vec<aviary_core::engine::ForeignFile>,
    repair: aviary_core::engine::RepairReport,
    build_id: String,
    build_name: String,
    mods_dir: PathBuf,
    can_play: bool,
}

#[tauri::command]
async fn installed(app: AppState<'_>) -> Res<Option<Installed>> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        if s.config.active_install().is_none() {
            return Ok(None);
        }
        let builds = s.builds_offline();
        let t = s.target(&builds, None)?;
        let repair = s.engine.repair(t)?;
        let foreign = if repair.roots_missing {
            vec![]
        } else {
            s.engine.foreign(t)?
        };
        Ok(Some(Installed {
            state: s.engine.state(t)?,
            foreign,
            repair,
            build_id: t.build.id.clone(),
            build_name: t.build.name.clone(),
            mods_dir: t.roots().mods,
            can_play: s.play_target(t).is_some(),
        }))
    })
    .await
}

#[tauri::command]
async fn plan_install(app: AppState<'_>, key: String, version: Option<String>) -> Res<InstallPlan> {
    let app = app.inner().clone();
    blocking(move || {
        let cat = catalog_for(&app, false);
        let s = lock(&app.session);
        let builds = cat.builds.clone();
        let t = s.target(&builds, None)?;
        Ok(s.engine.plan_install(t, &cat, &key, version.as_deref())?)
    })
    .await
}

fn progress_emitter(handle: AppHandle) -> impl Fn(u64, Option<u64>) + Sync {
    let last = Mutex::new(std::time::Instant::now() - Duration::from_secs(1));
    move |done, total| {
        let mut l = lock(&last);
        if l.elapsed() > Duration::from_millis(80) || total == Some(done) {
            *l = std::time::Instant::now();
            let _ = handle.emit("download-progress", (done, total));
        }
    }
}

#[tauri::command]
async fn apply(
    handle: AppHandle,
    app: AppState<'_>,
    steps: Vec<PlannedMod>,
    disable_first: Vec<String>,
) -> Res<Report> {
    let app = app.inner().clone();
    blocking(move || {
        let cat = catalog_for(&app, false);
        let s = lock(&app.session);
        let builds = cat.builds.clone();
        let t = s.target(&builds, None)?;
        let progress = progress_emitter(handle);
        Ok(s.engine.apply(t, &cat, &steps, &disable_first, &progress)?)
    })
    .await
}

#[tauri::command]
async fn set_enabled(
    app: AppState<'_>,
    key: String,
    enabled: bool,
    cascade: bool,
    disable_first: Vec<String>,
) -> Res<Report> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        let builds = s.builds_offline();
        let t = s.target(&builds, None)?;
        Ok(s.engine
            .set_enabled(t, &key, enabled, cascade, &disable_first)?)
    })
    .await
}

#[tauri::command]
async fn update_mod(
    handle: AppHandle,
    app: AppState<'_>,
    key: String,
    version: Option<String>,
) -> Res<Report> {
    let app = app.inner().clone();
    blocking(move || {
        let cat = catalog_for(&app, false);
        let s = lock(&app.session);
        let builds = cat.builds.clone();
        let t = s.target(&builds, None)?;
        let progress = progress_emitter(handle);
        Ok(s.engine
            .update(t, &cat, &key, version.as_deref(), &progress)?)
    })
    .await
}

/// Places installed versions again whose list entry changed (run once per install after start).
#[tauri::command]
async fn refresh_installed(handle: AppHandle, app: AppState<'_>) -> Res<Report> {
    let app = app.inner().clone();
    blocking(move || {
        let cat = catalog_for(&app, false);
        let s = lock(&app.session);
        let builds = cat.builds.clone();
        let t = s.target(&builds, None)?;
        let progress = progress_emitter(handle);
        Ok(s.engine.refresh_installed(t, &cat, &progress)?)
    })
    .await
}

#[tauri::command]
async fn previous_version(app: AppState<'_>, key: String) -> Res<Option<String>> {
    let app = app.inner().clone();
    blocking(move || {
        let cat = catalog_for(&app, false);
        let s = lock(&app.session);
        let builds = cat.builds.clone();
        let t = s.target(&builds, None)?;
        Ok(s.engine.previous_version(t, &cat, &key)?)
    })
    .await
}

#[tauri::command]
async fn uninstall(app: AppState<'_>, key: String, cascade: bool) -> Res<Report> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        let builds = s.builds_offline();
        let t = s.target(&builds, None)?;
        Ok(s.engine.uninstall(t, &key, cascade)?)
    })
    .await
}

// ----- mod lists -----------------------------------------------------------------------------------

use aviary_core::lists::{ImportPreview, ListsView};

/// Runs `f` with the engine and the active install.
fn with_target<T: Send + 'static>(
    app: &App,
    f: impl FnOnce(
        &aviary_core::session::Session,
        aviary_core::engine::Target,
    ) -> aviary_core::Result<T>,
) -> Res<T> {
    let s = lock(&app.session);
    let builds = s.builds_offline();
    let t = s.target(&builds, None)?;
    Ok(f(&s, t)?)
}

#[tauri::command]
async fn set_pinned(app: AppState<'_>, key: String, pinned: bool) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || with_target(&app, |s, t| s.engine.set_pinned(t, &key, pinned))).await
}

#[tauri::command]
async fn mod_lists(app: AppState<'_>) -> Res<ListsView> {
    let app = app.inner().clone();
    blocking(move || with_target(&app, |s, t| s.engine.lists(t))).await
}

#[tauri::command]
async fn save_list(app: AppState<'_>, name: String, mods: Option<Vec<String>>) -> Res<ListsView> {
    let app = app.inner().clone();
    blocking(move || with_target(&app, |s, t| s.engine.save_list(t, &name, mods))).await
}

#[tauri::command]
async fn rename_list(app: AppState<'_>, from: String, to: String) -> Res<ListsView> {
    let app = app.inner().clone();
    blocking(move || with_target(&app, |s, t| s.engine.rename_list(t, &from, &to))).await
}

#[tauri::command]
async fn delete_list(app: AppState<'_>, name: String) -> Res<ListsView> {
    let app = app.inner().clone();
    blocking(move || with_target(&app, |s, t| s.engine.delete_list(t, &name))).await
}

#[tauri::command]
async fn switch_list(app: AppState<'_>, name: String) -> Res<Report> {
    let app = app.inner().clone();
    blocking(move || with_target(&app, |s, t| s.engine.switch_list(t, &name))).await
}

/// A list as one line of text to share.
#[tauri::command]
async fn export_list(app: AppState<'_>, name: String) -> Res<String> {
    let app = app.inner().clone();
    blocking(move || {
        let cat = catalog_for(&app, false);
        with_target(&app, |s, t| {
            let view = s.engine.lists(t)?;
            let list = view
                .lists
                .iter()
                .find(|l| l.name == name)
                .ok_or_else(|| aviary_core::Error::NotFound(name.clone()))?;
            let state = s.engine.state(t)?;
            let build = t.build.family.clone().unwrap_or_else(|| t.build.id.clone());
            let shared = aviary_core::lists::share(
                &list.name,
                &list.mods,
                &cat,
                &s.config.sources,
                &state,
                &build,
            );
            Ok(aviary_core::lists::encode(&shared))
        })
    })
    .await
}

/// What importing a pasted list would do here.
#[tauri::command]
async fn import_preview(app: AppState<'_>, text: String) -> Res<ImportPreview> {
    let app = app.inner().clone();
    blocking(move || {
        let list = aviary_core::lists::decode(&text)?;
        let cat = catalog_for(&app, true);
        with_target(&app, |s, t| {
            let state = s.engine.state(t)?;
            Ok(aviary_core::lists::preview(
                list,
                &cat,
                &s.config.sources,
                &state,
            ))
        })
    })
    .await
}

/// Starts one of a mod's own programs (a co-op launcher, a companion app). Only a file GTA VIsta placed
/// for that mod and that is unchanged since; it runs from its own folder and GTA VIsta does not wait.
#[tauri::command]
async fn launch_program(app: AppState<'_>, key: String, index: usize) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        let builds = s.builds_offline();
        let t = s.target(&builds, None)?;
        let p = s.engine.program(t, &key, index)?;
        drop(s);
        log::info!("starting a program of {key}");
        spawn(&p).map(|_| ())
    })
    .await
}

/// Runs the installer of a mod that only its own installer can put in place, and waits until the
/// user closes it. Returns its exit code (`None` when Windows gives none).
#[tauri::command]
async fn run_installer(app: AppState<'_>, key: String, uninstall: bool) -> Res<Option<i32>> {
    let app = app.inner().clone();
    blocking(move || {
        let cat = catalog_for(&app, false);
        let s = lock(&app.session);
        let builds = cat.builds.clone();
        let t = s.target(&builds, None)?;
        let p = s.engine.installer(t, &cat, &key, uninstall)?;
        drop(s);
        log::info!("running the installer of {key} (uninstall: {uninstall})");
        let status = spawn(&p)?
            .wait()
            .map_err(|e| UiError::from(e.to_string()))?;
        Ok(status.code())
    })
    .await
}

/// What setting up an extra part of a mod needs (disk space), before it starts.
#[tauri::command]
async fn extra_plan(
    app: AppState<'_>,
    key: String,
    id: String,
) -> Res<aviary_core::extras::ExtraPlan> {
    let app = app.inner().clone();
    blocking(move || {
        let cat = catalog_for(&app, false);
        let s = lock(&app.session);
        let builds = cat.builds.clone();
        let t = s.target(&builds, None)?;
        Ok(s.engine.extra_plan(t, &cat, &key, &id)?)
    })
    .await
}

#[derive(Clone, Serialize)]
struct ExtraLog {
    key: String,
    id: String,
    line: String,
}

/// Sets up an extra part of a mod (e.g. local voices). Takes minutes; its output comes as
/// `extra-log` events. The session stays free meanwhile.
#[tauri::command]
async fn install_extra(handle: AppHandle, app: AppState<'_>, key: String, id: String) -> Res<()> {
    let app = app.inner().clone();
    if app.extra_busy.swap(true, Ordering::SeqCst) {
        return Err(UiError::from(
            "Another part is being set up; wait until it is done.".to_string(),
        ));
    }
    app.extra_stop.store(false, Ordering::SeqCst);
    let app2 = app.clone();
    let r = blocking(move || {
        let cat = catalog_for(&app2, false);
        let (engine, install) = {
            let s = lock(&app2.session);
            let install = s.target(&cat.builds, None)?.install.clone();
            let e = aviary_core::engine::Engine::new(
                s.engine.dirs.clone(),
                s.engine.http.clone(),
                s.engine.probe.clone(),
            );
            (e, install)
        };
        let build = cat
            .build(&install.build_id)
            .cloned()
            .ok_or_else(|| UiError::from(format!("unknown build '{}'", install.build_id)))?;
        let t = aviary_core::engine::Target {
            install: &install,
            build: &build,
        };
        log::info!("setting up extra {id} of {key}");
        let log_line = |line: &str| {
            let _ = handle.emit(
                "extra-log",
                ExtraLog {
                    key: key.clone(),
                    id: id.clone(),
                    line: aviary_core::paths::redact(line),
                },
            );
        };
        Ok(engine.install_extra(t, &cat, &key, &id, &log_line, &app2.extra_stop)?)
    })
    .await;
    app.extra_busy.store(false, Ordering::SeqCst);
    r
}

#[tauri::command]
fn cancel_extra(app: AppState<'_>) {
    app.extra_stop.store(true, Ordering::SeqCst);
}

#[tauri::command]
async fn remove_extra(app: AppState<'_>, key: String, id: String) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        let builds = s.builds_offline();
        let t = s.target(&builds, None)?;
        Ok(s.engine.remove_extra(t, &key, &id)?)
    })
    .await
}

fn spawn(p: &aviary_core::engine::RunProgram) -> Res<std::process::Child> {
    let mut cmd = std::process::Command::new(&p.path);
    cmd.args(&p.args);
    if let Some(dir) = p.path.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn().map_err(|e| {
        if e.raw_os_error() == Some(740) {
            UiError::from("This program asks for administrator rights, which GTA VIsta does not give. Start it yourself from its folder if you trust it.".to_string())
        } else {
            UiError::from(e.to_string())
        }
    })
}

#[tauri::command]
async fn set_foreign_enabled(app: AppState<'_>, path: String, enabled: bool) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        let builds = s.builds_offline();
        let t = s.target(&builds, None)?;
        Ok(s.engine.set_foreign_enabled(t, &path, enabled)?)
    })
    .await
}

#[tauri::command]
async fn safe_mode(app: AppState<'_>, on: bool) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        let builds = s.builds_offline();
        let t = s.target(&builds, None)?;
        if on {
            s.engine.safe_mode_on(t)?;
        } else {
            s.engine.safe_mode_off(t)?;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
async fn fix(handle: AppHandle, app: AppState<'_>, key: String) -> Res<Report> {
    let app = app.inner().clone();
    blocking(move || {
        let cat = catalog_for(&app, false);
        let s = lock(&app.session);
        let builds = cat.builds.clone();
        let t = s.target(&builds, None)?;
        let progress = progress_emitter(handle);
        Ok(s.engine.fix(t, &cat, &key, &progress)?)
    })
    .await
}

/// Starts the game: the build's own launcher, or Americas Launcher for a build it set up. `false` when
/// neither is known.
#[tauri::command]
async fn play(handle: AppHandle, app: AppState<'_>) -> Res<bool> {
    let app = app.inner().clone();
    let target = blocking(move || {
        let s = lock(&app.session);
        let builds = s.builds_offline();
        let t = s.target(&builds, None)?;
        s.engine.guard(t).map_err(UiError::from)?;
        Ok(s.play_target(t))
    })
    .await?;
    match target {
        Some(p) => {
            handle
                .opener()
                .open_path(p.to_string_lossy(), None::<&str>)
                .map_err(|e| UiError::from(e.to_string()))?;
            Ok(true)
        }
        None => Ok(false),
    }
}

#[tauri::command]
async fn open_mods_folder(handle: AppHandle, app: AppState<'_>) -> Res<()> {
    let app = app.inner().clone();
    let dir = blocking(move || {
        let s = lock(&app.session);
        let builds = s.builds_offline();
        let t = s.target(&builds, None)?;
        let roots = t.roots();
        Ok(if roots.mods.is_dir() {
            roots.mods
        } else {
            roots.exe
        })
    })
    .await?;
    handle
        .opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| UiError::from(e.to_string()))
}

/// Opens a web page. Only the hosts mods come from (GitHub and the trusted Gitea hosts), so
/// content from mod lists cannot open arbitrary sites.
#[tauri::command]
fn open_link(handle: AppHandle, url: String) -> Res<()> {
    if !aviary_core::forge::trusted_web(&url) {
        return Err(UiError {
            kind: "invalid".into(),
            detail: "only links to GitHub and the mod hosts GTA VIsta knows can be opened".into(),
        });
    }
    handle
        .opener()
        .open_url(url, None::<&str>)
        .map_err(|e| UiError::from(e.to_string()))
}

#[derive(Serialize)]
struct SourceView {
    id: String,
    name: String,
    kind: String,
    detail: String,
    enabled: bool,
    removable: bool,
}

fn sources_view(s: &Session) -> Vec<SourceView> {
    let mut v = vec![SourceView {
        id: OFFICIAL_ID.into(),
        name: "GTA VIsta".into(),
        kind: "official".into(),
        detail: "github.com/DeadshotOMEGA/GTA-VIsta-registry".into(),
        enabled: true,
        removable: false,
    }];
    for src in &s.config.sources {
        let (kind, detail) = match &src.kind {
            SourceKind::Registry { url, public_key } => (
                if public_key.is_some() {
                    "registry_signed"
                } else {
                    "registry"
                },
                url.clone(),
            ),
            SourceKind::Github { owner, repo } => ("github", format!("github.com/{owner}/{repo}")),
        };
        v.push(SourceView {
            id: src.id.clone(),
            name: src.name.clone(),
            kind: kind.into(),
            detail,
            enabled: src.enabled,
            removable: true,
        });
    }
    v
}

#[tauri::command]
async fn sources(app: AppState<'_>) -> Res<Vec<SourceView>> {
    let app = app.inner().clone();
    blocking(move || Ok(sources_view(&lock(&app.session)))).await
}

#[tauri::command]
async fn add_source(
    app: AppState<'_>,
    url: String,
    public_key: Option<String>,
) -> Res<Vec<SourceView>> {
    let app = app.inner().clone();
    blocking(move || {
        let url = url.trim().to_string();
        let src = if url.contains("github.com/") && !url.ends_with(".json") {
            github_source_from_url(&url)?
        } else {
            if !url.starts_with("https://") {
                return Err(aviary_core::Error::Invalid(
                    "the link must start with https://".into(),
                )
                .into());
            }
            SourceConfig {
                id: format!(
                    "list-{}",
                    &aviary_core::crypto::sha256_bytes(url.as_bytes())[..8]
                ),
                name: url
                    .trim_start_matches("https://")
                    .split('/')
                    .next()
                    .unwrap_or("list")
                    .to_string(),
                kind: SourceKind::Registry {
                    url,
                    public_key: public_key.filter(|k| !k.trim().is_empty()),
                },
                enabled: true,
            }
        };
        let mut s = lock(&app.session);
        if !s.config.sources.iter().any(|x| x.id == src.id) {
            s.config.sources.push(src);
            s.save()?;
        }
        *lock(&app.catalog) = None;
        Ok(sources_view(&s))
    })
    .await
}

#[tauri::command]
async fn set_source(
    app: AppState<'_>,
    id: String,
    enabled: Option<bool>,
    remove: bool,
) -> Res<Vec<SourceView>> {
    let app = app.inner().clone();
    blocking(move || {
        let mut s = lock(&app.session);
        if remove {
            s.config.sources.retain(|x| x.id != id);
        } else if let Some(e) = enabled
            && let Some(src) = s.config.sources.iter_mut().find(|x| x.id == id)
        {
            src.enabled = e;
        }
        s.save()?;
        *lock(&app.catalog) = None;
        Ok(sources_view(&s))
    })
    .await
}

#[derive(Serialize)]
struct Storage {
    library_bytes: u64,
}

#[tauri::command]
async fn storage(app: AppState<'_>) -> Res<Storage> {
    let app = app.inner().clone();
    blocking(move || {
        Ok(Storage {
            library_bytes: aviary_core::library::size(&lock(&app.session).dirs),
        })
    })
    .await
}

/// Removes downloaded copies that no install uses any more.
#[tauri::command]
async fn clean_up(app: AppState<'_>) -> Res<Storage> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        let mut in_use: Vec<(String, String)> = vec![];
        for i in &s.config.installs {
            if let Ok(st) = aviary_core::state::InstallState::load(&s.dirs, &i.id) {
                in_use.extend(st.mods.values().map(|m| (m.key.clone(), m.version.clone())));
            }
        }
        if let Ok(rd) = std::fs::read_dir(s.dirs.library()) {
            for e in rd.flatten() {
                let key_dir = e.file_name().to_string_lossy().to_string();
                let keep: Vec<&str> = in_use
                    .iter()
                    .filter(|(k, _)| {
                        k.replace(
                            |c: char| !(c.is_ascii_alphanumeric() || "-_.+".contains(c)),
                            "_",
                        ) == key_dir
                    })
                    .map(|(_, v)| v.as_str())
                    .collect();
                let _ = aviary_core::library::prune(&s.dirs, &key_dir, &keep, 0);
                let _ = std::fs::remove_dir(e.path());
            }
        }
        let _ = aviary_core::archive::remove_tree(&s.dirs.downloads());
        Ok(Storage {
            library_bytes: aviary_core::library::size(&s.dirs),
        })
    })
    .await
}

/// Text the user can paste when asking for help. Their user name is replaced by %USERPROFILE%.
#[tauri::command]
async fn diagnostics(app: AppState<'_>) -> Res<String> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        let mut out = format!(
            "GTA VIsta {}\nWindows: {}\n\n",
            aviary_core::VERSION,
            std::env::consts::OS
        );
        out.push_str(&format!(
            "Language: {:?}, theme: {}\n",
            s.config.language, s.config.theme
        ));
        out.push_str(&format!(
            "Americas Launcher import: {:?}\n\nGames:\n",
            s.config.americas_import
        ));
        let builds = s.builds_offline();
        for i in &s.config.installs {
            let active = if s.config.active.as_deref() == Some(i.id.as_str()) {
                "*"
            } else {
                " "
            };
            out.push_str(&format!(
                "{active} {} [{}] {}\n",
                i.label,
                i.build_id,
                i.exe.display()
            ));
            if let Some(b) = builds.iter().find(|b| b.id == i.build_id) {
                let t = aviary_core::engine::Target {
                    install: i,
                    build: b,
                };
                if let Ok(st) = s.engine.state(t) {
                    for m in st.mods.values() {
                        out.push_str(&format!(
                            "    {} {} {}\n",
                            if m.enabled { "on " } else { "off" },
                            m.key,
                            m.version
                        ));
                    }
                }
            }
        }
        out.push_str("\nSources:\n");
        for src in sources_view(&s) {
            out.push_str(&format!(
                "  {} ({}) {}\n",
                src.name,
                src.kind,
                if src.enabled { "" } else { "off" }
            ));
        }
        let log = s.dirs.logs().join("gtavista.log");
        if let Ok(text) = std::fs::read_to_string(log) {
            out.push_str("\nRecent log:\n");
            let lines: Vec<&str> = text.lines().collect();
            for l in &lines[lines.len().saturating_sub(40)..] {
                out.push_str(l);
                out.push('\n');
            }
        }
        Ok(aviary_core::paths::redact(&out))
    })
    .await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let session = match Session::open() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("GTA VIsta could not open its data folder: {e}");
            std::process::exit(1);
        }
    };
    let logs = session.dirs.logs();
    let state = Arc::new(App {
        session: Mutex::new(session),
        catalog: Mutex::new(None),
        scan_stop: AtomicBool::new(false),
        links: Mutex::new(links_in(&std::env::args().collect::<Vec<_>>())),
        extra_stop: Arc::new(AtomicBool::new(false)),
        extra_busy: AtomicBool::new(false),
    });

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            let links = links_in(&args);
            if !links.is_empty() {
                if let Some(st) = app.try_state::<Arc<App>>() {
                    lock(&st.links).extend(links);
                }
                let _ = app.emit("links", ());
            }
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_log::Builder::default()
                .level(log::LevelFilter::Info)
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Folder {
                        path: logs,
                        file_name: Some("gtavista".into()),
                    }),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                ])
                .max_file_size(2_000_000)
                .build(),
        )
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            set_prefs,
            americas_preview,
            americas_import,
            scan,
            scan_stop,
            resolve_folder,
            add_install,
            remove_install,
            set_active,
            catalog,
            installed,
            plan_install,
            apply,
            set_enabled,
            update_mod,
            refresh_installed,
            previous_version,
            uninstall,
            launch_program,
            take_links,
            set_pinned,
            mod_lists,
            save_list,
            rename_list,
            delete_list,
            switch_list,
            export_list,
            import_preview,
            run_installer,
            extra_plan,
            install_extra,
            cancel_extra,
            remove_extra,
            set_foreign_enabled,
            safe_mode,
            fix,
            play,
            open_mods_folder,
            open_link,
            sources,
            add_source,
            set_source,
            storage,
            clean_up,
            diagnostics,
        ])
        .run(tauri::generate_context!())
        .expect("error while running GTA VIsta");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_our_own_protocol_only() {
        let args = [
            "gtavista.exe",
            "aviary://mod/legacy",
            "gtavista://mod/test",
            "GTAVISTA://list/12345678",
        ];
        assert_eq!(links_in(&args.map(String::from)), &args[2..]);
    }

    #[test]
    fn new_profile_can_browse_without_selecting_a_game() {
        let tmp = tempfile::tempdir().unwrap();
        let session = Session::open_at(
            tmp.path().join("fresh"),
            Arc::new(aviary_core::net::Net::new().unwrap()),
            Arc::new(aviary_core::engine::SystemProbe),
        )
        .unwrap();
        assert!(session.config.active_install().is_none());
        let sources = sources_view(&session);
        assert_eq!(sources.len(), 1);
        assert_eq!(
            sources[0].detail,
            "github.com/DeadshotOMEGA/GTA-VIsta-registry"
        );
        assert!(sources[0].enabled && !sources[0].removable);
    }
}
