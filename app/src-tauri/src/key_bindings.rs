use super::{
    AppState, FrameworkReport, Res, Session, blocking, catalog_for, frameworks, lock, scan_session,
};
use aviary_core::key_bindings::{self as keys, Cache, Context, Report};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Default)]
pub(super) struct Runtime {
    ticket: AtomicUsize,
    proposal: Mutex<Option<(String, String, std::time::Instant)>>,
    current: Mutex<Option<Arc<Context>>>,
    worker: Mutex<(Cache, Option<Report>)>,
}
fn stale() -> String {
    "keyBindings.stale".into()
}
impl Runtime {
    pub fn begin(&self) -> usize {
        self.ticket.fetch_add(1, Ordering::Relaxed) + 1
    }
    pub fn publish(&self, s: &Session, r: &mut FrameworkReport, n: usize) {
        let mut current = lock(&self.current);
        if let Some(c) = current.as_ref()
            && c.revision.parse::<usize>().unwrap_or(0) > n
            && c.validate(s, &r.install_id).is_ok()
        {
            r.binding_revision = Some(c.revision.clone());
            return;
        }
        r.binding_revision = Some(n.to_string());
        *current = Context::new(s, r, n.to_string()).ok().map(Arc::new);
    }
    fn get(&self, s: &Session, id: &str, revision: &str) -> Res<Arc<Context>> {
        let ctx = lock(&self.current)
            .clone()
            .filter(|c| c.revision == revision)
            .ok_or_else(stale)?;
        ctx.validate(s, id).map_err(|_| stale())?;
        Ok(ctx)
    }
}

#[tauri::command]
pub(super) async fn scan_key_bindings(
    app: AppState<'_>,
    install_id: String,
    revision: String,
) -> Res<Report> {
    let app = app.inner().clone();
    blocking(move || {
        let mut worker = lock(&app.keys.worker);
        let ctx = app.keys.get(&lock(&app.session), &install_id, &revision)?;
        if let Some(last) = worker.1.as_ref()
            && last.revision == revision
        {
            return Ok(last.clone());
        }
        let mut r = keys::scan(&ctx, &mut worker.0);
        let s = lock(&app.session);
        app.keys.get(&s, &install_id, &revision)?;
        let idle = lock(&app.tracker).idle().is_ok();
        keys::enrich(&s, &ctx, &mut r, idle);
        keys::apply_reviews(&s, &mut r, idle)?;
        worker.1 = Some(r.clone());
        Ok(r)
    })
    .await
}

#[tauri::command]
pub(super) async fn ignore_binding_scan_file(
    app: AppState<'_>,
    install_id: String,
    revision: String,
    file: String,
    ignore: bool,
) -> Res<Report> {
    let app = app.inner().clone();
    blocking(move || {
        let mut worker = lock(&app.keys.worker);
        let s = lock(&app.session);
        let ctx = app.keys.get(&s, &install_id, &revision)?;
        let previous = worker.1.as_ref().ok_or_else(stale)?;
        keys::set_scan_ignore(&s, &ctx, previous, &file, ignore)?;
        worker.1 = None;
        *lock(&app.keys.proposal) = None;
        let mut report = keys::scan(&ctx, &mut worker.0);
        let idle = lock(&app.tracker).idle().is_ok();
        keys::enrich(&s, &ctx, &mut report, idle);
        keys::apply_reviews(&s, &mut report, idle)?;
        worker.1 = Some(report.clone());
        Ok(report)
    })
    .await
}

#[tauri::command]
pub(super) async fn scan_staged_bindings(
    app: AppState<'_>,
    install_id: String,
    revision: String,
    package_id: String,
) -> Res<keys::StagedBindings> {
    let app = app.inner().clone();
    blocking(move || {
        let session = scan_session(&app);
        let ctx = app.keys.get(&session, &install_id, &revision)?;
        let cached = lock(&app.keys.worker)
            .1
            .as_ref()
            .filter(|r| r.revision == revision)
            .cloned();
        let installed = cached.unwrap_or_else(|| {
            let mut r = keys::scan(&ctx, &mut Cache::default());
            // Include observed bindings without recovering or saving workspace state.
            keys::enrich(&session, &ctx, &mut r, false);
            r
        });
        let result = keys::scan_staged(&session, &package_id, &installed)?;
        app.keys.get(&lock(&app.session), &install_id, &revision)?;
        Ok(result)
    })
    .await
}

#[tauri::command]
pub(super) async fn review_key_binding(
    app: AppState<'_>,
    install_id: String,
    revision: String,
    group_id: String,
    decision: String,
) -> Res<Report> {
    let app = app.inner().clone();
    blocking(move || {
        let mut worker = lock(&app.keys.worker);
        let session = scan_session(&app);
        app.keys.get(&session, &install_id, &revision)?;
        if !worker.1.as_ref().is_some_and(|r| {
            r.revision == revision && r.complete && r.groups.iter().any(|g| g.id == group_id)
        }) {
            return Err(stale().into());
        }
        let fresh = frameworks::scan(&session, &install_id, Some(&catalog_for(&app)))?;
        let ctx = Context::new(&session, &fresh, revision.clone())?;
        let mut r = keys::scan(&ctx, &mut worker.0);
        let s = lock(&app.session);
        app.keys.get(&s, &install_id, &revision)?;
        ctx.validate(&s, &install_id)?;
        let tracker = lock(&app.tracker);
        tracker
            .idle()
            .map_err(|_| "keyBindings.tracking".to_string())?;
        keys::enrich(&s, &ctx, &mut r, true);
        keys::decide(&s, &mut r, &group_id, &decision)?;
        worker.1 = Some(r.clone());
        Ok(r)
    })
    .await
}

use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

#[tauri::command]
pub(super) async fn inspect_binding_config(
    window: tauri::WebviewWindow,
    app: AppState<'_>,
    install_id: String,
    revision: String,
) -> Res<Option<keys::Inspection>> {
    let app = app.inner().clone();
    blocking(move || {
        let Some(file) = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("GTA VIsta · Key Bindings")
            .add_filter(
                "INI, CFG, JSON, TOML, XML",
                &["ini", "cfg", "json", "toml", "xml"],
            )
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        let ctx = app.keys.get(&lock(&app.session), &install_id, &revision)?;
        let result = keys::inspect_config(&ctx, &path)?;
        app.keys.get(&lock(&app.session), &install_id, &revision)?;
        Ok(Some(result))
    })
    .await
}

#[tauri::command]
pub(super) async fn change_binding(
    app: AppState<'_>,
    install_id: String,
    revision: String,
    stamp: String,
    request: keys::Request,
) -> Res<Option<keys::Proposal>> {
    let app = app.inner().clone();
    blocking(move || {
        let mut worker = lock(&app.keys.worker);
        let catalog = catalog_for(&app);
        let s = lock(&app.session);
        app.keys.get(&s, &install_id, &revision)?;
        let tracker = lock(&app.tracker);
        let idle = tracker.idle().is_ok();
        if let keys::Request::Edit {
            commit: Some(token),
            ..
        } = &request
        {
            let issued = lock(&app.keys.proposal).take();
            if !issued.is_some_and(|(rev, id, t)| {
                rev == revision && id == *token && t.elapsed().as_secs() < 300
            }) {
                return Err(stale().into());
            }
            if !idle {
                return Err("keyBindings.tracking".to_string().into());
            }
            aviary_core::tx::recover(&s.dirs, &install_id)?;
        }
        let fresh = frameworks::scan(&s, &install_id, Some(&catalog))?;
        let ctx = Context::new(&s, &fresh, revision.clone())?;
        let mut r = keys::scan(&ctx, &mut worker.0);
        keys::enrich(&s, &ctx, &mut r, idle);
        let result = keys::perform(&s, &ctx, &r, &stamp, request);
        let mut issued = lock(&app.keys.proposal);
        if let Ok(Some(p)) = &result {
            *issued = Some((revision, p.token.clone(), std::time::Instant::now()));
        } else {
            *issued = None;
            worker.1 = None;
        }
        Ok(result?)
    })
    .await
}
#[tauri::command]
pub(super) async fn binding_readme(
    app: AppState<'_>,
    project: String,
    clue: String,
    refresh: bool,
    install_id: Option<String>,
) -> Res<keys::Results> {
    let app = app.inner().clone();
    blocking(move || {
        let version = {
            let worker = lock(&app.keys.worker);
            worker
                .1
                .as_ref()
                .filter(|r| Some(&r.install_id) == install_id.as_ref())
                .and_then(|r| r.workspace.owners.iter().find(|p| p.id == project))
                .and_then(|p| p.version.clone())
        };
        let s = scan_session(&app);
        if s.config.active != install_id {
            return Err(stale().into());
        }
        let result = keys::lookup(&s, &project, version.as_deref(), &clue, refresh)?;
        if lock(&app.session).config.active != install_id {
            return Err(stale().into());
        }
        Ok(result)
    })
    .await
}
#[tauri::command]
pub(super) async fn binding_folder(
    handle: tauri::AppHandle,
    app: AppState<'_>,
    install_id: String,
) -> Res<()> {
    let path = keys::backup_dir(&lock(&app.session), &install_id)?;
    handle
        .opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| super::UiError::from(e.to_string()))
}
#[tauri::command]
pub(super) async fn binding_export(
    window: tauri::WebviewWindow,
    app: AppState<'_>,
    install_id: String,
    revision: String,
    stamp: String,
    request: keys::Export,
) -> Res<bool> {
    let app = app.inner().clone();
    blocking(move || {
        let ext = request.format.as_str();
        if !matches!(ext, "html" | "csv" | "json") {
            return Err(stale().into());
        }
        let Some(file) = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("GTA VIsta · Key Bindings")
            .add_filter(ext, &[ext])
            .set_file_name(format!("VIsta-bindings.{ext}"))
            .blocking_save_file()
        else {
            return Ok(false);
        };
        let p = file.into_path().map_err(|e| e.to_string())?;
        let worker = lock(&app.keys.worker);
        let s = lock(&app.session);
        app.keys.get(&s, &install_id, &revision)?;
        let r = worker
            .1
            .as_ref()
            .filter(|r| {
                r.revision == revision
                    && r.install_id == install_id
                    && !stamp.is_empty()
                    && stamp == r.workspace.stamp
            })
            .ok_or_else(stale)?;
        keys::save_export(&s, &p, &request, &keys::render(r, &request)?)?;
        Ok(true)
    })
    .await
}
