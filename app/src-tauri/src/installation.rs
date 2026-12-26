//! Read-only discovery and one explicitly requested installation session.
use super::{AppState, Res, UiError, blocking, lock};
use aviary_core::{
    installation::{
        self as core, Confirmation, Draft, InstallationReport, SavedInstallation, TrackingFolder,
        TrackingState,
    },
    locations::{self, ResolvedLocations},
    packages::{Folder, StageInspection},
};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
use tauri_plugin_opener::OpenerExt;

#[derive(serde::Serialize)]
pub(super) struct TrackingStarted {
    #[serde(flatten)]
    state: TrackingState,
    inspection: Option<StageInspection>,
    stage_root: Option<std::path::PathBuf>,
    locations: Option<ResolvedLocations>,
}

pub(super) fn progress(handle: AppHandle, install_id: String) -> Arc<dyn Fn(u64) + Send + Sync> {
    let last = Mutex::new(None::<Instant>);
    Arc::new(move |events| {
        let Ok(mut time) = last.try_lock() else {
            return;
        };
        if time.is_some_and(|t| t.elapsed() < Duration::from_millis(180)) {
            return;
        }
        *time = Some(Instant::now());
        let _ = handle.emit(
            "installation-progress",
            serde_json::json!({"install_id":install_id,"events":events}),
        );
    })
}

#[tauri::command]
pub(super) async fn installation_report(
    app: AppState<'_>,
    install_id: String,
) -> Res<InstallationReport> {
    let app = app.inner().clone();
    blocking(move || {
        let snapshot = super::scan_session(&app);
        Ok(core::report(&snapshot, &install_id)?)
    })
    .await
}

#[tauri::command]
pub(super) async fn tracking_state(app: AppState<'_>, install_id: String) -> Res<TrackingState> {
    let app = app.inner().clone();
    blocking(move || Ok(lock(&app.tracker).state(&install_id)?)).await
}

#[tauri::command]
pub(super) async fn tracking_start(
    app: AppState<'_>,
    install_id: String,
    handle: AppHandle,
    draft: Draft,
) -> Res<TrackingStarted> {
    let app = app.inner().clone();
    blocking(move || {
        let _guard = app
            .installer
            .try_lock()
            .map_err(|_| UiError::from("Wait for the VISE installer to close.".to_owned()))?;
        let s = lock(&app.session);
        let stage_root = draft
            .package_id
            .as_deref()
            .and_then(|id| s.package_folder(id, Folder::Staging).ok());
        let (state, inspection) = lock(&app.tracker).start_with_progress(
            &s,
            &install_id,
            draft,
            progress(handle.clone(), install_id.clone()),
            |step| {
                let _ = handle.emit(
                    "installation-preparing",
                    serde_json::json!({ "install_id": install_id, "step": step }),
                );
            },
        )?;
        Ok(TrackingStarted {
            state,
            inspection,
            stage_root,
            locations: locations::current(&s, &install_id).ok(),
        })
    })
    .await
}

#[tauri::command]
pub(super) async fn tracking_open_folder(
    app: AppState<'_>,
    install_id: String,
    handle: AppHandle,
    id: String,
    target: TrackingFolder,
) -> Res<()> {
    let app = app.inner().clone();
    let path = blocking(move || {
        let s = lock(&app.session);
        Ok(lock(&app.tracker).ready_folder(&s, &install_id, &id, target)?)
    })
    .await?;
    handle
        .opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| UiError::from(e.to_string()))
}

#[tauri::command]
pub(super) async fn tracking_finish(app: AppState<'_>, install_id: String) -> Res<TrackingState> {
    let app = app.inner().clone();
    blocking(move || {
        let _guard = app
            .installer
            .try_lock()
            .map_err(|_| UiError::from("Wait for the VISE installer to close.".to_owned()))?;
        let s = lock(&app.session);
        Ok(lock(&app.tracker).finish(&s, &install_id)?)
    })
    .await
}

#[tauri::command]
pub(super) async fn tracking_cancel(app: AppState<'_>, install_id: String) -> Res<TrackingState> {
    let app = app.inner().clone();
    blocking(move || {
        let _guard = app
            .installer
            .try_lock()
            .map_err(|_| UiError::from("Wait for the VISE installer to close.".to_owned()))?;

        Ok(lock(&app.tracker).cancel(&install_id)?)
    })
    .await
}

#[tauri::command]
pub(super) async fn tracking_review(
    app: AppState<'_>,
    install_id: String,
    id: String,
) -> Res<TrackingState> {
    let app = app.inner().clone();
    blocking(move || {
        let _guard = app
            .installer
            .try_lock()
            .map_err(|_| UiError::from("Wait for the VISE installer to close.".to_owned()))?;
        let s = lock(&app.session);
        Ok(lock(&app.tracker).review(&s, &install_id, &id)?)
    })
    .await
}

#[tauri::command]
pub(super) async fn tracking_save(
    app: AppState<'_>,
    install_id: String,
    id: String,
    draft: Draft,
    paths: Vec<String>,
    link: bool,
    reviewed: Option<String>,
) -> Res<SavedInstallation> {
    let app = app.inner().clone();
    blocking(move || {
        let _guard = app
            .installer
            .try_lock()
            .map_err(|_| UiError::from("Wait for the VISE installer to close.".to_owned()))?;
        let s = lock(&app.session);
        Ok(lock(&app.tracker).save_with_retention(
            &s,
            &install_id,
            Confirmation {
                id,
                draft,
                paths,
                link,
            },
            reviewed.as_deref(),
        )?)
    })
    .await
}
