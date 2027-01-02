use super::*;
use crate::config::write_json_atomic;

const LIMIT: u64 = 1024 * 1024;

fn scope(ctx: &Context, token: &str) -> Option<String> {
    let (source, file) = token.split_once('/')?;
    if file.is_empty() || crate::paths::check_relative(file).is_err() {
        return None;
    }
    let root = if source == "{LootGoblin}" {
        if token != lootgoblin::SETTINGS_TOKEN {
            return None;
        }
        &ctx.lootgoblin.as_ref().ok()?.as_ref()?.root
    } else if source == "{lmb}" && ctx.lmb && file == "data/achievements/config.ini" {
        &ctx.roots
            .iter()
            .find(|(_, label, _)| label == "{runner}")?
            .0
    } else {
        &ctx.roots.iter().find(|(_, label, _)| label == source)?.0
    };
    Some(digest((source, root)))
}

fn load(ctx: &Context) -> Result<BTreeMap<String, String>> {
    let Some(path) = &ctx.ignore_path else {
        return Ok(BTreeMap::new());
    };
    workspace::regular(path, LIMIT)?
        .map(|bytes| serde_json::from_slice(&bytes).map_err(|_| workspace::invalid()))
        .unwrap_or_else(|| Ok(BTreeMap::new()))
}

pub(super) fn active(ctx: &Context) -> Result<BTreeSet<String>> {
    Ok(load(ctx)?
        .into_iter()
        .filter_map(|(token, saved_scope)| {
            (scope(ctx, &token).as_ref() == Some(&saved_scope)).then_some(token)
        })
        .collect())
}

/// Record a file choice from the current scan, without accepting arbitrary paths.
pub fn set_scan_ignore(
    s: &Session,
    ctx: &Context,
    report: &Report,
    token: &str,
    ignore: bool,
) -> Result<()> {
    ctx.validate(s, &report.install_id)?;
    if report.revision != ctx.revision || report.fingerprint != ctx.stamp {
        return Err(stale());
    }
    let (source, file) = token.split_once('/').ok_or_else(stale)?;
    let target_scope = scope(ctx, token).ok_or_else(stale)?;
    let path = workspace::home(s, &report.install_id)?.join("ignored-scan-files.json");
    let mut saved = load(ctx)?;
    if ignore {
        if !report.scan_issues.iter().any(|issue| {
            issue.scope == "file"
                && issue.source.as_deref() == Some(source)
                && issue.path.as_deref() == Some(file)
        }) {
            return Err(stale());
        }
        saved.insert(token.to_owned(), target_scope);
    } else if report.ignored_files.iter().any(|file| file == token) {
        saved.remove(token);
    } else {
        return Err(stale());
    }
    if serde_json::to_vec_pretty(&saved)
        .map_err(|_| workspace::invalid())?
        .len() as u64
        > LIMIT
    {
        return Err(workspace::invalid());
    }
    write_json_atomic(&path, &saved).map_err(|_| workspace::invalid())
}
