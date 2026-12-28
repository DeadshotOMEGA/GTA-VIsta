//! Permanent copies have their own identity. They never grant file ownership in a game.
use crate::{
    Error, Result,
    config::write_json_atomic,
    crypto::{sha256_bytes, sha256_file},
    error::IoContext,
    forge::Repo,
    frameworks::plain,
    ownership::{overlaps, path_key},
    packages::{self, Folder},
    paths::check_relative,
    repositories::RepositoryLinks,
    session::Session,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

mod copies;
pub use copies::Inspection;
use copies::*;
mod observe;
pub use observe::{Processes, Runtime, SystemProcesses};

type Tree = BTreeMap<String, String>;
fn invalid(msg: &str) -> Error {
    Error::Invalid(msg.into())
}
fn digest(value: &impl Serialize) -> String {
    sha256_bytes(&serde_json::to_vec(value).expect("serializable app record"))
}
fn project(s: &Session, url: &str) -> Result<String> {
    let root = Repo::source_page(url)
        .ok_or_else(|| invalid("Select a GitHub or GTA Hub repository."))?
        .web();
    Ok(RepositoryLinks::primary_for(&s.config.repositories(), &root).to_owned())
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    #[default]
    Auto,
    Manual,
    Exe,
    Batch,
    Ps1,
    Portable,
    PortablePlugins,
}
impl Method {
    fn portable(self) -> bool {
        matches!(self, Self::Portable | Self::PortablePlugins)
    }
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Owner {
    Application,
    Assisted,
    #[default]
    Manual,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CopyInfo {
    root: PathBuf,
    exe: String,
    working: String,
    sha256: String,
    receipt: Option<String>,
    release: Option<String>,
    observed: Option<String>,
    manual: Option<String>,
    evidence: String,
    confirmed_at: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Pending {
    copy: CopyInfo,
    source: String,
    expected: String,
    ready: bool,
    data: Vec<String>,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
struct App {
    project: String,
    method: Method,
    owner: Owner,
    active: Option<CopyInfo>,
    previous: Vec<CopyInfo>,
    pending: Option<Pending>,
    games: BTreeMap<String, bool>,
}
impl App {
    fn copies(&self) -> impl Iterator<Item = &CopyInfo> {
        self.active
            .iter()
            .chain(self.previous.iter())
            .chain(self.pending.iter().map(|p| &p.copy))
            .filter(|_| !self.project.is_empty())
    }
}
#[derive(Serialize, Deserialize)]
struct Store {
    schema: u32,
    apps: BTreeMap<String, App>,
}
fn file(s: &Session) -> PathBuf {
    s.dirs.home.join("portable-apps.json")
}
fn load(s: &Session) -> Result<Store> {
    let p = file(s);
    if matches!(p.symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
        return Ok(Store {
            schema: 1,
            apps: BTreeMap::new(),
        });
    }
    let bad =
        || invalid("Cannot read the portable application registry. The original was preserved.");
    if !plain(&p, false) || p.metadata().map_err(|_| bad())?.len() > 8 << 20 {
        return Err(bad());
    }
    let store: Store =
        serde_json::from_slice(&fs::read(&p).map_err(|_| bad())?).map_err(|_| bad())?;
    if store.schema != 1 {
        return Err(bad());
    }
    Ok(store)
}
fn save(s: &Session, store: &Store) -> Result<()> {
    if serde_json::to_vec_pretty(store)
        .ctx(|| "Checking application registry".into())?
        .len()
        > 8 << 20
    {
        return Err(invalid("Application registry is full."));
    }
    let tmp = file(s).with_extension("tmp");
    if tmp.symlink_metadata().is_ok() && !plain(&tmp, false) {
        return Err(invalid("Unsafe application recovery file."));
    }
    write_json_atomic(&file(s), store)
}
fn find(store: &Store, s: &Session, url: &str) -> Result<String> {
    let root = project(s, url)?;
    let mut matches = store
        .apps
        .iter()
        .filter(|(_, a)| project(s, &a.project).is_ok_and(|x| x.eq_ignore_ascii_case(&root)));
    let key = matches
        .next()
        .map(|(k, _)| k.clone())
        .unwrap_or_else(|| sha256_bytes(root.to_lowercase().as_bytes()));
    if matches.next().is_some() {
        return Err(invalid(
            "Multiple apps match this repository. Review repository aliases.",
        ));
    }
    Ok(key)
}
pub(crate) struct PackageReference {
    pub project: String,
    pub version: Option<String>,
    pub receipt: Option<String>,
}

/// Retain packages for active, pending and recovery copies of linked applications.
pub(crate) fn retention_references(s: &Session) -> Result<Vec<PackageReference>> {
    Ok(load(s)?
        .apps
        .into_values()
        .flat_map(|app| {
            app.copies()
                .map(|copy| PackageReference {
                    project: app.project.clone(),
                    version: copy.release.clone(),
                    receipt: copy.receipt.clone(),
                })
                .collect::<Vec<_>>()
        })
        .collect())
}

/// Exclude all linked copies without probing their files or running processes.
pub(crate) fn linked_roots(s: &Session) -> Result<Vec<PathBuf>> {
    Ok(load(s)?
        .apps
        .values()
        .flat_map(App::copies)
        .map(|c| c.root.clone())
        .collect())
}

pub(crate) fn check_location(s: &Session, path: &Path, applications: bool) -> Result<()> {
    let key = path_key(path)?;
    for c in load(s)?.apps.values().flat_map(App::copies) {
        let other = path_key(&c.root)?;
        if overlaps(&key, &other) && !(applications && other.starts_with(&key) && other != key) {
            return Err(invalid(
                "Keep this location separate from linked applications and recovery copies.",
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct View {
    id: String,
    project: String,
    revision: String,
    method: Method,
    owner: Owner,
    active: Option<CopyInfo>,
    previous: Option<CopyInfo>,
    pending: Option<Pending>,
    games: BTreeMap<String, bool>,
    status: &'static str,
    version: Option<String>,
    evidence: &'static str,
    changed: bool,
    token: String,
    current_hash: String,
    observed_version: Option<String>,
    bundle: Tree,
}
/// Only expose linked identities to Key Bindings. Reading the app's tree belongs to its own page.
pub(crate) fn binding_owners(
    s: &Session,
    check: Option<&str>,
) -> Result<Vec<(String, Option<String>)>> {
    let store = load(s)?;
    let mut result = Vec::new();
    for app in store.apps.values() {
        if app.project.is_empty() {
            continue;
        }
        if check.is_none()
            && !s
                .config
                .active
                .as_ref()
                .is_some_and(|game| app.games.contains_key(game))
        {
            continue;
        }
        if let Some(copy) = &app.active {
            let id = project(s, &app.project).unwrap_or_else(|_| app.project.clone());
            if check == Some(id.as_str())
                && SystemProcesses::snapshot().status(&copy.root, &copy.exe) != "stopped"
            {
                return Err(crate::Error::Conflict(
                    "Close the linked application and try again.".into(),
                ));
            }
            result.push((id, copy.manual.clone().or(copy.release.clone())));
        }
    }
    Ok(result)
}
/// Locate a linked active copy for a purpose-built, read-only adapter.
pub(crate) struct BindingCopy {
    pub root: PathBuf,
    pub project: String,
    pub version: Option<String>,
}
pub(crate) fn binding_copy(s: &Session, game: &str, url: &str) -> Result<Option<BindingCopy>> {
    let store = load(s)?;
    let id = find(&store, s, url)?;
    let Some(app) = store
        .apps
        .get(&id)
        .filter(|app| app.games.contains_key(game))
    else {
        return Ok(None);
    };
    let Some(copy) = &app.active else {
        return Ok(None);
    };
    validate_copy(s, copy)?;
    Ok(Some(BindingCopy {
        root: copy.root.clone(),
        project: project(s, &app.project)?,
        version: copy
            .manual
            .clone()
            .or(copy.release.clone())
            .or(copy.observed.clone()),
    }))
}
/// Recheck the specific active executable without starting it or inspecting other applications.
pub(crate) fn check_review(s: &Session, url: &str, id: &str, hash: &str) -> Result<()> {
    let store = load(s)?;
    let app = store
        .apps
        .get(id)
        .ok_or_else(|| invalid("Application changed. Rescan first."))?;
    let active = app
        .active
        .as_ref()
        .ok_or_else(|| invalid("No active application."))?;
    validate_copy(s, active)?;
    if !project(s, &app.project)?.eq_ignore_ascii_case(url) || observe::read(active)?.exe != hash {
        return Err(invalid("Application changed. Rescan first."));
    }
    Ok(())
}
pub fn list(s: &Session, probe: &dyn Processes) -> Result<Vec<View>> {
    let store = load(s)?;
    Ok(store
        .apps
        .iter()
        .map(|(id, a)| {
            let mut v = View {
                id: id.clone(),
                project: project(s, &a.project).unwrap_or_else(|_| a.project.clone()),
                revision: digest(a),
                method: a.method,
                owner: a.owner,
                active: a.active.clone(),
                previous: a.previous.last().cloned(),
                pending: a.pending.clone(),
                games: a.games.clone(),
                status: "missing",
                version: None,
                evidence: "unknown",
                changed: false,
                token: String::new(),
                current_hash: String::new(),
                observed_version: None,
                bundle: Tree::new(),
            };
            if let Some(c) = &a.active {
                if matches!(c.root.join(&c.exe).try_exists(), Ok(false)) {
                    return v;
                }
                v.status = "incomplete";
                if validate_launch_copy(s, a, c).is_ok()
                    && let Ok(obs) = if a.project.is_empty() {
                        observe::shortcut(c)
                    } else {
                        observe::read(c)
                    }
                {
                    v.token = obs.stamp.clone();
                    v.changed = c.sha256 != obs.exe;
                    v.current_hash = obs.exe.clone();
                    v.observed_version = obs.version.clone();
                    v.status = probe.status(&c.root, &c.exe);
                    v.bundle = obs.bundle;
                    let same = c.evidence == obs.stamp;
                    let manual = c.manual.clone().filter(|_| same);
                    let observed = obs.version;
                    let release = c.release.clone().filter(|_| same);
                    v.evidence = if manual.is_some() {
                        "manual"
                    } else if observed.is_some() {
                        "observed"
                    } else if release.is_some() {
                        "receipt"
                    } else {
                        "unknown"
                    };
                    v.version = manual.or(observed).or(release);
                }
            }
            v
        })
        .collect())
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ShortcutChange {
    Add {
        path: PathBuf,
    },
    Remove {
        id: String,
        revision: String,
    },
    Confirm {
        id: String,
        revision: String,
        token: String,
    },
}

fn validate_shortcut(path: &Path) -> Result<()> {
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        || !plain(path, false)
    {
        return Err(invalid("Select an accessible .exe file."));
    }
    Ok(())
}

fn validate_launch_copy(s: &Session, app: &App, copy: &CopyInfo) -> Result<()> {
    if app.project.is_empty() {
        if copy.working.is_empty()
            && !copy.exe.is_empty()
            && !copy.exe.contains('/')
            && check_relative(&copy.exe).is_ok()
        {
            return validate_shortcut(&copy.root.join(&copy.exe));
        }
        return Err(invalid("Invalid application shortcut."));
    }
    validate_copy(s, copy)
}

pub fn change_shortcut(s: &Session, request: ShortcutChange) -> Result<()> {
    let mut store = load(s)?;
    match request {
        ShortcutChange::Add { path } => {
            validate_shortcut(&path)?;
            let (Some(root), Some(exe)) =
                (path.parent(), path.file_name().and_then(|n| n.to_str()))
            else {
                return Err(invalid("Invalid application path."));
            };
            let key = path_key(&path)?;
            for copy in store.apps.values().filter_map(|a| a.active.as_ref()) {
                if path_key(&copy.root.join(&copy.exe)).is_ok_and(|other| other == key) {
                    return Err(invalid(
                        "This executable is already listed in Mod Programs.",
                    ));
                }
            }
            let mut copy = CopyInfo {
                root: root.to_owned(),
                exe: exe.to_owned(),
                working: String::new(),
                sha256: String::new(),
                receipt: None,
                release: None,
                observed: None,
                manual: None,
                evidence: String::new(),
                confirmed_at: chrono::Utc::now().to_rfc3339(),
            };
            let app = App {
                method: Method::Exe,
                ..Default::default()
            };
            validate_launch_copy(s, &app, &copy)?;
            let obs = observe::shortcut(&copy)?;
            copy.sha256 = obs.exe;
            copy.evidence = obs.stamp;
            let id = format!("shortcut-{}", digest(&key));
            store.apps.insert(
                id,
                App {
                    active: Some(copy),
                    ..app
                },
            );
        }
        ShortcutChange::Remove { id, revision } => {
            shortcut_entry(&mut store, &id, &revision)?;
            store.apps.remove(&id);
        }
        ShortcutChange::Confirm {
            id,
            revision,
            token,
        } => {
            let app = shortcut_entry(&mut store, &id, &revision)?;
            let copy = app
                .active
                .as_ref()
                .ok_or_else(|| invalid("Select an executable first."))?;
            validate_launch_copy(s, app, copy)?;
            let obs = observe::shortcut(copy)?;
            if obs.stamp != token {
                return Err(invalid(
                    "Executable changed again. Rescan before confirming.",
                ));
            }
            let copy = app.active.as_mut().unwrap();
            copy.sha256 = obs.exe;
            copy.evidence = obs.stamp;
            copy.confirmed_at = chrono::Utc::now().to_rfc3339();
        }
    }
    save(s, &store)
}

fn shortcut_entry<'a>(store: &'a mut Store, id: &str, revision: &str) -> Result<&'a mut App> {
    store
        .apps
        .get_mut(id)
        .filter(|app| app.project.is_empty() && digest(app) == revision)
        .ok_or_else(|| invalid("Application shortcut changed. Rescan and try again."))
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Preferences,
    Inspect,
    Link,
    Prepare,
    Activate,
    Cancel,
    Rollback,
    Associate,
    Detach,
    Unlink,
    Confirm,
}
#[derive(Deserialize, Debug)]
pub struct Request {
    pub action: Action,
    pub project: String,
    game: Option<String>,
    revision: Option<String>,
    method: Option<Method>,
    owner: Option<Owner>,
    alongside: Option<bool>,
    root: Option<PathBuf>,
    receipt: Option<String>,
    exe: Option<String>,
    working: Option<String>,
    version: Option<String>,
    token: Option<String>,
    #[serde(default)]
    data: Vec<String>,
}
fn idle(s: &Session, a: &App, probe: &dyn Processes) -> Result<()> {
    if let Some(c) = &a.active
        && probe.status(&c.root, &c.exe) != "stopped"
    {
        return Err(invalid(
            "Close the application and its tray process, then retry.",
        ));
    }
    let builds = s.builds_offline();
    for install in &s.config.installs {
        if (a.games.contains_key(&install.id) || s.config.active.as_ref() == Some(&install.id))
            && let Some(build) = builds.iter().find(|b| b.id == install.build_id)
        {
            s.engine.guard(crate::engine::Target { build, install })?;
        }
    }
    Ok(())
}
fn replace(a: &mut App, c: CopyInfo) {
    if let Some(old) = a.active.replace(c)
        && a.active.as_ref().is_some_and(|next| next.root != old.root)
    {
        a.previous.push(old)
    }
}
fn manual(r: &Request) -> Result<Option<String>> {
    let v = r
        .version
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    if v.is_some_and(|v| v.len() > 100 || v.chars().any(char::is_control)) {
        return Err(invalid("Invalid application version."));
    }
    Ok(v.map(String::from))
}
pub fn change(s: &Session, r: Request, probe: &dyn Processes) -> Result<Option<Inspection>> {
    let mut store = load(s)?;
    let id = find(&store, s, &r.project)?;
    let mut a = store.apps.get(&id).cloned().unwrap_or_default();
    if r.game != s.config.active || r.revision != store.apps.get(&id).map(digest) {
        return Err(invalid(
            "Game or application changed. Refresh and review again.",
        ));
    }
    a.project = project(s, &r.project)?;
    if a.pending.is_some() && !matches!(r.action, Action::Cancel | Action::Activate) {
        return Err(invalid("Finish or cancel the pending copy first."));
    }
    if let Some(owner) = r.owner {
        a.owner = owner
    }
    if let Some(method) = r.method {
        if !method.portable() && a.active.is_some() {
            return Err(invalid(
                "Unlink the current app before changing to a non-portable type.",
            ));
        }
        a.method = method;
    }
    let no_app = || invalid("Link an application first.");
    match r.action {
        Action::Preferences => {}
        Action::Inspect | Action::Link | Action::Prepare => {
            if !a.method.portable() {
                return Err(invalid("Choose a portable installation type."));
            }
            let review = inspect(s, &store, &a, &r)?;
            if r.action == Action::Inspect {
                return Ok(Some(review));
            }
            if !review.matches(r.token.as_deref()) {
                return Err(invalid(
                    "Review expired or files changed. Review the copy again.",
                ));
            }
            let c = review.confirm(&r)?;
            if r.action == Action::Prepare {
                if r.receipt.is_none() || (a.active.is_some() && a.owner != Owner::Assisted) {
                    return Err(invalid("Select VIsta assisted before preparing an update."));
                }
                idle(s, &a, probe)?;
                let pending = plan(s, c, &review, &a, &r)?;
                a.pending = Some(pending.clone());
                store.apps.insert(id.clone(), a.clone());
                save(s, &store)?;
                prepare(s, &pending, &review, &a)?;
                a.pending.as_mut().unwrap().ready = true;
            } else {
                if r.receipt.is_some() {
                    return Err(invalid("A staged release must be prepared first."));
                }
                if a.active.is_some() {
                    idle(s, &a, probe)?
                }
                replace(&mut a, c);
            }
            if let Some(g) = r.game {
                a.games.entry(g).or_default();
            }
        }
        Action::Cancel => {
            a.pending = None;
        }
        Action::Activate => {
            idle(s, &a, probe)?;
            let p = a.pending.take().ok_or_else(no_app)?;
            validate_copy(s, &p.copy)?;
            if !p.ready
                || digest(&tree(&p.copy.root)?) != p.expected
                || current_stamp(&a)? != p.source
                || probe.status(&p.copy.root, &p.copy.exe) != "stopped"
            {
                return Err(invalid(
                    "Copy incomplete, changed or running. Keep the original and prepare again.",
                ));
            }
            replace(&mut a, p.copy);
        }
        Action::Rollback => {
            idle(s, &a, probe)?;
            let c = a.previous.pop().ok_or_else(no_app)?;
            validate_copy(s, &c)?;
            if probe.status(&c.root, &c.exe) != "stopped" || observe::read(&c)?.exe != c.sha256 {
                return Err(invalid(
                    "Review the previous copy. It changed or is running.",
                ));
            }
            replace(&mut a, c);
        }
        Action::Associate | Action::Detach => {
            a.active.as_ref().ok_or_else(no_app)?;
            let g = r.game.ok_or_else(|| invalid("Select a game first."))?;
            if r.action == Action::Associate {
                a.games.insert(g, r.alongside.unwrap_or(false));
            } else {
                a.games.remove(&g);
            }
        }
        Action::Unlink => {
            if !a.games.is_empty() {
                return Err(invalid(
                    "Detach associated game profiles before forgetting the app.",
                ));
            }
            store.apps.remove(&id);
            return save(s, &store).map(|_| None);
        }
        Action::Confirm => {
            let c = a.active.as_mut().ok_or_else(no_app)?;
            validate_copy(s, c)?;
            let obs = observe::read(c)?;
            if r.token.as_ref() != Some(&obs.stamp) {
                return Err(invalid(
                    "Application changed again. Rescan before confirming.",
                ));
            }
            if c.evidence != obs.stamp {
                c.release = None;
            }
            c.manual = manual(&r)?;
            c.observed = obs.version;
            c.sha256 = obs.exe;
            c.evidence = obs.stamp;
        }
    }
    store.apps.insert(id, a);
    save(s, &store)?;
    Ok(None)
}

pub fn folder(s: &Session, id: &str, which: &str) -> Result<PathBuf> {
    let store = load(s)?;
    let a = store.apps.get(id).ok_or_else(|| invalid("Unknown app."))?;
    let c = match which {
        "previous" => a.previous.last(),
        "pending" => a.pending.as_ref().map(|p| &p.copy),
        _ => a.active.as_ref(),
    }
    .ok_or_else(|| invalid("Copy unavailable."))?;
    validate_root(s, &c.root)?;
    Ok(c.root.clone())
}
