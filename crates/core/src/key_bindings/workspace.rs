//! Personal records live separately from overlap reviews and provider files.
use super::*;
use crate::{
    Error,
    config::{Install, write_json_atomic},
};
use serde::Deserialize;

pub(super) fn invalid() -> Error {
    Error::Invalid("keyBindings.storage".into())
}
pub(super) fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}
pub(super) fn problem(msg: &str) -> Error {
    Error::Conflict(msg.into())
}
pub(super) fn home(s: &Session, id: &str) -> Result<PathBuf> {
    if s.install(None)?.id != id || Install::id_for(&s.install(None)?.exe) != id {
        return Err(stale());
    }
    let dir = s.dirs.home.join("bindings").join(id);
    directory(&dir).map_err(|_| invalid())?;
    Ok(dir)
}
pub fn backup_dir(s: &Session, id: &str) -> Result<PathBuf> {
    let p = home(s, id)?.join("backups");
    directory(&p).map_err(|_| invalid())?;
    fs::create_dir_all(&p).map_err(|_| invalid())?;
    Ok(p)
}
pub(super) fn regular(p: &Path, limit: u64) -> Result<Option<Vec<u8>>> {
    directory(p.parent().ok_or_else(invalid)?).map_err(|_| invalid())?;
    match p.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Ok(m) if m.is_file() && !linked(&m) && m.len() <= limit => {
            let mut options = fs::OpenOptions::new();
            options.read(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                options.custom_flags(0x00200000);
            }
            let f = options.open(p).map_err(|_| invalid())?;
            if !f.metadata().is_ok_and(|v| v.is_file() && !linked(&v)) {
                return Err(invalid());
            }
            let mut b = vec![];
            f.take(limit + 1)
                .read_to_end(&mut b)
                .map_err(|_| invalid())?;
            if b.len() as u64 != m.len() {
                return Err(stale());
            }
            Ok(Some(b))
        }
        _ => Err(invalid()),
    }
}
pub(super) fn write(p: &Path, value: &impl Serialize) -> Result<()> {
    if directory(p.parent().ok_or_else(invalid)?).is_err()
        || !p
            .with_extension("tmp")
            .symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        || p.symlink_metadata()
            .is_ok_and(|m| linked(&m) || !m.is_file())
    {
        return Err(invalid());
    }
    write_json_atomic(p, value)
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Entry {
    pub id: String,
    pub owner: String,
    pub label: String,
    pub name: String,
    pub chord: String,
    pub context: String,
    pub notes: String,
    pub date: String,
    pub version: Option<String>,
    pub target: Option<String>,
    pub source: Option<handbook::Finding>,
    pub archived: bool,
    pub verify: bool,
    pub confirmation: Option<(String, String)>,
    #[serde(default)]
    pub proof: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Change {
    pub id: String,
    pub stable: String,
    pub path: String,
    pub label: String,
    pub name: String,
    pub version: Option<String>,
    pub date: String,
    pub before: String,
    pub after: String,
    pub hash: String,
    pub result: String,
    pub schema: String,
    pub kind: String,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Store {
    pub schema: u8,
    pub entries: Vec<Entry>,
    pub history: Vec<Change>,
    pub backups: Vec<Change>,
    pub preferred: BTreeMap<String, Change>,
    pub pending: Option<Change>,
}
impl Store {
    pub(super) fn load(dir: &Path) -> Result<Self> {
        let Some(b) = regular(&dir.join("records.json"), 16 * 1024 * 1024)? else {
            return Ok(Self {
                schema: 1,
                ..Self::default()
            });
        };
        let data: Self = serde_json::from_slice(&b).map_err(|_| invalid())?;
        data.validate()?;
        Ok(data)
    }
    fn validate(&self) -> Result<()> {
        if self.schema != 1
            || self.entries.len() > ACTIONS
            || self.entries.iter().any(|e| {
                chord(&e.chord).is_none()
                    || e.name.len() > 320
                    || !matches!(
                        e.context.as_str(),
                        "global" | "gameplay" | "menu" | "conditional" | "unknown"
                    )
            })
            || self
                .backups
                .iter()
                .chain(self.pending.iter())
                .any(|c| c.id.len() != 64 || !c.id.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(invalid());
        }
        Ok(())
    }
    pub(super) fn save(&self, dir: &Path) -> Result<()> {
        self.validate()?;
        if serde_json::to_vec_pretty(self)
            .map_err(|_| invalid())?
            .len()
            > 16 * 1024 * 1024
        {
            return Err(invalid());
        }
        write(&dir.join("records.json"), self)
    }
}
#[derive(Clone, Serialize, Default)]
pub struct Provider {
    pub id: String,
    pub label: String,
    pub version: Option<String>,
    pub project: Option<String>,
    pub active: bool,
    #[serde(skip)]
    proof: Option<String>,
}
#[derive(Clone, Serialize, Default)]
pub struct Desk {
    pub owners: Vec<Provider>,
    pub data: Store,
    pub stamp: String,
    pub missing: Vec<String>,
}
fn providers(s: &Session, c: &Context) -> Result<BTreeMap<String, Provider>> {
    let mut map: BTreeMap<String, Provider> = BTreeMap::new();
    for o in c.owners.values().chain([&c.runner]) {
        let id = o.project.clone().unwrap_or_else(|| o.path.clone());
        let p = map.entry(id.clone()).or_insert_with(|| Provider {
            id: id.clone(),
            label: o
                .project
                .as_ref()
                .and_then(|v| v.rsplit('/').next())
                .unwrap_or(&o.label)
                .to_string(),
            project: o.project.clone(),
            version: o.version.clone(),
            proof: if o.project.is_none() {
                o.file_digest.clone()
            } else {
                None
            },
            active: false,
        });
        p.active |= o.active;
        if p.version.is_none() {
            p.version = o.version.clone()
        }
    }
    let state = crate::state::InstallState::load(&s.dirs, &c.id)?;
    for m in state.mods.values() {
        map.entry(m.key.clone()).or_insert_with(|| Provider {
            id: m.key.clone(),
            label: m.name.clone(),
            project: Some(m.key.clone()),
            version: Some(m.version.clone()),
            active: m.enabled,
            proof: None,
        });
    }
    for (id, version) in crate::applications::binding_owners(s, None)? {
        map.entry(id.clone()).or_insert_with(|| Provider {
            label: id.rsplit('/').next().unwrap_or(&id).into(),
            id: id.clone(),
            project: Some(id),
            version,
            active: true,
            proof: None,
        });
    }
    Ok(map)
}
fn ctx_name(context: &str) -> &'static str {
    match context {
        "global" => "global",
        "gameplay" => "gameplay",
        "menu" => "menu",
        _ => "unknown",
    }
}
fn provider_files(c: &Context, owner: &str) -> Vec<String> {
    c.owners
        .iter()
        .filter(|(_, o)| o.project.as_deref().unwrap_or(&o.path) == owner)
        .filter_map(|(path, _)| {
            c.roots.iter().find_map(|(root, token, _)| {
                path.strip_prefix(&format!("{}/", lower(root)))
                    .map(|rel| format!("{token}/{rel}"))
            })
        })
        .take(128)
        .collect()
}
fn removed(c: &Context, e: &Entry) -> bool {
    !e.files.is_empty()
        && e.files.iter().all(|token| {
            let Ok(p) = editor::resolve(c, token) else {
                return false;
            };
            let absent = |p: &Path| {
                p.symlink_metadata()
                    .is_err_and(|err| err.kind() == std::io::ErrorKind::NotFound)
            };
            absent(&p)
                && absent(&PathBuf::from(format!("{}.off", p.display())))
                && absent(&PathBuf::from(format!("{}.disabled", p.display())))
        })
}
fn same_owner(a: &Action, owner: &str) -> bool {
    a.project
        .as_deref()
        .is_some_and(|v| v.eq_ignore_ascii_case(owner))
        || a.owner_path == owner
}
fn signature(a: &Action, e: &Entry) -> String {
    // Confirmation follows the local setting, not unrelated evidence merged later.
    let local = a
        .evidence
        .iter()
        .filter(|src| !matches!(src.source, "observed" | "documented"))
        .collect::<Vec<_>>();
    digest((
        &a.stable, local, &a.chord, &e.id, &e.chord, &e.context, &e.version, &e.proof,
    ))
}
fn merge(c: &Context, r: &mut Report, e: &Entry, p: Option<&Provider>) {
    let Some((key, label)) = chord(&e.chord) else {
        return;
    };
    let doc = e.source.as_ref();
    let source = if doc.is_some() {
        "documented"
    } else {
        "observed"
    };
    let ev = Evidence {
        path: doc
            .map(|d| d.url.clone())
            .unwrap_or_else(|| e.label.clone()),
        selector: doc
            .map(|d| d.heading.clone())
            .unwrap_or_else(|| e.date.clone()),
        source,
        reason: source,
        version: e.version.clone(),
        value: label.clone(),
    };
    let application_action = doc
        .filter(|_| e.target.is_none())
        .and_then(|_| c.lootgoblin.as_ref().ok()?.as_ref())
        .filter(|copy| copy.project.eq_ignore_ascii_case(&e.owner))
        .and_then(|_| lootgoblin::documented_action(&e.name));
    let active = !e.archived && p.map_or(e.owner.is_empty(), |p| p.active);
    let mut matches = r.actions.iter_mut().filter(|a| {
        same_owner(a, &e.owner)
            && e.target.as_ref().map_or_else(
                || {
                    a.name.eq_ignore_ascii_case(&e.name)
                        || (a.loader == "application"
                            && application_action == Some(a.name.as_str()))
                },
                |t| t == &a.stable,
            )
    });
    let candidate = matches.next();
    if let Some(a) = candidate.filter(|_| matches.next().is_none() && !e.archived) {
        a.records.push(e.id.clone());
        // Reopen a review when the underlying evidence changes, never for a note or cosmetic rename.
        let evidence_stamp = digest((&e.id, &e.chord, &e.context, &e.proof, &e.verify, &e.source));
        if doc.is_none() && a.chord != label {
            if matches!(a.confidence, "default" | "uncertain" | "documented") {
                a.default.get_or_insert(a.chord.clone());
                a.chord = label.clone();
                a.key = key;
                a.confidence = "observed";
                a.context = ctx_name(&e.context);
            } else {
                let sig = signature(a, e);
                match &e.confirmation {
                    Some((id, choice)) if id == &sig => {
                        if choice == &label {
                            a.chord = label.clone();
                            a.key = key;
                            a.confidence = "observed";
                        }
                    }
                    _ => {
                        a.issue = Some("discrepancy".into());
                        a.alternate = Some(label);
                    }
                }
            }
        }
        if e.verify && a.issue.is_none() {
            a.issue = Some("verify".into())
        }
        a.proof.insert(evidence_stamp);
        a.evidence.push(ev);
        return;
    }
    let stable = e.id.clone();
    let proof = digest((
        &e.owner, &e.chord, &e.context, &e.version, &e.proof, &e.verify,
    ));
    r.actions.push(Action {
        id: e.id.clone(),
        stable,
        records: vec![e.id.clone()],
        edit: None,
        alternate: None,
        issue: if e.archived && p.is_some() {
            Some("restore".into())
        } else if e.verify && !e.archived {
            Some("verify".into())
        } else {
            None
        },
        provider: p
            .map(|v| v.label.clone())
            .unwrap_or_else(|| e.label.clone()),
        project: p.and_then(|x| x.project.clone()),
        loader: "manual",
        system: false,
        name: e.name.clone(),
        key,
        chord: label,
        context: ctx_name(&e.context),
        // A linked native action may be disabled in LootGoblin. A saved
        // README default must not turn that action back into an active claim.
        active: active && application_action.is_none(),
        confidence: source,
        configurable: false,
        default: None,
        evidence: vec![ev],
        proof: BTreeSet::from([proof]),
        owner_path: e.owner.clone(),
    })
}
pub(super) fn action_version(a: &Action) -> Option<String> {
    a.evidence.iter().find_map(|e| e.version.clone())
}
fn newer(old: &Option<String>, current: &Option<String>) -> bool {
    let parse = |v: &String| semver::Version::parse(v.trim_start_matches('v')).ok();
    old.as_ref()
        .and_then(parse)
        .zip(current.as_ref().and_then(parse))
        .is_some_and(|(a, b)| b > a)
}
fn compose(s: &Session, c: &Context, r: &mut Report, idle: bool) -> Result<()> {
    let dir = home(s, &c.id)?;
    let mut data = Store::load(&dir)?;
    let owners = providers(s, c)?;
    let prior = digest(&data);
    if data.pending.is_some() {
        if !idle {
            return Err(invalid());
        }
        editor::recover(s, c, &mut data)?;
    }
    for a in &mut r.actions {
        a.edit = editor::capability(c, a);
    }
    for (id, choice) in &data.preferred {
        if let Some(a) = r
            .actions
            .iter_mut()
            .find(|a| &a.stable == id && a.confidence == "configured")
        {
            if a.chord != choice.after {
                a.issue = Some(
                    if newer(&choice.version, &action_version(a)) {
                        "update"
                    } else {
                        "external"
                    }
                    .into(),
                );
            }
        } else if r.complete {
            r.workspace.missing.push(id.clone())
        }
    }
    for e in &mut data.entries {
        if !e.owner.is_empty() && r.complete && idle {
            if let Some(p) = owners.get(&e.owner) {
                if !e.archived
                    && (p.version.is_some() && p.version != e.version
                        || e.proof.is_some() && p.proof != e.proof)
                {
                    e.verify = !r.actions.iter().any(|a| {
                        same_owner(a, &e.owner)
                            && a.confidence == "configured"
                            && a.chord == e.chord
                            && e.target.as_ref().map_or_else(
                                || a.name.eq_ignore_ascii_case(&e.name),
                                |id| id == &a.stable,
                            )
                    });
                    e.confirmation = None;
                    e.version = p.version.clone();
                    e.proof = p.proof.clone();
                }
            } else if !e.archived && removed(c, e) {
                e.archived = true;
            }
        }
    }
    if prior != digest(&data) {
        data.save(&dir)?
    }
    for e in data
        .entries
        .iter()
        .filter(|e| e.source.is_none())
        .chain(data.entries.iter().filter(|e| e.source.is_some()))
    {
        if r.actions.len() >= ACTIONS {
            r.complete = false;
            r.warnings.insert("limit", 1);
            break;
        }
        merge(c, r, e, owners.get(&e.owner));
    }
    r.workspace.data = data;
    r.workspace.owners = owners.into_values().collect();
    r.workspace.stamp = digest((
        &r.workspace.data,
        &r.workspace.owners,
        &r.fingerprint,
        r.actions
            .iter()
            .map(|a| (&a.id, &a.proof))
            .collect::<Vec<_>>(),
    ));
    r.groups.clear();
    review::classify(r, &c.root_hash);
    Ok(())
}
pub fn enrich(s: &Session, c: &Context, r: &mut Report, idle: bool) {
    if compose(s, c, r, idle).is_err() {
        r.warnings.insert("storage", 1);
        r.complete = false;
        r.workspace.stamp.clear();
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    Observe {
        id: Option<String>,
        owner: String,
        #[serde(default)]
        label: String,
        name: String,
        chord: String,
        context: String,
        notes: String,
        target: Option<String>,
    },
    Delete {
        id: String,
    },
    Confirm {
        id: String,
        choice: String,
    },
    Accept {
        project: String,
        token: String,
        selected: Vec<String>,
        #[serde(default)]
        targets: BTreeMap<String, String>,
    },
    Edit {
        stable: String,
        key: String,
        kind: String,
        backup: Option<String>,
        commit: Option<String>,
    },
    Keep {
        stable: String,
    },
    Clear,
}
pub fn perform(
    s: &Session,
    c: &Context,
    r: &Report,
    stamp: &str,
    request: Request,
) -> Result<Option<editor::Proposal>> {
    c.validate(s, &r.install_id)?;
    if stamp.is_empty() || stamp != r.workspace.stamp {
        return Err(stale());
    }
    let dir = home(s, &c.id)?;
    let mut data = r.workspace.data.clone();
    if digest(&Store::load(&dir)?) != digest(&data) || data.pending.is_some() {
        return Err(stale());
    }
    let owner_for = |id: &str| r.workspace.owners.iter().find(|p| p.id == id);
    match request {
        Request::Observe {
            id,
            owner,
            label: custom,
            name,
            chord: raw,
            context,
            notes,
            target,
        } => {
            let label = chord(&raw).ok_or_else(stale)?.1;
            let p = owner_for(&owner);
            if p.is_none() && !owner.is_empty()
                || custom.chars().count() > 80
                || custom.chars().any(char::is_control)
                || name.trim().is_empty()
                || name.len() > 320
                || name.chars().any(char::is_control)
                || notes.len() > 2048
            {
                return Err(stale());
            }
            let date = now();
            let mut e = Entry {
                id: digest((&owner, &date, &name, &label)),
                label: p
                    .map(|p| p.label.clone())
                    .unwrap_or_else(|| custom.trim().to_owned()),
                files: provider_files(c, &owner),
                name: name.trim().into(),
                owner,
                chord: label,
                context,
                notes,
                date,
                version: p.and_then(|v| v.version.clone()),
                proof: p.and_then(|v| v.proof.clone()),
                target,
                ..Entry::default()
            };
            if let Some(t) = &e.target
                && !r
                    .actions
                    .iter()
                    .any(|a| same_owner(a, &e.owner) && &a.stable == t)
            {
                return Err(stale());
            }
            if let Some(id) = id {
                let old = data
                    .entries
                    .iter_mut()
                    .find(|v| v.id == id && v.source.is_none())
                    .ok_or_else(stale)?;
                if old.owner == e.owner
                    && old.target == e.target
                    && old.chord == e.chord
                    && old.context == e.context
                    && old.name == e.name
                {
                    old.notes = e.notes;
                    if old.owner.is_empty() {
                        old.label = e.label;
                    }
                } else {
                    e.id = id;
                    *old = e;
                }
            } else {
                data.entries.push(e)
            }
        }
        Request::Delete { id } => data.entries.retain(|e| e.id != id),
        Request::Confirm { id, choice } => {
            let e = data
                .entries
                .iter_mut()
                .find(|e| e.id == id)
                .ok_or_else(stale)?;
            let a = r
                .actions
                .iter()
                .find(|a| a.records.contains(&id))
                .ok_or_else(stale)?;
            if choice == "restore" && e.archived && owner_for(&e.owner).is_some() {
                e.archived = false;
                e.verify = true;
            } else if choice == "verified" && e.verify {
                e.verify = false;
            } else if a.alternate.as_ref() == Some(&e.chord)
                && (choice == e.chord || choice == a.chord)
            {
                e.confirmation = Some((signature(a, e), choice))
            } else {
                return Err(stale());
            }
        }
        Request::Accept {
            project,
            token,
            selected,
            targets,
        } => {
            let p = owner_for(&project).ok_or_else(stale)?;
            let result = handbook::accepted(s, &project, &token)?;
            if selected.is_empty()
                || selected.len() > result.len()
                || selected
                    .iter()
                    .any(|id| !result.iter().any(|f| f.id == *id))
            {
                return Err(stale());
            }
            for f in result.into_iter().filter(|f| selected.contains(&f.id)) {
                let entry = Entry {
                    id: digest((&project, &f.name, "author")),
                    owner: project.clone(),
                    label: p.label.clone(),
                    files: provider_files(c, &project),
                    target: targets
                        .get(&f.id)
                        .filter(|v| {
                            r.actions
                                .iter()
                                .any(|a| same_owner(a, &project) && a.stable == **v)
                        })
                        .cloned(),
                    name: f.name.clone(),
                    chord: f.chord.clone(),
                    context: "unknown".into(),
                    version: p.version.clone(),
                    date: now(),
                    source: Some(f),
                    ..Entry::default()
                };
                data.entries.retain(|v| v.id != entry.id);
                data.entries.push(entry)
            }
        }
        Request::Keep { stable } => {
            if let Some(a) = r
                .actions
                .iter()
                .find(|a| a.stable == stable && a.edit.is_some())
                && let Some(pref) = data.preferred.get_mut(&stable)
            {
                pref.after = a.edit.as_ref().ok_or_else(stale)?.key.clone();
                pref.version = action_version(a);
                pref.date = now();
            } else {
                return Err(stale());
            }
        }
        Request::Clear => data.history.clear(),
        Request::Edit {
            stable,
            key,
            kind,
            backup,
            commit,
        } => {
            let a = r
                .actions
                .iter()
                .find(|a| a.stable == stable)
                .ok_or_else(stale)?;
            return editor::execute(
                s,
                c,
                r,
                a,
                editor::Intent {
                    key,
                    kind,
                    backup,
                    commit,
                },
            );
        }
    }
    data.save(&dir)?;
    Ok(None)
}
