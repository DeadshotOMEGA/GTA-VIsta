use super::{AppState, Res, blocking, lock};

#[tauri::command]
pub(super) async fn review_duplicate(
    app: AppState<'_>,
    install_id: String,
    id: String,
    action: String,
) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let session = lock(&app.session);
        let tracker = lock(&app.tracker);
        tracker.idle()?;
        Ok(aviary_core::inventory::review_duplicate(
            &session,
            &install_id,
            &id,
            &action,
        )?)
    })
    .await
}
