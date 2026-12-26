//! Read-only discovery and one explicitly requested installation session.
use super::{AppState, Res, UiError, blocking, lock};
use aviary_core::installation::{
    self as core, Confirmation, Draft, InstallationReport, Record, TrackingState,
};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};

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
) -> Res<TrackingState> {
    let app = app.inner().clone();
    blocking(move || {
        let _guard = app
            .installer
            .try_lock()
            .map_err(|_| UiError::from("Wait for the VISE installer to close.".to_owned()))?;
        let s = lock(&app.session);
        Ok(lock(&app.tracker).start(
            &s,
            &install_id,
            draft,
            progress(handle, install_id.clone()),
        )?)
    })
    .await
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
) -> Res<Record> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        Ok(lock(&app.tracker).save_reviewed(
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
