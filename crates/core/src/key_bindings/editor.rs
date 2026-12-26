//! Reconstruct write authority from a fresh scan. Never serialize a caller-supplied document.
use super::workspace::{Change, Store, action_version, home, invalid, now, problem, regular};
use super::*;
use crate::crypto::sha256_bytes;
use std::{io::Write, ops::Range};

#[derive(Clone, Serialize)]
pub struct Capability {
    pub path: String,
    pub key: String,
    pub modifiers: bool,
    pub unavailable: Vec<keyboard::KeyId>,
    pub reset: Option<String>,
}
#[derive(Serialize)]
pub struct Proposal {
    pub token: String,
    pub path: String,
    pub before: String,
    pub after: String,
    pub from: String,
    pub to: String,
    pub conflicts: Vec<String>,
    pub shared: Vec<String>,
    pub differences: Vec<String>,
    pub version_warning: bool,
}
pub(super) struct Intent {
    pub key: String,
    pub kind: String,
    pub backup: Option<String>,
    pub commit: Option<String>,
}
struct Setting {
    span: Range<usize>,
    schema: String,
    selector: String,
    key: String,
    modifiers: bool,
}
fn unique_json<'a>(raw: &'a str, parts: &[&str]) -> Option<&'a str> {
    if parts.is_empty() {
        return Some(raw);
    }
    let mut rest = raw.trim_start().strip_prefix('{')?.trim_start();
    let mut found = None;
    let mut names = BTreeSet::new();
    while !rest.starts_with('}') {
        let mut iter = serde_json::Deserializer::from_str(rest).into_iter::<String>();
        let key = iter.next()?.ok()?;
        if !names.insert(key.to_lowercase()) || key.contains('.') {
            return None;
        }
        rest = rest[iter.byte_offset()..]
            .trim_start()
            .strip_prefix(':')?
            .trim_start();
        let mut value = serde_json::Deserializer::from_str(rest).into_iter::<serde_json::Value>();
        value.next()?.ok()?;
        let (v, tail) = rest.split_at(value.byte_offset());
        if parts[0] == key {
            found = unique_json(v, &parts[1..])
        }
        rest = tail.trim_start();
        if let Some(t) = rest.strip_prefix(',') {
            rest = t.trim_start()
        }
    }
    found
}
fn ini<'a>(raw: &'a str, field: &str) -> Option<&'a str> {
    let mut section = String::new();
    let mut sections = BTreeSet::new();
    let mut result = None;
    for line in raw.lines() {
        let line = line.split([';', '#']).next()?.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            section = line
                .strip_prefix('[')?
                .strip_suffix(']')?
                .trim()
                .to_lowercase();
            if !sections.insert(section.clone()) {
                return None;
            }
            continue;
        }
        let (name, val) = line.split_once(['=', ':'])?;
        let name = name.trim().to_ascii_lowercase();
        let full = if section.is_empty() {
            name.clone()
        } else {
            format!("{section}.{name}")
        };
        if section == field.rsplit_once('.').map_or("", |(s, _)| s)
            && matches!(
                name.as_str(),
                "ctrl" | "control" | "alt" | "shift" | "modifiers"
            )
        {
            return None;
        }
        if full == field {
            if result.is_some() || name.contains('.') {
                return None;
            }
            result = Some(val.trim())
        }
    }
    result
}
fn locate(bytes: &[u8], a: &Action, e: &Evidence, expected: Option<&str>) -> Option<Setting> {
    let full = std::str::from_utf8(bytes).ok()?;
    let raw = full.trim_start_matches('\u{feff}');
    let name = e.path.rsplit('/').next()?.to_lowercase();
    let ext = name.rsplit_once('.')?.1;
    let mut selector = e.selector.clone();
    let (value, schema) = match ext {
        "json" => {
            let v: serde_json::Value = serde_json::from_str(raw).ok()?;
            let ver = v.get("version").map(|x| x.to_string()).unwrap_or_default();
            let token = match (a.name.as_str(), name.as_str()) {
                ("viseMenu", "vise-menu-settings.json")
                    if a.provider.eq_ignore_ascii_case("vise-menu.asi")
                        && (ver.is_empty() || ver == "1")
                        && v.pointer("/ui/toggle_vk")?.is_u64() =>
                {
                    unique_json(raw, &["ui", "toggle_vk"])?
                }
                ("hudMenu", "status-hud-settings.json" | "status-hud.json")
                    if a.provider.eq_ignore_ascii_case("status-hud.luau")
                        && (ver.is_empty() || ver == "1") =>
                {
                    if v.get("menu_key")?.is_object() {
                        selector = "menu_key.key".into()
                    }
                    unique_json(raw, &selector.split('.').collect::<Vec<_>>())?
                }
                _ => return None,
            };
            (token, format!("json/{selector}/{ver}"))
        }
        "ini" | "cfg" => (ini(raw, &selector)?, format!("{ext}/{selector}")),
        _ => return None,
    };
    let value = if value.starts_with(['"', '\'']) {
        let ch = value.chars().next()?;
        value.strip_prefix(ch)?.strip_suffix(ch)?
    } else {
        value
    };
    let (_, key) = parse::setting_chord(&selector, value)?;
    let expected = if let Some(value) = expected {
        chord(value)?.1
    } else {
        parse::setting_chord(&selector, &e.value)?.1
    };
    if key != expected {
        return None;
    }
    let start = value.as_ptr() as usize - full.as_ptr() as usize;
    let modifiers = ext != "json" && value.contains('+');
    Some(Setting {
        span: start..start + value.len(),
        schema,
        selector,
        key,
        modifiers,
    })
}
fn encode(old: &str, new: &str, setting: &Setting) -> Option<String> {
    let (id, chord) = chord(new)?;
    if !setting.modifiers && chord.contains('+') {
        return None;
    }
    let (prefix, key) = old
        .rsplit_once('+')
        .map(|(a, b)| (Some(a), b.trim()))
        .unwrap_or((None, old));
    let upper = key.to_ascii_uppercase();
    let label = keyboard::label(id)?;
    let value = if upper.starts_with("0X") {
        let vk = keyboard::vk(id)?;
        if key.chars().any(|c| c.is_ascii_uppercase()) {
            format!("{}{:02X}", &key[..2], vk)
        } else {
            format!("{}{:02x}", &key[..2], vk)
        }
    } else if upper.starts_with("VK_") {
        let symbolic = keyboard::vk_label(id)?;
        if key == upper {
            symbolic
        } else {
            symbolic.to_ascii_lowercase()
        }
    } else if key.parse::<u8>().is_ok()
        && (key.len() > 1 || parse::setting_chord(&setting.selector, key) != super::chord(key))
    {
        keyboard::vk(id)?.to_string()
    } else if label.starts_with('F') && key.starts_with('f') {
        label.to_ascii_lowercase()
    } else {
        label.into_owned()
    };
    let value = if let Some((mods, _)) = chord.rsplit_once('+') {
        if prefix.is_some() && super::chord(old)?.1.rsplit_once('+')?.0 == mods {
            format!("{}{value}", old.strip_suffix(key)?)
        } else {
            format!("{mods}+{value}")
        }
    } else {
        value
    };
    (parse::setting_chord(&setting.selector, &value)?.1 == chord).then_some(value)
}
pub(super) fn resolve(c: &Context, token: &str) -> Result<PathBuf> {
    let (root, rel) = token.split_once('/').ok_or_else(stale)?;
    crate::paths::check_relative(rel).map_err(|_| stale())?;
    let p = c
        .roots
        .iter()
        .find(|(_, t, _)| t == root)
        .ok_or_else(stale)?
        .0
        .join(rel);
    if directory(p.parent().ok_or_else(stale)?) != Ok(true)
        || c.excluded.iter().any(|q| p.starts_with(q))
    {
        return Err(stale());
    }
    Ok(p)
}
fn current(p: &Path) -> Result<Vec<u8>> {
    regular(p, FILE)?.ok_or_else(stale)
}
fn setting(a: &Action) -> Option<&Evidence> {
    let mut settings = a.evidence.iter().filter(|e| e.source == "setting");
    let e = settings.next()?;
    if settings.next().is_some() {
        return None;
    }
    Some(e)
}
pub(super) fn capability(c: &Context, a: &Action) -> Option<Capability> {
    if a.confidence != "configured" || !c.owners.values().any(|o| o.path == a.owner_path) {
        return None;
    }
    let e = setting(a)?;
    let p = resolve(c, &e.path).ok()?;
    let bytes = current(&p).ok()?;
    let owner = c.owners.values().find(|o| o.path == a.owner_path)?;
    let hash = sha256_bytes(&bytes);
    let proof = if e.reason == "override" {
        digest((&e.path, &hash))
    } else {
        digest((&owner.path, &owner.hash, &e.path, &hash, &e.selector))
    };
    if !a.proof.contains(&proof) {
        return None;
    }
    let v = locate(&bytes, a, e, None)?;
    if a.chord != v.key {
        return None;
    }
    let token = std::str::from_utf8(&bytes[v.span.clone()]).ok()?;
    let unavailable = (1..=24)
        .chain(256..=512)
        .filter(|id| keyboard::label(*id).is_some_and(|name| encode(token, &name, &v).is_none()))
        .collect();
    let reset = a
        .default
        .as_ref()
        .and_then(|x| chord(x))
        .map(|(_, label)| label)
        .filter(|label| encode(token, label, &v).is_some());
    Some(Capability {
        path: e.path.clone(),
        key: v.key,
        modifiers: v.modifiers,
        unavailable,
        reset,
    })
}
fn guard(s: &Session, c: &Context, a: &Action, p: &Path) -> Result<Vec<String>> {
    c.validate(s, &c.id)?;
    let builds = s.builds_offline();
    let t = crate::frameworks::target(s, &builds, &c.id)?;
    s.engine.guard(t)?;
    crate::ownership::Protected::read()?.check(p)?;
    let state = s.engine.state(t)?;
    if state.safe_mode.is_some() {
        return Err(problem("Leave Safe Mode before changing settings."));
    }
    let pk = crate::ownership::path_key(p)?;
    let mut shared = BTreeSet::new();
    for i in &s.config.installs {
        if i.id == c.id {
            continue;
        }
        let Some(b) = builds.iter().find(|b| b.id == i.build_id) else {
            continue;
        };
        let roots = i.roots(b);
        for root in [roots.exe, roots.mods] {
            if pk.starts_with(crate::ownership::path_key(&root)?) {
                return Err(problem(&format!(
                    "Shared configuration · {}. Use the mod's controls.",
                    i.label
                )));
            }
        }
    }
    let token = setting(a).ok_or_else(stale)?.path.clone();
    let mut aliases = vec![token];
    for (root, prefix) in [(&t.roots().exe, "{exe}"), (&t.roots().mods, "{mods}")] {
        if let Ok(rel) = p.strip_prefix(root) {
            aliases.push(format!("{prefix}/{}", lower(rel)))
        }
    }
    for record in crate::installation::previous(s, &c.id)? {
        if record.files.iter().any(|f| {
            aliases.iter().any(|n| n.eq_ignore_ascii_case(&f.path))
                && (f.shared || record.project != a.project)
        }) {
            shared.insert(record.name);
        }
    }
    for m in state.mods.values() {
        for f in &m.files {
            if crate::ownership::path_key(&f.path.resolve(&t.roots()))? == pk {
                if !m.keep_on_update.contains(&f.path) {
                    return Err(problem(
                        "This managed file must be changed through its provider.",
                    ));
                }
                shared.insert(m.name.clone());
            }
        }
    }
    if let Some(project) = &a.project {
        crate::applications::binding_owners(s, Some(project))?;
    }
    if p.symlink_metadata()
        .map_err(|_| stale())?
        .permissions()
        .readonly()
    {
        return Err(problem("Configuration is read-only."));
    }
    Ok(shared.into_iter().collect())
}
fn finish(data: &mut Store, change: Change) {
    data.pending = None;
    data.preferred.insert(change.stable.clone(), change.clone());
    data.history.push(change.clone());
    data.backups.push(change);
}
pub(super) fn recover(_s: &Session, c: &Context, data: &mut Store) -> Result<()> {
    let Some(change) = data.pending.clone() else {
        return Ok(());
    };
    let path = resolve(c, &change.path)?;
    let actual = sha256_bytes(&current(&path)?);
    if actual == change.result {
        finish(data, change)
    } else if actual == change.hash {
        data.pending = None
    } else {
        return Err(problem(
            "Another program changed this setting during recovery. Review the backup.",
        ));
    }
    Ok(())
}
fn store_backup(s: &Session, c: &Context, id: &str, bytes: &[u8]) -> Result<PathBuf> {
    let p = backup_dir(s, &c.id)?.join(format!("{id}.bak"));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&p)
        .map_err(|_| invalid())?;
    f.write_all(bytes)
        .and_then(|_| f.sync_all())
        .map_err(|_| invalid())?;
    drop(f);
    if current(&p)? != bytes {
        return Err(invalid());
    }
    Ok(p)
}
// ReplaceFile merges the original ACL and file metadata. Never retry with a
// plain rename on failure, which could silently change access controls.
#[cfg(windows)]
#[allow(unsafe_code)]
fn publish(file: tempfile::NamedTempFile, path: &Path) -> std::io::Result<()> {
    use std::os::windows::{ffi::OsStrExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle, ReplaceFileW,
    };
    let target = fs::File::open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: target owns a valid handle for this synchronous call and info is writable.
    if unsafe { GetFileInformationByHandle(target.as_raw_handle(), &mut info) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    if info.nNumberOfLinks != 1 {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    drop(target);
    let tmp = file.into_temp_path();
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let dest = wide(path);
    let src = wide(&tmp);
    // SAFETY: paths are OS-validated, NUL-terminated and live through the call.
    // The backup and reserved pointers are optional. VIsta already verified its own backup.
    if unsafe {
        ReplaceFileW(
            dest.as_ptr(),
            src.as_ptr(),
            std::ptr::null(),
            0,
            std::ptr::null(),
            std::ptr::null(),
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}
#[cfg(not(windows))]
fn publish(file: tempfile::NamedTempFile, path: &Path) -> std::io::Result<()> {
    file.persist(path).map(|_| ()).map_err(|e| e.error)
}
fn replace(path: &Path, before: &[u8], after: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or_else(stale)?;
    let mut f = tempfile::Builder::new()
        .prefix(".vista-")
        .tempfile_in(dir)
        .map_err(|_| invalid())?;
    let perms = path.symlink_metadata().map_err(|_| stale())?.permissions();
    f.as_file().set_permissions(perms).map_err(|_| invalid())?;
    f.write_all(after)
        .and_then(|_| f.as_file().sync_all())
        .map_err(|_| invalid())?;
    if current(path)? != before {
        return Err(stale());
    }
    publish(f, path).map_err(|_| {
        problem("Cannot replace the file. Close the mod and check folder permissions.")
    })?;
    if current(path)? != after {
        return Err(stale());
    }
    Ok(())
}

fn changed_lines(old: &[u8], new: &[u8]) -> Vec<String> {
    let a = String::from_utf8_lossy(old);
    let b = String::from_utf8_lossy(new);
    let mut a = a.lines();
    let mut b = b.lines();
    let mut result = vec![];
    for n in 1.. {
        let (x, y) = (a.next(), b.next());
        if x.is_none() && y.is_none() {
            break;
        }
        if x != y {
            let fmt = |v: Option<&str>| {
                crate::paths::redact(v.unwrap_or("—"))
                    .chars()
                    .take(140)
                    .collect::<String>()
            };
            result.push(format!("{n}  {} → {}", fmt(x), fmt(y)));
            if result.len() == 100 {
                result.push("…".into());
                break;
            }
        }
    }
    result
}

pub(super) fn execute(
    s: &Session,
    c: &Context,
    r: &Report,
    a: &Action,
    i: Intent,
) -> Result<Option<Proposal>> {
    if !r.complete
        || !matches!(
            i.kind.as_str(),
            "save" | "undo" | "restore" | "default" | "reapply" | "recover"
        )
    {
        return Err(stale());
    }
    let cap = a.edit.as_ref().ok_or_else(stale)?;
    let e = setting(a).ok_or_else(stale)?;
    let path = resolve(c, &cap.path)?;
    let shared = guard(s, c, a, &path)?;
    let before = current(&path)?;
    let old = locate(&before, a, e, None).ok_or_else(stale)?;
    if old.key != cap.key {
        return Err(stale());
    }
    let mut data = r.workspace.data.clone();
    let mut version_warning = false;
    let mut differences = vec![];
    let mut after;
    if i.kind == "recover" {
        let record = data
            .backups
            .iter()
            .find(|b| {
                Some(&b.id) == i.backup.as_ref() && b.path == cap.path && b.stable == a.stable
            })
            .ok_or_else(stale)?;
        after = current(&backup_dir(s, &c.id)?.join(format!("{}.bak", record.id)))?;
        if sha256_bytes(&after) != record.hash || record.schema != old.schema {
            return Err(problem("Incompatible or damaged backup."));
        }
        version_warning = record.version != action_version(a) || record.version.is_none();
        differences = changed_lines(&before, &after);
    } else {
        if i.kind == "default" && cap.reset.as_deref() != Some(i.key.as_str()) {
            return Err(stale());
        }
        let token = std::str::from_utf8(&before[old.span.clone()]).map_err(|_| invalid())?;
        let value = encode(token, &i.key, &old).ok_or_else(stale)?;
        after = before.clone();
        after.splice(old.span.clone(), value.bytes());
    }
    if before == after || after.len() as u64 > FILE {
        return Err(problem("Choose a different key or configuration."));
    }
    let expected = if i.kind == "recover" {
        &data
            .backups
            .iter()
            .find(|b| Some(&b.id) == i.backup.as_ref())
            .ok_or_else(stale)?
            .before
    } else {
        &i.key
    };
    let new = locate(&after, a, e, Some(expected))
        .filter(|v| v.schema == old.schema)
        .ok_or_else(stale)?;
    let name = cap
        .path
        .rsplit('/')
        .next()
        .ok_or_else(stale)?
        .to_ascii_lowercase();
    let parsed = parse::parse(
        &name,
        name.rsplit_once('.').ok_or_else(stale)?.1,
        std::str::from_utf8(&after)
            .map_err(|_| invalid())?
            .trim_start_matches('\u{feff}'),
    )
    .map_err(|_| invalid())?;
    if !parsed.facts.iter().any(|f| {
        f.selector == e.selector
            && parse::setting_chord(&f.selector, &f.value).is_some_and(|v| v.1 == new.key)
    }) && !parsed
        .saved
        .as_deref()
        .and_then(chord)
        .is_some_and(|v| v.1 == new.key)
    {
        return Err(stale());
    }
    let mut simulation = r.clone();
    let row = simulation
        .actions
        .iter_mut()
        .find(|x| x.id == a.id)
        .ok_or_else(stale)?;
    row.key = chord(&new.key).ok_or_else(stale)?.0;
    row.chord = new.key.clone();
    row.active = true;
    row.alternate = None;
    simulation.groups.clear();
    review::classify(&mut simulation, &c.root_hash);
    let conflicts = simulation
        .groups
        .iter()
        .filter(|g| g.participants.contains(&a.id))
        .flat_map(|g| {
            simulation
                .actions
                .iter()
                .filter(|x| x.id != a.id && g.participants.contains(&x.id))
                .map(|x| format!("{} · {} · {} · {}", g.kind, x.provider, x.name, x.chord))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let hash = sha256_bytes(&before);
    let result = sha256_bytes(&after);
    let token = digest((
        &r.workspace.stamp,
        &a.stable,
        &hash,
        &result,
        &shared,
        &conflicts,
        &i.kind,
        &i.backup,
    ));
    if i.commit.is_none() {
        return Ok(Some(Proposal {
            token,
            path: cap.path.clone(),
            before: old.key,
            after: new.key,
            from: String::from_utf8_lossy(&before[old.span]).into(),
            to: String::from_utf8_lossy(&after[new.span]).into(),
            conflicts,
            shared,
            differences,
            version_warning,
        }));
    }
    if i.commit.as_ref() != Some(&token) {
        return Err(stale());
    }
    let dir = home(s, &c.id)?;
    let date = now();
    let id = digest((&token, &date));
    store_backup(s, c, &id, &before)?;
    let change = Change {
        id,
        stable: a.stable.clone(),
        path: cap.path.clone(),
        label: a.provider.clone(),
        name: a.name.clone(),
        version: action_version(a),
        date,
        before: old.key,
        after: new.key,
        hash,
        result,
        schema: old.schema,
        kind: i.kind,
    };
    data.pending = Some(change.clone());
    data.save(&dir)?;
    if guard(s, c, a, &path)? != shared {
        return Err(stale());
    }
    replace(&path, &before, &after)?;
    finish(&mut data, change);
    let mut recent = 0;
    let mut expired = vec![];
    let first = data
        .backups
        .iter()
        .find(|b| b.path == cap.path)
        .map(|b| b.id.clone());
    for b in data.backups.iter().rev().filter(|b| b.path == cap.path) {
        recent += 1;
        if recent > 20 && Some(&b.id) != first.as_ref() {
            expired.push(b.id.clone())
        }
    }
    data.backups.retain(|b| !expired.contains(&b.id));
    data.save(&dir)?;
    for id in expired {
        let path = backup_dir(s, &c.id)?.join(format!("{id}.bak"));
        if path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && !linked(&m))
        {
            let _ = fs::remove_file(path);
        }
    }
    Ok(None)
}
