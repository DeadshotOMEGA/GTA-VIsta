use super::*;
use crate::{
    Error,
    config::{Install, write_json_atomic},
};
use serde::Deserialize;
use std::io::ErrorKind;

pub(super) fn separate(a: &Action, b: &Action) -> bool {
    // EatMe explicitly branches on Shift inside one key press handler.
    if a.owner_path == b.owner_path
        && a.provider.eq_ignore_ascii_case("eatme.luau")
        && matches!(
            (a.name.as_str(), b.name.as_str()),
            ("eatNext", "throwMeal") | ("throwMeal", "eatNext")
        )
        && (a.chord.strip_prefix("Shift+") == Some(&b.chord)
            || b.chord.strip_prefix("Shift+") == Some(&a.chord))
    {
        return true;
    }
    if a.chord != b.chord && a.chord.contains('+') && b.chord.contains('+') {
        return true;
    }
    matches!(
        (a.context, b.context),
        ("menu", "gameplay" | "driving" | "onFoot")
            | ("gameplay" | "driving" | "onFoot", "menu")
            | ("driving", "onFoot")
            | ("onFoot", "driving")
    )
}
pub(super) fn definite(a: &Action) -> bool {
    matches!(a.confidence, "configured" | "declared") && a.context != "unknown"
}
fn count(r: &mut Report) {
    r.unresolved = r
        .groups
        .iter()
        .filter(|g| !g.reviewed && g.kind != "contextual")
        .map(|g| g.key)
        .collect::<BTreeSet<_>>()
        .len();
}
// Connected components of the possible co-activation graph. Disjoint
// contexts/chords can have independent decisions on a single key.
pub(super) fn classify(r: &mut Report, roots: &str) {
    let mut disputed = vec![];
    for action in &r.actions {
        if let Some((key, chord)) = action.alternate.as_deref().and_then(super::chord)
            && key != action.key
        {
            let mut alternate = action.clone();
            alternate.chord = chord;
            alternate.key = key;
            alternate.confidence = "uncertain";
            disputed.push(alternate);
        }
    }
    let mut keys = BTreeMap::<_, Vec<_>>::new();
    for action in r.actions.iter().chain(&disputed).filter(|a| a.active) {
        keys.entry(action.key).or_default().push(action);
    }
    for (key, mut rest) in keys {
        if rest.len() < 2 {
            continue;
        }
        let mut isolated = vec![];
        while let Some(first) = rest.pop() {
            let mut members = vec![first];
            let mut i = 0;
            while i < members.len() {
                let a = members[i];
                rest.retain(|b| {
                    if separate(a, b) {
                        true
                    } else {
                        members.push(*b);
                        false
                    }
                });
                i += 1;
            }
            if members.len() == 1 {
                isolated.push(first);
                continue;
            }
            let mut kind = "possible";
            let mut reason = "uncertain";
            'outer: for (i, a) in members.iter().enumerate() {
                for b in &members[..i] {
                    if separate(a, b) {
                        continue;
                    }
                    if a.chord != b.chord {
                        reason = "modifier"
                    } else if definite(a) && definite(b) {
                        kind = "conflict";
                        reason = "matching";
                        break 'outer;
                    }
                }
            }
            r.groups.push(group(roots, members, kind, reason))
        }
        if !isolated.is_empty() {
            let members = r
                .actions
                .iter()
                .chain(&disputed)
                .filter(|a| a.active && a.key == key)
                .collect();
            r.groups
                .push(group(roots, members, "contextual", "separate"))
        }
    }
    count(r)
}
fn group(
    roots: &str,
    mut members: Vec<&Action>,
    kind: &'static str,
    reason: &'static str,
) -> Group {
    members.sort_by_key(|a| &a.id);
    let key = members[0].key;
    let facts: Vec<_> = members
        .iter()
        .map(|a| {
            (
                &a.id,
                &a.project,
                &a.chord,
                a.loader,
                &a.proof,
                a.confidence,
                &a.default,
                a.evidence
                    .iter()
                    .map(|e| e.version.as_deref())
                    .collect::<BTreeSet<_>>(),
            )
        })
        .collect();
    let id = digest((roots, kind, facts));
    Group {
        id,
        key,
        participants: members.iter().map(|a| a.id.clone()).collect(),
        kind,
        reason,
        reviewed: false,
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reviews {
    version: u8,
    groups: BTreeSet<String>,
}
fn storage() -> Error {
    Error::Invalid("keyBindings.storage".into())
}
fn records(s: &Session, r: &Report) -> Result<(PathBuf, Reviews)> {
    let i = s.install(None)?;
    if i.id != r.install_id || Install::id_for(&i.exe) != i.id {
        return Err(stale());
    }
    let dir = s.dirs.home.join("reviewed-key-bindings");
    if directory(&dir).is_err() {
        return Err(storage());
    }
    let path = dir.join(format!("{}.json", i.id));
    match path.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok((
            path,
            Reviews {
                version: 1,
                groups: BTreeSet::new(),
            },
        )),
        Ok(m) if m.is_file() && !linked(&m) && m.len() <= 1024 * 1024 => {
            let mut bytes = Vec::new();
            fs::File::open(&path)
                .and_then(|f| f.take(1024 * 1024 + 1).read_to_end(&mut bytes))
                .map_err(|_| storage())?;
            let data: Reviews = serde_json::from_slice(&bytes).map_err(|_| storage())?;
            if data.version != 1
                || data.groups.len() > 4096
                || data
                    .groups
                    .iter()
                    .any(|s| s.len() != 64 || !s.chars().all(|c| c.is_ascii_hexdigit()))
            {
                return Err(storage());
            }
            Ok((path, data))
        }
        _ => Err(storage()),
    }
}
fn write(path: &Path, data: &Reviews) -> Result<()> {
    if data.groups.len() > 4096
        || !matches!(path.with_extension("tmp").symlink_metadata(),Err(e)if e.kind()==ErrorKind::NotFound)
    {
        return Err(storage());
    }
    write_json_atomic(path, data).map_err(|_| storage())
}
fn mark(r: &mut Report, data: &Reviews) {
    for g in &mut r.groups {
        g.reviewed = g.kind != "contextual" && data.groups.contains(&g.id)
    }
    count(r)
}
pub fn apply_reviews(s: &Session, r: &mut Report, idle: bool) -> Result<()> {
    crate::locations::require(s, &r.install_id, &r.fingerprint)?;
    let Ok((path, mut data)) = records(s, r) else {
        r.warnings.insert("storage", 1);
        return Ok(());
    };
    mark(r, &data);
    if r.complete && idle {
        let n = data.groups.len();
        data.groups.retain(|k| r.groups.iter().any(|g| &g.id == k));
        if data.groups.len() != n && write(&path, &data).is_err() {
            r.warnings.insert("storage", 1);
        }
    }
    Ok(())
}
/// The caller holds the session and idle tracker locks through this write.
pub fn decide(s: &Session, r: &mut Report, group_id: &str, decision: &str) -> Result<()> {
    crate::locations::require(s, &r.install_id, &r.fingerprint)?;
    if !r.complete
        || !r
            .groups
            .iter()
            .any(|g| g.id == group_id && g.kind != "contextual")
    {
        return Err(stale());
    }
    let (path, mut data) = records(s, r)?;
    match decision {
        "keep" if data.groups.insert(group_id.into()) => (),
        "reopen" if data.groups.remove(group_id) => (),
        _ => return Err(stale()),
    }
    write(&path, &data)?;
    mark(r, &data);
    Ok(())
}
