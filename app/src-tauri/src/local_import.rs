//! The webview selects a release. Only the native picker can supply a path,
//! and only a separate decision in that window can request moving a ZIP.
use super::{
    App, AppState, Asset, Catalog, PackageInfo, Res, UiError, blocking, catalog_for,
    check_selection, framework_online, lock,
};
use std::{path::PathBuf, sync::Arc};
use tauri::WebviewWindow;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogResult};

enum Target {
    Mod {
        key: String,
        asset: Asset,
        identity: Option<aviary_core::model::ReleaseIdentity>,
    },
    Framework {
        install_id: String,
        id: String,
    },
}
impl Target {
    fn resolve(&self, app: &App, version: &str) -> Res<(Arc<Catalog>, String, Asset)> {
        match self {
            Self::Mod {
                key,
                asset,
                identity,
            } => {
                let catalog = catalog_for(app);
                check_selection(&catalog, key, version, asset)?;
                super::check_identity(&catalog, key, version, identity)?;
                Ok((catalog, key.clone(), asset.clone()))
            }
            Self::Framework { install_id, id } => {
                let s = lock(&app.session);
                if s.install(None)?.id != *install_id {
                    return Err("The selected game changed. Refresh Frameworks."
                        .to_string()
                        .into());
                }
                let (catalog, key) = framework_online::local_package(&s, id, version)?;
                let asset = catalog
                    .get(&key)
                    .and_then(|m| m.entry.version(version))
                    .ok_or_else(|| UiError::from("Check framework releases first.".to_owned()))?
                    .asset
                    .clone();
                Ok((Arc::new(catalog), key, asset))
            }
        }
    }
}

fn pick(window: &WebviewWindow, name: &str, version: &str) -> Res<Option<(PathBuf, bool)>> {
    let ext = name.rsplit('.').next().unwrap_or_default();
    let Some(picked) = window
        .dialog()
        .file()
        .set_parent(window)
        .set_title(format!("GTA VIsta · {version} · {name}"))
        .add_filter(name, &[ext])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|e| UiError::from(e.to_string()))?;
    if !ext.eq_ignore_ascii_case("zip") {
        return Ok(Some((path, false)));
    }
    let (copy, move_label, cancel, message) = {
        (
            "Copy",
            "Move",
            "Cancel",
            format!(
                "Save this ZIP for {version} in VIsta Downloads?\n{}\n\nCopy keeps the original. Move removes the original only after VIsta checks the saved copy.",
                path.display()
            ),
        )
    };
    let result = window
        .dialog()
        .message(message)
        .parent(window)
        .title("GTA VIsta")
        .buttons(MessageDialogButtons::YesNoCancelCustom(
            copy.into(),
            move_label.into(),
            cancel.into(),
        ))
        .blocking_show_with_result();
    let move_file = match result {
        MessageDialogResult::Custom(label) if label == move_label => true,
        MessageDialogResult::Custom(label) if label == copy => false,
        MessageDialogResult::Yes => false,
        _ => return Ok(None),
    };
    Ok(Some((path, move_file)))
}

fn import(
    window: WebviewWindow,
    app: &App,
    target: Target,
    version: &str,
) -> Res<Option<PackageInfo>> {
    let (_, key, asset) = target.resolve(app, version)?;
    let name = aviary_core::archive::single_name(&asset.url)?;
    // No session lock is held while the user is selecting a download.
    let Some((path, move_file)) = pick(&window, &name, version)? else {
        return Ok(None);
    };
    let (catalog, selected, current) = target.resolve(app, version)?;
    if selected != key || current != asset {
        return Err("The selected release changed. Review the file again."
            .to_owned()
            .into());
    }
    let (pkg, kept) = {
        let s = lock(&app.session);
        if let Target::Framework { install_id, .. } = &target
            && s.install(None)?.id != *install_id
        {
            return Err("The selected game changed. Refresh Frameworks."
                .to_owned()
                .into());
        }
        let pkg = s.stage_local_release(&catalog, &key, version, &path)?;
        let kept = move_file && s.finish_zip_move(&path, &pkg).is_err();
        (pkg, kept)
    };
    if kept {
        let message = {
            "The ZIP is in VIsta Downloads. VIsta could not safely move the original, so it kept both copies."
        };
        window
            .dialog()
            .message(message)
            .parent(&window)
            .title("GTA VIsta")
            .blocking_show();
    }
    Ok(Some(pkg))
}

#[tauri::command]
pub async fn local_release(
    window: WebviewWindow,
    app: AppState<'_>,
    key: String,
    version: String,
    asset: Asset,
    identity: Option<aviary_core::model::ReleaseIdentity>,
) -> Res<Option<PackageInfo>> {
    let app = app.inner().clone();
    blocking(move || {
        import(
            window,
            &app,
            Target::Mod {
                key,
                asset,
                identity,
            },
            &version,
        )
    })
    .await
}

#[tauri::command]
pub async fn local_framework(
    window: WebviewWindow,
    app: AppState<'_>,
    install_id: String,
    id: String,
    version: String,
) -> Res<Option<PackageInfo>> {
    let app = app.inner().clone();
    blocking(move || import(window, &app, Target::Framework { install_id, id }, &version)).await
}

#[tauri::command]
pub async fn local_project_zip(
    window: WebviewWindow,
    app: AppState<'_>,
    key: String,
) -> Res<Option<PackageInfo>> {
    let app = app.inner().clone();
    blocking(move || {
        let Some(path) = window
            .dialog()
            .file()
            .set_parent(&window)
            .add_filter("ZIP", &["zip"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = path.into_path().map_err(|e| UiError::from(e.to_string()))?;
        let catalog = catalog_for(&app);
        Ok(Some(
            lock(&app.session).import_project_zip(&catalog, &key, &path)?,
        ))
    })
    .await
}
