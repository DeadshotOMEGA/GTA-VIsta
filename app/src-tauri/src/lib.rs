//! Tauri shell for GTA VIsta: a thin layer that exposes `aviary-core` to the React UI.
//!
//! Every command runs its work on a blocking thread so the window never freezes, and returns errors as
//! `{ kind, detail }`; the UI turns `kind` into one plain sentence and one button.

mod framework_setup;
mod installation;
mod inventory;
mod key_bindings;
mod local_import;
mod portable;
mod preview22;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aviary_core::appearance::{self, Appearance};
use aviary_core::catalog::{
    Catalog, OFFICIAL_ID, RefreshMode, SourceStatus, load_with, source_from_url,
};
use aviary_core::config::{ImportChoice, LibrarySort, Origin, SourceKind};
use aviary_core::detect::{self, Detected};
use aviary_core::diagnostics::{Diagnostics, Inspector, Operation};
use aviary_core::engine::{InstallPlan, PlannedMod, Report};
use aviary_core::framework_online::{self, AuthorRequirements, FrameworkRelease};
use aviary_core::framework_rules::{self, FrameworkRules};
use aviary_core::frameworks::{self, FrameworkReport, LogLine};
use aviary_core::manage::{ManagedItem, ModLink, ProjectFile};
use aviary_core::model::Asset;
use aviary_core::net::{ApiUsage, NetworkError};
use aviary_core::packages::{Folder, PackageInfo};
use aviary_core::project::{self, ProjectHit, ProjectInfo};
use aviary_core::repositories::RepositoryLinks;
use aviary_core::session::Session;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

/// Error shape the UI understands.
#[derive(Debug, Serialize)]
pub struct UiError {
    network: Option<Box<NetworkError>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    limit_mib: Option<u64>,
    kind: String,
    detail: String,
}

impl From<aviary_core::Error> for UiError {
    fn from(e: aviary_core::Error) -> Self {
        let detail = aviary_core::paths::redact(&e.to_string());
        log::warn!("{}: {detail}", e.kind());
        UiError {
            kind: e.kind().into(),
            network: e.network_info().map(Box::new),
            limit_mib: match e {
                aviary_core::Error::DownloadTooLarge { limit_mib } => Some(limit_mib),
                _ => None,
            },
            detail,
        }
    }
}

impl From<String> for UiError {
    fn from(detail: String) -> Self {
        UiError {
            kind: "other".into(),
            network: None,
            limit_mib: None,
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
    check: Mutex<Option<(String, Arc<AtomicBool>)>>,
    installer: Mutex<()>,
    tracker: Mutex<aviary_core::installation::Tracker>,
    portable: Mutex<aviary_core::applications::Runtime>,
    keys: key_bindings::Runtime,
    watch_epoch: std::sync::atomic::AtomicUsize,
}

/// The gtavista:// links among command-line arguments (Windows passes the clicked link as one).
fn links_in(args: &[String]) -> Vec<String> {
    args.iter()
        // Hidden list links never reach the queue, including on a second launch.
        .filter(|a| a.len() < 20_000 && a.to_ascii_lowercase().starts_with("gtavista://mod/"))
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

// Clone only the inputs for local scans. Do not hold the session lock during disk I/O.
fn scan_session(app: &App) -> Session {
    let s = lock(&app.session);
    Session {
        config: s.config.clone(),
        dirs: s.dirs.clone(),
        engine: aviary_core::engine::Engine::new(
            s.dirs.clone(),
            s.engine.http.clone(),
            s.engine.probe.clone(),
        ),
    }
}

#[derive(Serialize)]
struct Boot {
    preview_22: bool,
    preview_23: bool,
    vodka_release: Option<aviary_core::americas::AlCandidate>,
    version: &'static str,
    first_run_done: bool,
    language: Option<String>,
    theme: String,
    sidebar_collapsed: bool,
    library_sort: LibrarySort,
    auto_stage_downloads: bool,
    release_retention: u8,
    safety_notice_seen: bool,
    installs: Vec<aviary_core::config::Install>,
    active: Option<String>,
    americas_found: bool,
    americas_choice: Option<ImportChoice>,
    americas_launcher_exe: bool,
}

fn boot_info(s: &Session) -> Boot {
    let al = aviary_core::americas::detect();
    let vodka_release = al
        .as_ref()
        .and_then(|a| {
            a.candidates
                .iter()
                .find(|c| c.build_id == "vodka" && c.label == "VODKA release" && c.preferred)
        })
        .cloned();
    Boot {
        vodka_release,
        preview_22: true,
        preview_23: true,
        version: aviary_core::VERSION,
        first_run_done: s.config.first_run_done,
        language: Some("en".into()),
        theme: s.config.theme.clone(),
        sidebar_collapsed: s.config.sidebar_collapsed,
        library_sort: s.config.library_sort,
        auto_stage_downloads: s.config.auto_stage_downloads,
        release_retention: s.config.release_retention,
        safety_notice_seen: s.config.safety_notice_seen,
        installs: s.config.installs.clone(),
        active: s.config.active.clone(),
        americas_found: al.is_some_and(|i| !i.candidates.is_empty()),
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
    theme: Option<String>,
    sidebar_collapsed: Option<bool>,
    library_sort: Option<LibrarySort>,
    auto_stage_downloads: Option<bool>,
    release_retention: Option<u8>,
    first_run_done: Option<bool>,
    safety_notice_seen: Option<bool>,
    americas_declined: Option<bool>,
}

#[tauri::command]
async fn set_prefs(app: AppState<'_>, prefs: Prefs) -> Res<Boot> {
    let app = app.inner().clone();
    blocking(move || {
        let mut s = lock(&app.session);
        let mut config = s.config.clone();
        if let Some(collapsed) = prefs.sidebar_collapsed {
            config.sidebar_collapsed = collapsed;
        }
        if let Some(sort) = prefs.library_sort {
            config.library_sort = sort;
        }
        if let Some(auto) = prefs.auto_stage_downloads {
            config.auto_stage_downloads = auto;
        }
        if let Some(limit) = prefs.release_retention {
            if limit > aviary_core::config::MAX_RELEASE_RETENTION {
                return Err("Choose a release limit from 1 to 20, or Unlimited."
                    .to_owned()
                    .into());
            }
            config.release_retention = limit;
        }
        if let Some(t) = prefs.theme {
            config.theme = t;
        }
        if let Some(f) = prefs.first_run_done {
            config.first_run_done = f;
        }
        if let Some(n) = prefs.safety_notice_seen {
            config.safety_notice_seen = n;
        }
        if prefs.americas_declined == Some(true) {
            config.americas_import = Some(ImportChoice::Declined);
        }
        config.save(&s.dirs.config_file())?;
        s.config = config;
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
        lock(&app.tracker).idle()?;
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
        lock(&app.tracker).idle()?;
        let id = s.add_detected(&detected, Origin::Manual, None, None)?;
        if make_active {
            if let Some((running, stop)) = lock(&app.check).as_ref()
                && running != &id
            {
                stop.store(true, Ordering::Release);
            }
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
        lock(&app.tracker).idle()?;
        if let Some((running, stop)) = lock(&app.check).as_ref()
            && running == &id
        {
            stop.store(true, Ordering::Release);
        }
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
        lock(&app.tracker).idle()?;
        if s.config.installs.iter().any(|i| i.id == id) {
            s.target(&s.builds_offline(), Some(&id))?;
            if let Some((running, stop)) = lock(&app.check).as_ref()
                && running != &id
            {
                stop.store(true, Ordering::Release);
            }
            s.config.active = Some(id);
            s.save()?;
        }
        *lock(&app.catalog) = None;
        Ok(boot_info(&s))
    })
    .await
}

#[derive(Serialize)]
struct CatalogView {
    #[serde(flatten)]
    warnings: framework_online::CatalogWarnings,
    #[serde(flatten)]
    catalog: Arc<Catalog>,
    source_status: Vec<SourceStatus>,
}

// Network waits must not block offline operations. A concurrent source/game change
// invalidates the in-flight projection, but its validated HTTP cache is still useful.
fn load_view(app: &App, mut mode: RefreshMode) -> CatalogView {
    loop {
        let (dirs, http, config, prior) = {
            let s = lock(&app.session);
            (
                s.dirs.clone(),
                s.engine.http.clone(),
                s.config.clone(),
                lock(&app.catalog).clone(),
            )
        };
        let build = config.active_install().map(|i| i.build_id.as_str());
        let (cat, source_status) = load_with(http.as_ref(), &dirs, &config, build, mode);
        let warnings = aviary_core::framework_online::catalog_warnings(http.as_ref(), &dirs, &cat);
        let current = lock(&app.session);
        let mut published = lock(&app.catalog);
        // Different projects may finish concurrently. Reproject once from disk
        // when someone else published first so neither result is lost.
        let unchanged = match (&prior, &*published) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        if unchanged
            && current.config.sources == config.sources
            && current.config.active_install().map(|i| i.build_id.as_str()) == build
        {
            let catalog = Arc::new(cat);
            *published = Some(catalog.clone());
            return CatalogView {
                warnings,
                catalog,
                source_status,
            };
        }
        mode = RefreshMode::Snapshot;
    }
}

fn catalog_for(app: &App) -> Arc<Catalog> {
    let saved = lock(&app.catalog).clone();
    saved.unwrap_or_else(|| load_view(app, RefreshMode::Snapshot).catalog)
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum CatalogMode {
    Snapshot,
    Due,
    Releases,
    Source,
    SourceDue,
}

#[tauri::command]
async fn mod_appearances(app: AppState<'_>) -> Res<std::collections::BTreeMap<String, Appearance>> {
    let app = app.inner().clone();
    blocking(move || Ok(appearance::list(&lock(&app.session).dirs)?)).await
}

#[tauri::command]
async fn mod_image(app: AppState<'_>, key: String) -> Res<Option<String>> {
    let app = app.inner().clone();
    blocking(move || {
        let dirs = lock(&app.session).dirs.clone();
        Ok(appearance::image(&dirs, &key)?)
    })
    .await
}

#[tauri::command]
async fn save_mod_appearance(
    app: AppState<'_>,
    key: String,
    patch: appearance::Patch,
) -> Res<Appearance> {
    let app = app.inner().clone();
    blocking(move || {
        if catalog_for(&app).get(&key).is_none() {
            return Err(aviary_core::Error::Invalid("Unknown catalog entry".into()).into());
        }
        // Serialize partial edits without changing the catalog, package or active game.
        Ok(appearance::save(&lock(&app.session).dirs, &key, patch)?)
    })
    .await
}

#[tauri::command]
async fn catalog(
    app: AppState<'_>,
    mode: CatalogMode,
    source_id: Option<String>,
) -> Res<CatalogView> {
    let app = app.inner().clone();
    blocking(move || {
        let id =
            || source_id.ok_or_else(|| aviary_core::Error::Invalid("Missing source ID".into()));
        let mode = match mode {
            CatalogMode::Snapshot => RefreshMode::Snapshot,
            CatalogMode::Due => RefreshMode::Due,
            CatalogMode::Releases => RefreshMode::Releases,
            CatalogMode::Source => RefreshMode::Source(id()?),
            CatalogMode::SourceDue => RefreshMode::SourceDue(id()?),
        };
        Ok(load_view(&app, mode))
    })
    .await
}

#[tauri::command]
async fn github_connection(
    app: AppState<'_>,
    action: String,
    input: String,
) -> Res<aviary_core::net::Connection> {
    let http = lock(&app.session).engine.http.clone();
    blocking(move || Ok(http.github(&action, &input)?)).await
}

#[tauri::command]
async fn api_usage(app: AppState<'_>) -> Res<Vec<ApiUsage>> {
    let app = app.inner().clone();
    blocking(move || Ok(lock(&app.session).engine.http.usage())).await
}

/// Everything "My mods" shows for the active install.
#[derive(Serialize)]
struct Installed {
    package_versions: std::collections::BTreeMap<String, String>,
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
            package_versions: s.package_versions(&t.install.id).unwrap_or_default(),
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
        let cat = catalog_for(&app);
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
        let cat = catalog_for(&app);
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
        let cat = catalog_for(&app);
        let s = lock(&app.session);
        let builds = cat.builds.clone();
        let t = s.target(&builds, None)?;
        let progress = progress_emitter(handle);
        Ok(s.engine
            .update(t, &cat, &key, version.as_deref(), &progress)?)
    })
    .await
}

#[tauri::command]
async fn previous_version(app: AppState<'_>, key: String) -> Res<Option<String>> {
    let app = app.inner().clone();
    blocking(move || {
        let cat = catalog_for(&app);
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
        let cat = catalog_for(&app);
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
        let cat = catalog_for(&app);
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
        let cat = catalog_for(&app);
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
        let cat = catalog_for(&app);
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
        let cat = catalog_for(&app2);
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

// The first inventory can race the library's initial catalog request. Use the
// local snapshot so that manual file matching always sees cached sources.
#[tauri::command]
async fn framework_scan(app: AppState<'_>, install_id: String) -> Res<FrameworkReport> {
    let app = app.inner().clone();
    blocking(move || {
        let catalog = catalog_for(&app);
        let session = scan_session(&app);
        let revision = app.keys.begin();
        let mut report = frameworks::scan(&session, &install_id, Some(&catalog))?;
        let s = lock(&app.session);
        aviary_core::locations::require(&s, &install_id, &report.fingerprint)?;
        if lock(&app.tracker).idle().is_ok()
            && aviary_core::inventory::expire_absent(&s, &install_id, &report.inventory).is_err()
        {
            report.inventory.warnings.push("reviewed-conflicts".into());
        }
        frameworks::launches::reconcile(&s, &mut report, None);
        app.keys.publish(&s, &mut report, revision);
        Ok(report)
    })
    .await
}

#[derive(Clone, Serialize)]
struct CheckProgress<'a> {
    install_id: &'a str,
    done: usize,
    total: usize,
}

fn resource_root(handle: &AppHandle) -> PathBuf {
    handle
        .path()
        .resource_dir()
        .map(|p| p.join("diagnostics"))
        .unwrap_or_default()
}

#[tauri::command]
async fn diagnostic_results(
    handle: AppHandle,
    app: AppState<'_>,
    install_id: String,
) -> Res<Diagnostics> {
    let app = app.inner().clone();
    blocking(move || {
        let inspector = Inspector::open(&lock(&app.session), &install_id, resource_root(&handle))?;
        Ok(inspector.results())
    })
    .await
}

async fn perform_check(
    handle: AppHandle,
    app: AppState<'_>,
    id: String,
    op: Operation,
) -> Res<Diagnostics> {
    let app = app.inner().clone();
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut current = lock(&app.check);
        if current.is_some() {
            return Err("Another diagnostic check is running.".to_owned().into());
        }
        *current = Some((id.clone(), stop.clone()));
    }
    let state = app.clone();
    let result = blocking(move || {
        let inspector = Inspector::open(&lock(&state.session), &id, resource_root(&handle))?;
        let progress = |done, total| {
            let _ = handle.emit(
                "diagnostic-progress",
                CheckProgress {
                    install_id: &id,
                    done,
                    total,
                },
            );
        };
        let result = inspector.run(op, &stop, &progress)?;
        if lock(&state.session).config.active.as_ref() != Some(&id) {
            return Err("The active game changed.".to_owned().into());
        }
        Ok(result)
    })
    .await;
    *lock(&app.check) = None;
    result
}

#[tauri::command]
fn cancel_diagnostics(app: AppState<'_>, install_id: String) {
    if let Some((id, stop)) = lock(&app.check).as_ref()
        && id == &install_id
    {
        stop.store(true, Ordering::Release);
    }
}

#[tauri::command]
async fn run_vise_diagnostics(
    handle: AppHandle,
    app: AppState<'_>,
    install_id: String,
) -> Res<Diagnostics> {
    perform_check(handle, app, install_id, Operation::Doctor).await
}

#[tauri::command]
async fn validate_luau_script(
    handle: AppHandle,
    app: AppState<'_>,
    install_id: String,
    path: String,
) -> Res<Diagnostics> {
    perform_check(handle, app, install_id, Operation::One(path)).await
}

#[tauri::command]
async fn validate_all_luau_scripts(
    handle: AppHandle,
    app: AppState<'_>,
    install_id: String,
) -> Res<Diagnostics> {
    perform_check(handle, app, install_id, Operation::All).await
}

#[tauri::command]
async fn framework_logs(app: AppState<'_>, install_id: String) -> Res<Vec<LogLine>> {
    let app = app.inner().clone();
    blocking(move || Ok(frameworks::logs(&lock(&app.session), &install_id)?)).await
}

#[tauri::command]
async fn framework_rules(app: AppState<'_>) -> Res<FrameworkRules> {
    let app = app.inner().clone();
    blocking(move || Ok(framework_rules::load(&lock(&app.session).dirs)?.0)).await
}

#[tauri::command]
async fn framework_releases(
    app: AppState<'_>,
    online: bool,
    only: Option<String>,
    install_id: Option<String>,
) -> Res<Vec<FrameworkRelease>> {
    let app = app.inner().clone();
    blocking(move || {
        let (dirs, build, http) = {
            let session = lock(&app.session);
            (
                session.dirs.clone(),
                session.install(install_id.as_deref())?.build_id.clone(),
                session.engine.http.clone(),
            )
        };
        Ok(framework_online::releases(
            http.as_ref(),
            &dirs,
            &build,
            online,
            only.as_deref(),
        )?)
    })
    .await
}

#[tauri::command]
async fn release_notes_page(
    app: AppState<'_>,
    url: String,
    page: u32,
    include_installer: bool,
) -> Res<aviary_core::catalog::NotesPage> {
    let app = app.inner().clone();
    blocking(move || {
        let s = scan_session(&app);
        Ok(aviary_core::catalog::release_notes_page(
            s.engine.http.as_ref(),
            &s.dirs,
            &url,
            page,
            include_installer,
        )?)
    })
    .await
}

#[tauri::command]
async fn package_guidance(
    app: AppState<'_>,
    id: Option<String>,
    release: String,
) -> Res<(
    Option<aviary_core::packages::PackageGuidance>,
    framework_online::guidance::Guide,
)> {
    let app = app.inner().clone();
    blocking(move || {
        let s = scan_session(&app);
        let guide = id.map(|id| s.package_guidance(&id)).transpose()?;
        Ok((
            guide,
            framework_online::guidance::parse(
                &release[..release.floor_char_boundary(release.len().min(512 * 1024))],
            ),
        ))
    })
    .await
}

#[tauri::command]
async fn set_package_method(
    app: AppState<'_>,
    id: String,
    digest: String,
    method: String,
    future: bool,
) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || Ok(lock(&app.session).set_package_method(&id, &digest, &method, future)?))
        .await
}

#[tauri::command]
async fn author_requirements(
    app: AppState<'_>,
    url: String,
    online: bool,
) -> Res<Option<AuthorRequirements>> {
    let app = app.inner().clone();
    blocking(move || {
        let (dirs, http) = {
            let s = lock(&app.session);
            (s.dirs.clone(), s.engine.http.clone())
        };
        Ok(framework_online::requirements(
            http.as_ref(),
            &dirs,
            &url,
            online,
        )?)
    })
    .await
}

#[tauri::command]
async fn download_framework(
    handle: AppHandle,
    app: AppState<'_>,
    id: String,
    version: String,
) -> Res<PackageInfo> {
    let app = app.inner().clone();
    blocking(move || {
        let progress = progress_emitter(handle);
        Ok(framework_online::download(
            &lock(&app.session),
            &id,
            &version,
            &progress,
        )?)
    })
    .await
}

#[tauri::command]
async fn manage_scan(app: AppState<'_>, install_id: String) -> Res<Vec<ManagedItem>> {
    let app = app.inner().clone();
    blocking(move || {
        let catalog = catalog_for(&app);
        let s = scan_session(&app);
        let builds = s.builds_offline();
        let target = s.target(&builds, None)?;
        if target.install.id != install_id {
            return Err("The active game changed. Refresh the file list."
                .to_string()
                .into());
        }
        Ok(s.manage_scan(target, &catalog)?)
    })
    .await
}

#[tauri::command]
async fn save_match(
    app: AppState<'_>,
    fingerprint: Option<String>,
    install_id: String,
    path: String,
    sha256: String,
    link: Option<ModLink>,
) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        if let Some(ref stamp) = fingerprint {
            aviary_core::locations::require(&s, &install_id, stamp)?;
        }
        Ok(s.save_match(&install_id, &path, &sha256, link)?)
    })
    .await
}

#[tauri::command]
async fn save_project_match(
    app: AppState<'_>,
    fingerprint: Option<String>,
    install_id: String,
    project: String,
    files: Vec<ProjectFile>,
    link: Option<ModLink>,
) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        if let Some(ref stamp) = fingerprint {
            aviary_core::locations::require(&s, &install_id, stamp)?;
        }
        Ok(s.save_project_match(&install_id, &project, &files, link)?)
    })
    .await
}

#[tauri::command]
async fn save_package_version(
    app: AppState<'_>,
    install_id: String,
    key: String,
    version: Option<String>,
) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || Ok(lock(&app.session).save_package_version(&install_id, &key, version)?)).await
}

#[tauri::command]
async fn save_version(
    app: AppState<'_>,
    fingerprint: Option<String>,
    install_id: String,
    path: String,
    sha256: String,
    version: Option<String>,
) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        if let Some(ref stamp) = fingerprint {
            aviary_core::locations::require(&s, &install_id, stamp)?;
        }
        Ok(s.save_version(&install_id, &path, &sha256, version)?)
    })
    .await
}

#[tauri::command]
async fn search_projects(app: AppState<'_>, host: String, query: String) -> Res<Vec<ProjectHit>> {
    let http = lock(&app.session).engine.http.clone();
    blocking(move || Ok(project::search(http.as_ref(), &host, &query)?)).await
}

#[tauri::command]
async fn project_info(app: AppState<'_>, url: String) -> Res<ProjectInfo> {
    let (dirs, http) = {
        let s = lock(&app.session);
        (s.dirs.clone(), s.engine.http.clone())
    };
    blocking(move || Ok(project::cached_info(http.as_ref(), &dirs, &url)?)).await
}

#[tauri::command]
async fn set_foreign_enabled(
    app: AppState<'_>,
    fingerprint: Option<String>,
    install_id: String,
    path: String,
    enabled: bool,
) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        if let Some(ref stamp) = fingerprint {
            aviary_core::locations::require(&s, &install_id, stamp)?;
        }
        let tracker = lock(&app.tracker);
        tracker.idle()?;
        let builds = s.builds_offline();
        let t = s.target(&builds, None)?;
        if t.install.id != install_id {
            return Err("The active game changed. Rescan files.".to_owned().into());
        }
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
        let cat = catalog_for(&app);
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
async fn play(
    handle: AppHandle,
    app: AppState<'_>,
    normal: Option<bool>,
) -> Res<(bool, Vec<String>)> {
    let runtime = app.inner().clone();
    let app = runtime.clone();
    let (target, id, alongside, watch) = blocking(move || {
        let s = lock(&app.session);
        let builds = s.builds_offline();
        let t = s.target(&builds, None)?;
        s.engine.guard(t).map_err(UiError::from)?;
        let normal = normal == Some(true)
            && s.engine.state(t)?.safe_mode.is_none()
            && lock(&app.tracker).idle().is_ok();
        let watch = normal
            .then(|| frameworks::launches::Watch::begin(&s, &t.install.id))
            .flatten();
        Ok((s.play_target(t), t.install.id.clone(), normal, watch))
    })
    .await?;
    match target {
        Some(p) => {
            handle
                .opener()
                .open_path(p.to_string_lossy(), None::<&str>)
                .map_err(|e| UiError::from(e.to_string()))?;
            if let Some(w) = watch {
                portable::watch(runtime.clone(), w, id.clone());
            }
            let issues = if alongside {
                blocking(move || {
                    let s = lock(&runtime.session);
                    if lock(&runtime.tracker).idle().is_err() {
                        return Ok(vec!["VIsta".to_string()]);
                    }
                    Ok(lock(&runtime.portable)
                        .alongside(&s, &id)
                        .unwrap_or_else(|_| vec!["VIsta".to_string()]))
                })
                .await?
            } else {
                vec![]
            };
            Ok((true, issues))
        }
        None => Ok((false, vec![])),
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
    if !aviary_core::forge::trusted_web(&url) && aviary_core::portwatch::fragment(&url).is_none() {
        return Err(UiError {
            kind: "invalid".into(),
            network: None,
            limit_mib: None,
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
    project: Option<String>,
    added_at: Option<String>,
    id: String,
    name: String,
    kind: String,
    detail: String,
    enabled: bool,
    removable: bool,
}

fn sources_view(s: &Session) -> Vec<SourceView> {
    let mut v = vec![SourceView {
        project: None,
        added_at: None,
        id: OFFICIAL_ID.into(),
        name: "GTA VIsta".into(),
        kind: "official".into(),
        detail: "github.com/DeadshotOMEGA/GTA-VIsta-registry".into(),
        enabled: true,
        removable: false,
    }];
    for src in &s.config.sources {
        let project = src.repository().filter(|r| !r.is_github());
        let (kind, detail) = match &src.kind {
            SourceKind::Registry { url, .. } if project.is_some() => ("gitea", url.clone()),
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
            project: src.repository().map(|repo| repo.web()),
            added_at: src.added_at.clone(),
            id: src.id.clone(),
            name: project
                .map(|r| format!("{}/{}", r.owner, r.name))
                .unwrap_or_else(|| src.name.clone()),
            kind: kind.into(),
            detail,
            enabled: src.enabled,
            removable: true,
        });
    }
    v
}

#[tauri::command]
async fn repositories(app: AppState<'_>) -> Res<Vec<RepositoryLinks>> {
    let app = app.inner().clone();
    blocking(move || Ok(lock(&app.session).config.repositories())).await
}

#[tauri::command]
async fn set_repositories(app: AppState<'_>, links: RepositoryLinks) -> Res<Vec<RepositoryLinks>> {
    let app = app.inner().clone();
    blocking(move || {
        let mut session = lock(&app.session);
        session.set_repositories(links)?;
        Ok(session.config.repositories())
    })
    .await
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
        // The CLI also supports local file indexes for tests. Desktop links must be HTTPS.
        if url.trim().starts_with("file://") {
            return Err(aviary_core::Error::Invalid("use an HTTPS source URL".into()).into());
        }
        let src = source_from_url(&url, public_key)?;
        let mut s = lock(&app.session);
        let id = src.id.clone();
        let mut config = s.config.clone();
        if !config.add_source(src) {
            return Ok(sources_view(&s));
        }
        config.save(&s.dirs.config_file())?;
        s.config = config;
        *lock(&app.catalog) = None;
        drop(s);
        load_view(&app, RefreshMode::SourceDue(id));
        Ok(sources_view(&lock(&app.session)))
    })
    .await
}

#[tauri::command]
async fn project_decision(
    app: AppState<'_>,
    install_id: String,
    request: aviary_core::installation::review::Request,
) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        let tracker = lock(&app.tracker);
        tracker.idle()?;
        let cat = lock(&app.catalog);
        let cat = cat
            .as_ref()
            .ok_or_else(|| UiError::from("Refresh the catalog first.".to_string()))?;
        if matches!(request.decision.action.as_str(), "confirm" | "identify") {
            let source = request
                .catalog_key
                .as_ref()
                .and_then(|k| cat.get(k))
                .map(|m| &m.source_id);
            let (snapshot, status) = load_with(
                s.engine.http.as_ref(),
                &s.dirs,
                &s.config,
                s.config.active_install().map(|i| i.build_id.as_str()),
                RefreshMode::Snapshot,
            );
            if !status
                .iter()
                .any(|r| Some(&r.source_id) == source && !r.stale)
                || request
                    .catalog_key
                    .as_ref()
                    .and_then(|k| snapshot.get(k))
                    .and_then(|m| m.entry.latest())
                    != request.latest.as_ref()
            {
                return Err("Refresh the release before confirming it."
                    .to_string()
                    .into());
            }
        }
        Ok(aviary_core::installation::review::save(
            &s,
            &install_id,
            cat,
            request,
        )?)
    })
    .await
}
#[tauri::command]
async fn source_decision(
    app: AppState<'_>,
    id: String,
    occurrence: u64,
    action: String,
) -> Res<()> {
    let s = lock(&app.session);
    if !(id == OFFICIAL_ID || s.config.sources.iter().any(|v| v.id == id)) || action == "reset" {
        return Err("Unknown source".to_string().into());
    }
    let snapshot = if aviary_core::catalog::review::needs_snapshot(&s.dirs, &id) {
        load_with(
            s.engine.http.as_ref(),
            &s.dirs,
            &s.config,
            s.config.active_install().map(|i| i.build_id.as_str()),
            RefreshMode::Snapshot,
        )
        .1
        .into_iter()
        .find(|v| v.source_id == id)
        .map(|v| v.review)
    } else {
        None
    };
    Ok(aviary_core::catalog::review::act_with_snapshot(
        &s.dirs,
        &id,
        occurrence,
        &action,
        snapshot.as_ref(),
    )?)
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
            aviary_core::catalog::review::act(&s.dirs, &id, 0, "reset")?;
            s.config.sources.retain(|x| x.id != id);
        } else if let Some(e) = enabled
            && let Some(src) = s.config.sources.iter_mut().find(|x| x.id == id)
        {
            if src.enabled == e {
                return Ok(sources_view(&s));
            }
            src.enabled = e;
        }
        s.save()?;
        *lock(&app.catalog) = None;
        drop(s);
        if !remove && enabled == Some(true) {
            load_view(&app, RefreshMode::SourceDue(id));
        }
        Ok(sources_view(&lock(&app.session)))
    })
    .await
}

#[derive(Serialize)]
struct Storage {
    applications: PathBuf,
    library_bytes: u64,
    downloads: PathBuf,
    staging: PathBuf,
}

fn storage_info(s: &Session) -> Storage {
    Storage {
        library_bytes: aviary_core::library::size(&s.dirs),
        downloads: s.storage_path(Folder::Downloads),
        staging: s.storage_path(Folder::Staging),
        applications: s.storage_path(Folder::Applications),
    }
}

#[tauri::command]
async fn packages(app: AppState<'_>) -> Res<Vec<PackageInfo>> {
    let app = app.inner().clone();
    blocking(move || Ok(lock(&app.session).packages())).await
}

#[tauri::command]
async fn remove_uninstalled_project(
    app: AppState<'_>,
    source_id: Option<String>,
    package_id: Option<String>,
) -> Res<aviary_core::packages::RetentionReport> {
    let app = app.inner().clone();
    blocking(move || {
        let catalog = catalog_for(&app);
        let mut session = lock(&app.session);
        let tracker = lock(&app.tracker);
        for game in &session.config.installs {
            if tracker.state(&game.id)?.phase != "idle" {
                return Err(
                    "Finish or discard installation tracking before removing a project."
                        .to_string()
                        .into(),
                );
            }
        }
        let report = session.remove_uninstalled_project(
            &catalog,
            source_id.as_deref(),
            package_id.as_deref(),
        )?;
        *lock(&app.catalog) = None;
        Ok(report)
    })
    .await
}

#[tauri::command]
async fn clear_project_packages(
    app: AppState<'_>,
    id: String,
) -> Res<aviary_core::packages::RetentionReport> {
    let app = app.inner().clone();
    blocking(move || {
        let session = lock(&app.session);
        let tracker = lock(&app.tracker);
        for game in &session.config.installs {
            if tracker.state(&game.id)?.phase != "idle" {
                return Err(
                    "Finish or discard installation tracking before clearing packages."
                        .to_string()
                        .into(),
                );
            }
        }
        Ok(session.clear_project_packages(&id)?)
    })
    .await
}

/// A repository can replace an asset without changing the tag. The client's
/// selection only guards against drift. The catalog supplies all transfer inputs.
fn check_selection(catalog: &Catalog, key: &str, tag: &str, asset: &Asset) -> Res<()> {
    if catalog
        .get(key)
        .and_then(|m| m.entry.version(tag))
        .is_some_and(|release| release.available && release.asset == *asset)
    {
        Ok(())
    } else {
        Err(
            "This release changed. Review the selected file and try again."
                .to_string()
                .into(),
        )
    }
}

fn check_identity(
    cat: &Catalog,
    key: &str,
    tag: &str,
    identity: &Option<aviary_core::model::ReleaseIdentity>,
) -> Res<()> {
    if cat
        .get(key)
        .and_then(|m| m.entry.version(tag))
        .is_some_and(|v| v.identity == *identity)
    {
        Ok(())
    } else {
        Err("The release changed. Refresh before downloading."
            .to_string()
            .into())
    }
}
#[tauri::command]
async fn download_mod(
    handle: AppHandle,
    app: AppState<'_>,
    key: String,
    version: String,
    asset: Asset,
    identity: Option<aviary_core::model::ReleaseIdentity>,
) -> Res<PackageInfo> {
    let app = app.inner().clone();
    blocking(move || {
        let catalog = catalog_for(&app);
        check_selection(&catalog, &key, &version, &asset)?;
        check_identity(&catalog, &key, &version, &identity)?;
        let progress = progress_emitter(handle);
        Ok(lock(&app.session).download_mod(&catalog, &key, &version, &progress)?)
    })
    .await
}

#[tauri::command]
async fn stage_download(app: AppState<'_>, id: String) -> Res<PackageInfo> {
    let app = app.inner().clone();
    blocking(move || Ok(lock(&app.session).stage_download(&id)?)).await
}

#[tauri::command]
async fn confirm_large_stage(app: AppState<'_>, id: String, digest: String) -> Res<PackageInfo> {
    let app = app.inner().clone();
    blocking(move || Ok(lock(&app.session).confirm_large_stage(&id, &digest)?)).await
}

#[tauri::command]
async fn dismiss_large_stage(app: AppState<'_>, id: String, digest: String) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        lock(&app.session).dismiss_large_stage(&id, &digest);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn set_storage(app: AppState<'_>, folder: Folder, path: Option<PathBuf>) -> Res<Storage> {
    let app = app.inner().clone();
    blocking(move || {
        let mut s = lock(&app.session);
        s.set_storage(folder, path)?;
        Ok(storage_info(&s))
    })
    .await
}

#[tauri::command]
async fn open_storage(handle: AppHandle, app: AppState<'_>, folder: Folder) -> Res<()> {
    let app = app.inner().clone();
    let path = blocking(move || Ok(lock(&app.session).storage_folder(folder)?)).await?;
    handle
        .opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| UiError::from(e.to_string()))
}

#[tauri::command]
async fn open_package(handle: AppHandle, app: AppState<'_>, id: String, folder: Folder) -> Res<()> {
    let app = app.inner().clone();
    let path = blocking(move || Ok(lock(&app.session).package_folder(&id, folder)?)).await?;
    handle
        .opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| UiError::from(e.to_string()))
}

#[tauri::command]
async fn storage(app: AppState<'_>) -> Res<Storage> {
    let app = app.inner().clone();
    blocking(move || Ok(storage_info(&lock(&app.session)))).await
}

/// This button prunes only the legacy cache. Release retention runs after a tracked installation.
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
        Ok(storage_info(&s))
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
            Some("en"),
            s.config.theme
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
    let _ = session.engine.http.github("restore", "");
    let logs = session.dirs.logs();
    let state = Arc::new(App {
        session: Mutex::new(session),
        catalog: Mutex::new(None),
        scan_stop: AtomicBool::new(false),
        links: Mutex::new(links_in(&std::env::args().collect::<Vec<_>>())),
        extra_stop: Arc::new(AtomicBool::new(false)),
        extra_busy: AtomicBool::new(false),
        check: Mutex::new(None),
        installer: Mutex::new(()),
        tracker: Mutex::default(),
        portable: Mutex::default(),
        keys: Default::default(),
        watch_epoch: Default::default(),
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
            mod_appearances,
            mod_image,
            save_mod_appearance,
            github_connection,
            api_usage,
            installed,
            plan_install,
            apply,
            set_enabled,
            update_mod,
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
            framework_scan,
            inventory::review_duplicate,
            key_bindings::scan_key_bindings,
            key_bindings::ignore_binding_scan_file,
            key_bindings::scan_staged_bindings,
            key_bindings::review_key_binding,
            key_bindings::change_binding,
            key_bindings::binding_readme,
            key_bindings::inspect_binding_config,
            key_bindings::binding_export,
            key_bindings::binding_folder,
            portable::portable_list,
            portable::portable_change,
            portable::portable_shortcut,
            portable::portable_launch,
            portable::portable_folder,
            preview22::select_release,
            preview22::game_locations,
            preview22::save_location,
            preview22::open_location,
            preview22::open_launcher,
            preview22::compare_installations,
            preview22::restore_links,
            preview22::repair_link,
            preview22::portwatch_view,
            preview22::portwatch_link,
            preview22::portwatch_image,
            installation::installation_report,
            installation::tracking_state,
            installation::tracking_start,
            installation::tracking_open_folder,
            installation::tracking_finish,
            installation::tracking_cancel,
            installation::tracking_review,
            installation::tracking_save,
            framework_setup::framework_packages,
            framework_setup::open_framework_package,
            framework_setup::stage_framework_package,
            framework_setup::run_vise_installer,
            diagnostic_results,
            run_vise_diagnostics,
            validate_luau_script,
            validate_all_luau_scripts,
            cancel_diagnostics,
            framework_logs,
            framework_rules,
            framework_releases,
            author_requirements,
            package_guidance,
            release_notes_page,
            set_package_method,
            download_framework,
            manage_scan,
            save_match,
            save_project_match,
            save_version,
            save_package_version,
            search_projects,
            project_info,
            set_foreign_enabled,
            safe_mode,
            fix,
            play,
            open_mods_folder,
            open_link,
            repositories,
            set_repositories,
            sources,
            add_source,
            set_source,
            source_decision,
            project_decision,
            storage,
            set_storage,
            open_storage,
            packages,
            download_mod,
            local_import::local_release,
            local_import::local_project_zip,
            local_import::local_framework,
            stage_download,
            confirm_large_stage,
            dismiss_large_stage,
            open_package,
            clear_project_packages,
            remove_uninstalled_project,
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
    fn wire_contract_keeps_safe_details_and_distinguishes_forbidden() {
        let http = NetworkError {
            host: "api.github.com".into(),
            resource: "core".into(),
            status: Some(403),
            kind: "forbidden".into(),
            retry_at: None,
            detail: "Access denied".into(),
        };
        let error = UiError::from(aviary_core::Error::Http(http));
        let body = serde_json::to_value(&error).unwrap();
        assert_eq!(body["kind"], "forbidden");
        assert_eq!(body["network"]["status"], 403);
        assert!(body["network"]["retry_at"].is_null());
        assert!(matches!(
            serde_json::from_str::<CatalogMode>(r#""source_due""#).unwrap(),
            CatalogMode::SourceDue
        ));

        let tmp = tempfile::tempdir().unwrap();
        let dirs = aviary_core::paths::DataDirs::new(tmp.path());
        let (cat, source_status) = load_with(
            &aviary_core::net::Net::new().unwrap(),
            &dirs,
            &Default::default(),
            None,
            RefreshMode::Snapshot,
        );
        let body = serde_json::to_value(CatalogView {
            warnings: Default::default(),
            catalog: Arc::new(cat),
            source_status,
        })
        .unwrap();
        assert!(body["mods"].is_array());
        assert!(body["problems"].as_array().unwrap().is_empty());
        assert_eq!(body["source_status"][0]["source_id"], OFFICIAL_ID);
        assert_eq!(body["source_status"][0]["next_due_at"], 0);
    }

    #[test]
    fn accepts_our_mod_links_and_skips_hidden_lists_before_limiting_the_queue() {
        let args = [
            "gtavista.exe",
            "aviary://mod/legacy",
            "gtavista://mod/test",
            "GTAVISTA://list/12345678",
            "gtavista://list/other-list",
            "gtavista://LiSt/disabled",
            "gtavista://list/another",
            "GTAVISTA://MOD/next",
            "gtavista://mod/third",
            "gtavista://mod/fourth",
            "gtavista://mod/fifth",
        ];
        assert_eq!(
            links_in(&args.map(String::from)),
            [args[2], args[7], args[8], args[9]]
        );
    }

    #[test]
    fn changing_release_asset_invalidates_the_download_selection() {
        let entry = serde_json::from_value(serde_json::json!({
            "schema":1,"id":"demo","name":"Test","author":"Author",
            "homepage":"https://github.com/owner/demo","summary":{"en":"Example"},
            "versions":[{"version":"1.0","install":[],"asset":{
                "url":"https://example.com/example.zip","sha256":"", "size":123
            }}]
        }))
        .unwrap();
        let catalog = Catalog {
            builds: vec![],
            mods: vec![aviary_core::catalog::CatalogMod {
                key: "example".into(),
                source_id: "demo".into(),
                source_name: "Demo".into(),
                trust: aviary_core::catalog::Trust::Unverified,
                entry,
                fit: Default::default(),
            }],
            problems: vec![],
            offline: true,
            generated: None,
        };
        let asset = &catalog.mods[0].entry.versions[0].asset;
        assert!(check_selection(&catalog, "example", "1.0", asset).is_ok());
        for changed in [
            Asset {
                size: asset.size + 1,
                ..asset.clone()
            },
            Asset {
                url: format!("{}.other", asset.url),
                ..asset.clone()
            },
            Asset {
                sha256: "different".into(),
                ..asset.clone()
            },
        ] {
            assert!(check_selection(&catalog, "example", "1.0", &changed).is_err());
        }
        assert!(check_selection(&catalog, "example", "2.0", asset).is_err());
    }

    #[test]
    fn saved_gta_hub_project_is_not_displayed_as_a_catalog() {
        let tmp = tempfile::tempdir().unwrap();
        let mut session = Session::open_at(
            tmp.path().join("test"),
            Arc::new(aviary_core::net::Net::new().unwrap()),
            Arc::new(aviary_core::engine::SystemProbe),
        )
        .unwrap();
        let url = "https://git.gtahub.st/seven/homestead";
        let mut old = source_from_url(url, None).unwrap();
        old.name = "git.gtahub.st".into();
        old.enabled = false;
        session.config.sources.push(old);
        let views = sources_view(&session);
        assert_eq!(views[1].kind, "gitea");
        assert_eq!(views[1].name, "seven/homestead");
        assert_eq!(views[1].detail, url);
        assert!(!views[1].enabled);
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
