use super::*;
use aviary_core::{applications as apps, frameworks::launches::Watch};
#[tauri::command]
pub async fn portable_list(app: AppState<'_>) -> Res<Vec<apps::View>> {
    let app = app.inner().clone();
    blocking(move || {
        Ok(apps::list(
            &scan_session(&app),
            &apps::SystemProcesses::snapshot(),
        )?)
    })
    .await
}
#[tauri::command]
pub async fn portable_change(
    app: AppState<'_>,
    request: apps::Request,
) -> Res<Option<apps::Inspection>> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        lock(&app.tracker).idle()?;
        Ok(apps::change(
            &s,
            request,
            &apps::SystemProcesses::snapshot(),
        )?)
    })
    .await
}
#[tauri::command]
pub async fn portable_shortcut(app: AppState<'_>, request: apps::ShortcutChange) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        Ok(apps::change_shortcut(&s, request)?)
    })
    .await
}
#[tauri::command]
pub async fn portable_launch(app: AppState<'_>, id: String, revision: String) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        lock(&app.tracker).idle()?;
        lock(&app.portable).launch(&s, &id, &revision)?;
        Ok(())
    })
    .await
}
#[tauri::command]
pub async fn portable_folder(
    handle: AppHandle,
    app: AppState<'_>,
    id: String,
    which: String,
) -> Res<()> {
    let path = apps::folder(&lock(&app.session), &id, &which)?;
    handle
        .opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| UiError::from(e.to_string()))
}
pub fn watch(app: Arc<App>, mut w: Watch, id: String) {
    let seq = app.watch_epoch.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let mut snapshots = 0;
        for _ in 0..180 {
            if seq != app.watch_epoch.load(Ordering::SeqCst) {
                return;
            }
            if w.check() {
                let session = scan_session(&app);
                if session.config.active.as_ref() != Some(&id) {
                    return;
                }
                if let Ok(mut report) = frameworks::scan(&session, &id, None)
                    && w.check()
                {
                    let s = lock(&app.session);
                    if seq != app.watch_epoch.load(Ordering::SeqCst)
                        || aviary_core::locations::require(&s, &id, &report.fingerprint).is_err()
                    {
                        return;
                    }
                    frameworks::launches::reconcile(&s, &mut report, Some(&w));
                }
                snapshots += 1;
                if snapshots >= 8 {
                    return;
                }
                std::thread::sleep(Duration::from_secs(4));
            }
            if w.ended {
                return;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}
