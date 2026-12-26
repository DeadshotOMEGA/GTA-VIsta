//! Conflict decisions belong to a game, the exact pair of files and the loader settings.
//! Only an explicit action may write a review or invoke the existing single-file transaction.
use super::*;

#[derive(Debug, Serialize)]
pub struct PluginConflict {
    pub id: String,
    pub kind: &'static str,
    pub a: String,
    pub b: String,
    pub reviewed: bool,
    pub disable: Option<String>,
}

fn review_path(session: &Session, id: &str) -> Result<PathBuf> {
    let install = session.install(None)?;
    if install.id != id || Install::id_for(&install.exe) != id {
        return Err(Error::Invalid(
            "The selected game changed. Rescan the files.".into(),
        ));
    }
    let dir = session.dirs.home.join("reviewed-conflicts");
    if directory(&dir).is_err() {
        return Err(Error::Invalid(
            "Cannot verify the reviewed conflicts folder.".into(),
        ));
    }
    Ok(dir.join(format!("{id}.json")))
}

fn reviewed(session: &Session, id: &str) -> Result<BTreeSet<String>> {
    let path = review_path(session, id)?;
    if path
        .symlink_metadata()
        .is_err_and(|e| e.kind() == ErrorKind::NotFound)
    {
        return Ok(Default::default());
    }
    if plain(&path, false)
        && path.metadata().is_ok_and(|m| m.len() <= 1024 * 1024)
        && let Ok(bytes) = fs::read(&path)
        && let Ok(tokens) = serde_json::from_slice(&bytes)
    {
        Ok(tokens)
    } else {
        Err(Error::Invalid(
            "Cannot read reviewed conflicts. Preserve the local record and check its permissions."
                .into(),
        ))
    }
}

fn token(f: &InventoryFile) -> (&Path, &str, &str, Option<&str>, &str) {
    (
        &f.location,
        &f.path,
        f.loader,
        f.sha256.as_deref(),
        &f.stamp,
    )
}

// A filename alone never establishes that two plugins use interchangeable loaders.
// The VISE compatibility case needs both installed hosts, verified bridge files and
// one of the reviewed ViceHook-only projects with a known VISE destination.
fn vicehook_preference(
    s: &Session,
    t: Target,
    inventory: &Inventory,
    file: &InventoryFile,
) -> bool {
    let project = match file.name.to_ascii_lowercase().as_str() {
        "gloves.asi" => "glove-compartment",
        "stashbag.asi" => "too-much-baggage",
        _ => return false,
    };
    let manifest = frameworks::evidence::Manifest::read(&t.roots().exe);
    if !manifest.bridge
        || !["{exe}/vise_core.dll", "{exe}/ViceHook.dll"]
            .iter()
            .all(|path| {
                inventory.files.iter().any(|f| {
                    f.enabled
                        && f.path.eq_ignore_ascii_case(path)
                        && manifest.matches(&f.path, f.sha256.as_deref()) == Some(true)
                })
            })
    {
        return false;
    }
    let Ok((rules, _)) = crate::framework_rules::load(&s.dirs) else {
        return false;
    };
    rules.mods.iter().any(|r| {
        r.id == project
            && r.files.iter().any(|n| n.eq_ignore_ascii_case(&file.name))
            && r.requires
                .iter()
                .any(|need| !need.optional && need.any_of == ["vicehook"])
            && manifest
                .build
                .as_ref()
                .is_some_and(|build| r.builds.contains(build))
    }) && frameworks::staged_interfaces(&file.location)
        .iter()
        .all(|&hint| hint == "vicehook")
}

fn recommendation(
    s: &Session,
    t: Target,
    inventory: &Inventory,
    a: &InventoryFile,
    b: &InventoryFile,
) -> Option<String> {
    if !inventory.warnings.is_empty() || t.build.id != "vodka" || !inventory.roots.vise {
        return None;
    }
    let (vise, other) = if a.loader == "vise" { (a, b) } else { (b, a) };
    if vise.loader != "vise"
        || !vise
            .path
            .eq_ignore_ascii_case(&format!("{{exe}}/plugins/{}", vise.name))
    {
        return None;
    }
    if other.loader == "shvi"
        && inventory.roots.shvi
        && vise.toggle
        && vise.name.eq_ignore_ascii_case("auto_tracker.asi")
        && other
            .path
            .to_ascii_lowercase()
            .ends_with("/shvi/plugins/auto_tracker.asi")
    {
        return Some(vise.path.clone());
    }
    if other.loader == "vicehook"
        && inventory.roots.vicehook
        && other.toggle
        && other
            .path
            .eq_ignore_ascii_case(&format!("{{mods}}/{}", other.name))
        && vicehook_preference(s, t, inventory, vise)
    {
        return Some(other.path.clone());
    }
    None
}

pub(super) fn detect(inventory: &mut Inventory, s: &Session, t: Target) {
    let decisions = reviewed(s, &t.install.id).unwrap_or_else(|_| {
        inventory.gap("reviewed-conflicts");
        BTreeSet::new()
    });
    let settings = sha256_bytes(
        format!(
            "{}/{}/{:?}/{:?}",
            t.install.id,
            t.build.id,
            inventory.roots,
            inventory
                .files
                .iter()
                .filter(|f| matches!(f.role, "runtime" | "framework") && f.enabled)
                .map(token)
                .collect::<Vec<_>>()
        )
        .as_bytes(),
    );
    // Index once by digest and once by folded name. Limit review growth even for an
    // artificial directory containing many thousands of identical files.
    let mut by_name: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    let mut by_hash: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    let mut pairs = Vec::new();
    for (i, file) in inventory.files.iter().enumerate() {
        if !file.eligible || !matches!(file.role, "plugin" | "script") {
            continue;
        }
        let Some(hash) = file.sha256.as_ref() else {
            continue;
        };
        let lower = file.name.to_ascii_lowercase();
        let names = by_name.entry(lower).or_default();
        let hashes = by_hash.entry((file.role, hash)).or_default();
        for &other in names.iter().chain(
            hashes
                .iter()
                .filter(|&&j| !inventory.files[j].name.eq_ignore_ascii_case(&file.name)),
        ) {
            if inventory.conflicts.len() >= 1024 {
                inventory.gap("Comparison limit");
                return;
            }
            let first = &inventory.files[other];
            let kind = if first.sha256 != file.sha256 {
                "version"
            } else if first.name.eq_ignore_ascii_case(&file.name) {
                "duplicate"
            } else {
                "renamed"
            };
            let id =
                sha256_bytes(format!("{settings}/{:?}/{:?}", token(first), token(file)).as_bytes());
            if kind == "duplicate" && !decisions.contains(&id) {
                pairs.push((inventory.conflicts.len(), other, i));
            }
            inventory.conflicts.push(PluginConflict {
                reviewed: decisions.contains(&id),
                id,
                kind,
                a: first.path.clone(),
                b: file.path.clone(),
                disable: None,
            });
        }
        names.push(i);
        hashes.push(i);
    }
    // Wait until all candidates have been seen. A third alias, a version mismatch,
    // or an incomplete scan must invalidate automatic preferences in either order.
    for (i, first, second) in pairs {
        let (a, b) = (&inventory.files[first], &inventory.files[second]);
        if by_name
            .get(&a.name.to_ascii_lowercase())
            .is_some_and(|files| files.len() == 2)
            && let Some(hash) = &a.sha256
            && by_hash
                .get(&(a.role, hash))
                .is_some_and(|files| files.len() == 2)
        {
            inventory.conflicts[i].disable = recommendation(s, t, inventory, a, b);
        }
    }
}

// Commit only a completed desktop rescan. Observation and tracked snapshots stay read-only.
pub fn expire_absent(s: &Session, id: &str, inventory: &Inventory) -> Result<()> {
    if !inventory.warnings.is_empty() {
        return Ok(());
    }
    let mut saved = reviewed(s, id)?;
    let before = saved.len();
    saved.retain(|key| inventory.conflicts.iter().any(|f| &f.id == key));
    if before != saved.len() {
        let path = review_path(s, id)?;
        if !matches!(path.with_extension("tmp").symlink_metadata(),Err(e) if e.kind()==ErrorKind::NotFound)
        {
            return Err(Error::Conflict("Review file busy.".into()));
        }
        write_json_atomic(&path, &saved)?;
    }
    Ok(())
}

/// No caller-selected paths or digests enter the file transaction. Regenerate the decision from
/// the current runner, settings, physical files and content after any journal recovery.
pub fn review_duplicate(s: &Session, install_id: &str, id: &str, action: &str) -> Result<()> {
    let builds = s.builds_offline();
    let t = frameworks::target(s, &builds, install_id)?;
    let path = review_path(s, install_id)?;
    if action == "disable" {
        s.engine.guard(t)?;
        crate::tx::recover(&s.dirs, install_id)?;
    }
    let state = s.engine.state(t)?;
    let inventory = observe(s, t, &state)?;
    let changed = || {
        Error::Conflict(
            "Files or loader settings changed. Rescan and review both copies again.".into(),
        )
    };
    let finding = inventory
        .conflicts
        .iter()
        .find(|c| c.id == id)
        .ok_or_else(changed)?;
    match action {
        "keep" | "reopen" => {
            let mut saved = reviewed(s, install_id)?;
            if action == "keep" {
                saved.insert(id.into());
            } else {
                saved.remove(id);
            }
            if saved.len() > 8192 {
                return Err(Error::Other("Too many saved conflict reviews.".into()));
            }
            if !path
                .with_extension("tmp")
                .symlink_metadata()
                .is_err_and(|e| e.kind() == ErrorKind::NotFound)
            {
                return Err(Error::Other(
                    "Cannot safely write the conflict review. Check the temporary record.".into(),
                ));
            }
            write_json_atomic(&path, &saved)
        }
        "disable" if state.safe_mode.is_none() && !finding.reviewed => {
            let target = finding.disable.as_deref().ok_or_else(changed)?;
            let mut bytes = snapshot::MAX_TOTAL;
            for token in [&finding.a, &finding.b] {
                let f = inventory
                    .files
                    .iter()
                    .find(|f| &f.path == token)
                    .ok_or_else(changed)?;
                let meta = f.location.symlink_metadata().map_err(|_| changed())?;
                if snapshot::digest(&f.location, &meta, &mut bytes) != f.sha256 {
                    return Err(changed());
                }
            }
            s.engine.set_foreign_enabled(t, target, false)
        }
        _ => Err(changed()),
    }
}
