use super::*;
use aviary_core::{locations, manage::recovery, portwatch};

#[tauri::command]
pub async fn game_locations(
    app: AppState<'_>,
    install_id: String,
) -> Res<locations::ResolvedLocations> {
    let app = app.inner().clone();
    blocking(move || Ok(locations::current(&lock(&app.session), &install_id)?)).await
}
#[tauri::command]
pub async fn save_location(
    app: AppState<'_>,
    install_id: String,
    fingerprint: String,
    key: String,
    path: Option<PathBuf>,
) -> Res<Boot> {
    let app = app.inner().clone();
    blocking(move || {
        let mut s = lock(&app.session);
        lock(&app.tracker).idle()?;
        locations::save(&mut s, &install_id, &fingerprint, &key, path)?;
        Ok(boot_info(&s))
    })
    .await
}
#[tauri::command]
pub async fn open_location(
    handle: AppHandle,
    app: AppState<'_>,
    install_id: String,
    fingerprint: String,
    key: String,
) -> Res<()> {
    let app = app.inner().clone();
    let path = blocking(move || {
        Ok(locations::require(&lock(&app.session), &install_id, &fingerprint)?.folder(&key)?)
    })
    .await?;
    handle
        .opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| UiError::from(e.to_string()))
}
#[tauri::command]
pub async fn open_launcher(app: AppState<'_>, install_id: String, fingerprint: String) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let s = lock(&app.session);
        lock(&app.tracker).idle()?;
        let mut child = locations::launcher(&s, &install_id, &fingerprint)?
            .spawn()
            .map_err(|e| UiError::from(e.to_string()))?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    })
    .await
}
#[tauri::command]
pub async fn compare_installations(
    app: AppState<'_>,
    install_id: String,
    old: String,
) -> Res<recovery::Comparison> {
    let app = app.inner().clone();
    blocking(move || {
        let cat = catalog_for(&app);
        let s = scan_session(&app);
        let stamp = locations::current(&s, &install_id)?.fingerprint;
        let view = recovery::compare(&s, &install_id, &old, &cat)?;
        locations::require(&lock(&app.session), &install_id, &stamp)?;
        Ok(view)
    })
    .await
}
#[tauri::command]
pub async fn restore_links(
    app: AppState<'_>,
    install_id: String,
    old: String,
    token: String,
    paths: Vec<String>,
) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let cat = catalog_for(&app);
        let s = lock(&app.session);
        lock(&app.tracker).idle()?;
        Ok(recovery::restore(
            &s,
            &install_id,
            &old,
            &token,
            &paths,
            &cat,
        )?)
    })
    .await
}
#[tauri::command]
pub async fn repair_link(app: AppState<'_>, install_id: String, token: String) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let cat = catalog_for(&app);
        let s = lock(&app.session);
        lock(&app.tracker).idle()?;
        Ok(recovery::repair(&s, &install_id, &token, &cat)?)
    })
    .await
}
#[tauri::command]
pub async fn portwatch_view(
    app: AppState<'_>,
    url: Option<String>,
    refresh: bool,
) -> Res<portwatch::View> {
    let app = app.inner().clone();
    blocking(move || {
        Ok(portwatch::view(
            &scan_session(&app),
            url.as_deref(),
            refresh,
        )?)
    })
    .await
}
#[tauri::command]
pub async fn portwatch_link(
    app: AppState<'_>,
    project: String,
    url: Option<String>,
    import: bool,
) -> Res<()> {
    let app = app.inner().clone();
    blocking(move || {
        let added = portwatch::link(&mut lock(&app.session), &project, url.as_deref(), import)?;
        if let Some(id) = added {
            *lock(&app.catalog) = None;
            load_view(&app, RefreshMode::SourceDue(id));
        }
        Ok(())
    })
    .await
}
#[tauri::command]
pub async fn portwatch_image(app: AppState<'_>, url: String) -> Res<String> {
    let app = app.inner().clone();
    blocking(move || Ok(portwatch::image(&scan_session(&app), &url)?)).await
}

#[tauri::command]
pub async fn select_release(app: AppState<'_>, install_id: String, exe: PathBuf) -> Res<Boot> {
    let app = app.inner().clone();
    blocking(move || {
        let mut s = lock(&app.session);
        lock(&app.tracker).idle()?;
        let boot = boot_info(&s);
        let release = boot
            .vodka_release
            .filter(|v| v.exe == exe && boot.active.as_ref() == Some(&install_id))
            .ok_or_else(|| {
                UiError::from(
                    "The selected VODKA release changed. Review Settings again.".to_string(),
                )
            })?;
        let id = aviary_core::config::Install::id_for(&exe);
        let prior = s.config.clone();
        if s.config.installs.iter().any(|i| i.id == id) {
            s.target(&s.builds_offline(), Some(&id))?;
        } else {
            let detected = Detected {
                build_id: release.build_id,
                build_name: "VODKA".into(),
                exe,
                label: release.label,
                has_mods_dir: release.mods_dir.as_ref().is_some_and(|p| p.is_dir()),
            };
            s.add_detected(
                &detected,
                Origin::AmericasLauncher,
                release.mods_dir,
                release.version,
            )?;
        }
        s.config.active = Some(id);
        if let Err(e) = s.save() {
            s.config = prior;
            return Err(e.into());
        }
        if let Some((_, stop)) = lock(&app.check).as_ref() {
            stop.store(true, Ordering::Release);
        }
        *lock(&app.catalog) = None;
        Ok(boot_info(&s))
    })
    .await
}
