//! The operations: install, switch on/off, update, roll back, uninstall, manually placed files, safe mode
//! and repair. Every change to a build folder runs inside one journaled transaction (`tx`).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, CatalogMod, Trust};
use crate::compat::Fit;
use crate::config::Install;
use crate::crypto::sha256_file;
use crate::error::{Error, Result};
use crate::guess::{PROXY_NAMES, guess};
use crate::library::{self, Item};
use crate::model::{BuildDef, ModKind, ModVersion, compare_versions, localized};
use crate::net::{Http, Progress};
use crate::ownership;
use crate::paths::{DataDirs, RootToken, Roots, TokenPath};
use crate::rules::{self, Placement};
use crate::state::{
    BackupRecord, FileRecord, HostRecord, IniRecord, InstallState, InstalledMod, InstallerRecord,
    ProgramRecord, ProvideRecord, SafeMode, off_path, parked_path,
};
use crate::tx::{self, Recovery, Tx};

/// Tells whether game processes are running.
pub trait ProcessProbe: Send + Sync {
    fn running(&self, names: &[String]) -> Vec<String>;
}

/// The real probe, using the process list.
pub struct SystemProbe;

impl ProcessProbe for SystemProbe {
    fn running(&self, names: &[String]) -> Vec<String> {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
        let mut sys = System::new();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );
        let mut out: Vec<String> = sys
            .processes()
            .values()
            .map(|p| p.name().to_string_lossy().to_string())
            .filter(|n| names.iter().any(|w| w.eq_ignore_ascii_case(n)))
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

pub struct Engine {
    pub dirs: DataDirs,
    pub http: Arc<dyn Http>,
    pub probe: Arc<dyn ProcessProbe>,
    /// Short-lived staging challenges for the open profile. Never saved to disk.
    pub(crate) pending_stage:
        std::sync::Mutex<std::collections::BTreeMap<String, crate::packages::PendingStage>>,
}

/// The build an operation works on.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    pub install: &'a Install,
    pub build: &'a BuildDef,
}

impl Target<'_> {
    pub fn roots(&self) -> Roots {
        self.install.roots(self.build)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Install,
    Update,
    Enable,
    Nothing,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlannedMod {
    pub key: String,
    pub name: String,
    pub version: String,
    pub action: Action,
    pub dependency: bool,
    pub trust: Trust,
    pub kind: ModKind,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PlanConflict {
    pub new_key: String,
    pub new_name: String,
    pub other_key: String,
    pub other_name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlanWarning {
    Untested {
        key: String,
        name: String,
    },
    /// Works on a build of the same family (`via`), not confirmed on this one.
    Likely {
        key: String,
        name: String,
        via: String,
    },
    /// Made for builds of another family; may still work.
    MadeFor {
        key: String,
        name: String,
        builds: Vec<String>,
    },
    Unverified {
        key: String,
        name: String,
        source: String,
    },
    Hotkey {
        key: String,
        name: String,
        other: String,
        hotkey: String,
    },
    ForeignFile {
        path: String,
    },
    /// `host` brings its own copy of `helper`: `mods` run on it, and `off` (the helper itself) goes off.
    /// `own`: someone else's copy of the helper in the mods folder (VIctory Bogdy's), which goes off too.
    /// `loose`: files placed by hand in the mods folder that the helper loaded, and that stop loading.
    Host {
        host: String,
        helper: String,
        mods: Vec<String>,
        off: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        own: Vec<String>,
        loose: Vec<String>,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallPlan {
    pub steps: Vec<PlannedMod>,
    pub conflicts: Vec<PlanConflict>,
    pub warnings: Vec<PlanWarning>,
    /// Why this cannot be installed at all, when it cannot.
    pub blocked: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    pub done: Vec<String>,
    /// Files the user changed, which GTA VIsta left alone or kept in backups.
    pub changed_files: Vec<String>,
    /// Manually placed files moved aside to make room.
    pub backed_up: Vec<String>,
    pub how_to_use: BTreeMap<String, BTreeMap<String, String>>,
    /// Mods whose own installer must run now (the app starts it and waits).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub run_installers: Vec<String>,
    /// Mods that moved onto another mod's copy of a helper, by that mod's name (ViceHook mods onto VISE).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub moved_on: BTreeMap<String, Vec<String>>,
    /// Mods that moved back from such a copy to the helper itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moved_back: Vec<String>,
    /// Mods placed again because their entry in the list changed (`refresh_installed`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refreshed: Vec<String>,
    /// Someone else's copies of a helper switched off because a mod that is on brings its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub foreign_off: Vec<String>,
    /// Such copies switched back on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub foreign_on: Vec<String>,
}

/// A program GTA VIsta may start for the user, checked against what was installed.
#[derive(Debug, Clone, Serialize)]
pub struct RunProgram {
    pub path: PathBuf,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ForeignFile {
    pub path: String,
    pub name: String,
    pub enabled: bool,
    pub size: u64,
    /// Off because this mod, which is on, brings its own copy (VISE and the build's ViceHook.dll).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off_for: Option<String>,
}

/// Keep the actual directory entry (including the spelling of an existing .off suffix) private.
struct ManualFile {
    disk: PathBuf,
    enabled: bool,
    size: u64,
}

fn is_link(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT includes junctions as well as symbolic links.
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

fn plain_directory(path: &Path) -> bool {
    path.ancestors()
        .filter(|p| !p.as_os_str().is_empty())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .all(|p| {
            p.symlink_metadata()
                .is_ok_and(|m| m.is_dir() && !is_link(&m))
        })
}

/// Discovery is also the allowlist for toggles and safe mode. Never resolve a caller's spelling
/// directly into a rename, even if it looks like a valid mod name (e.g. a short Windows alias).
fn manual_files(t: Target, state: &InstallState) -> Result<BTreeMap<TokenPath, ManualFile>> {
    let roots = t.roots();
    let mut dirs = Vec::new();
    let mut files = BTreeMap::new();
    if !plain_directory(&roots.exe) {
        return Ok(files);
    }
    let mut canonical = roots.clone();
    canonical.exe = ownership::path_key(&roots.exe)?;
    if t.build.exe_files {
        dirs.push(TokenPath::parse("{exe}")?);
    }
    if plain_directory(&roots.mods) {
        canonical.mods = ownership::path_key(&roots.mods)?;
        // A mods override must not bypass the stricter executable-folder policy.
        if !canonical.exe.starts_with(&canonical.mods)
            && !canonical.mods.starts_with(canonical.exe.join("scripts"))
            && !canonical.mods.starts_with(canonical.exe.join("plugins"))
        {
            dirs.push(TokenPath::parse("{mods}")?);
        }
    }
    // A managed {exe}/mods/a.dll may also be visible as {mods}/a.dll.
    let location = |tp: &TokenPath| tp.resolve(&canonical).to_string_lossy().to_lowercase();
    let ours: HashSet<_> = state
        .mods
        .values()
        .flat_map(|m| &m.files)
        .map(|f| location(&f.path))
        .collect();
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(dir.resolve(&roots)) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let disk = entry.path();
            let Ok(meta) = disk.symlink_metadata() else {
                continue;
            };
            if is_link(&meta) || crate::paths::check_relative(&name).is_err() {
                continue;
            }
            let lowercase = name.to_ascii_lowercase();
            if meta.is_dir() && dir.rel.is_empty() {
                let allowed = match dir.root {
                    RootToken::Exe => matches!(lowercase.as_str(), "scripts" | "plugins"),
                    RootToken::Mods => {
                        !matches!(lowercase.as_str(), "examples" | "lib" | ".disabled")
                    }
                };
                if allowed {
                    dirs.push(dir.join(&name));
                }
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let base = lowercase.strip_suffix(".off").unwrap_or(&lowercase);
            let allowed = if dir.root == RootToken::Exe && dir.rel.is_empty() {
                PROXY_NAMES.contains(&base)
            } else {
                base.ends_with(".dll") || base.ends_with(".asi") || base.ends_with(".luau")
            };
            if !allowed {
                continue;
            }
            let tp = dir.join(&name[..base.len()]);
            let enabled = base.len() == name.len();
            let other = if enabled {
                off_path(&disk)
            } else {
                tp.resolve(&roots)
            };
            // A dangling link is occupied too. Do not overwrite either side of a collision.
            let key = location(&tp);
            if ours.contains(&key)
                || ours.contains(&format!("{key}.off"))
                || !matches!(other.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
            {
                continue;
            }
            files.insert(
                tp,
                ManualFile {
                    disk,
                    enabled,
                    size: meta.len(),
                },
            );
        }
    }
    Ok(files)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProblemKind {
    Missing,
    Changed,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Problem {
    pub key: String,
    pub name: String,
    pub path: String,
    pub kind: ProblemKind,
}

#[derive(Debug, Clone, Serialize)]
pub struct RepairReport {
    pub recovery: Option<Recovery>,
    pub problems: Vec<Problem>,
    pub roots_missing: bool,
}

fn lower(t: &TokenPath) -> String {
    t.to_string().to_lowercase()
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// Converts a folder inside the roots back to a token path (for folders GTA VIsta creates).
fn to_token(roots: &Roots, p: &Path) -> Option<TokenPath> {
    let mk = |root: RootToken, base: &Path| -> Option<TokenPath> {
        let rel = p.strip_prefix(base).ok()?;
        let rel: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect();
        Some(TokenPath {
            root,
            rel: rel.join("/"),
        })
    };
    mk(RootToken::Mods, &roots.mods).or_else(|| mk(RootToken::Exe, &roots.exe))
}

impl Engine {
    pub fn new(dirs: DataDirs, http: Arc<dyn Http>, probe: Arc<dyn ProcessProbe>) -> Self {
        Self {
            dirs,
            http,
            probe,
            pending_stage: Default::default(),
        }
    }

    pub fn state(&self, t: Target) -> Result<InstallState> {
        InstallState::load(&self.dirs, &t.install.id)
    }

    /// Recheck even for a target that was resolved earlier or built outside a Session.
    pub fn guard(&self, t: Target) -> Result<()> {
        ownership::check_target(t)?;
        let running = self.probe.running(&t.build.processes);
        if running.is_empty() {
            Ok(())
        } else {
            Err(Error::GameRunning(running.join(", ")))
        }
    }

    fn check_roots(&self, t: Target) -> Result<Roots> {
        let roots = t.roots();
        if !t.install.exe.is_file() {
            return Err(Error::FolderMissing(t.install.exe_dir()));
        }
        Ok(roots)
    }

    fn prepare(&self, t: Target) -> Result<(Roots, InstallState)> {
        self.guard(t)?;
        let roots = self.check_roots(t)?;
        tx::recover(&self.dirs, &t.install.id)?;
        Ok((roots, self.state(t)?))
    }

    // ----- planning -------------------------------------------------------------------------------

    /// Works out what installing `key` (at `version`, default newest) involves: helpers it needs,
    /// conflicts with mods that are on, and warnings.
    pub fn plan_install(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
        version: Option<&str>,
    ) -> Result<InstallPlan> {
        let state = self.state(t)?;
        let root = catalog
            .get(key)
            .ok_or_else(|| Error::NotFound(key.into()))?;
        // Copies of helpers that mods bring (VISE's ViceHook): those that are on, and those this plan
        // installs or switches on. A helper with such a copy is not installed for the mods that need it.
        let mut stand_ins = state_stand_ins(&state);
        let mut pass = 0;
        let mut plan = loop {
            let mut plan = InstallPlan {
                steps: vec![],
                conflicts: vec![],
                warnings: vec![],
                blocked: None,
            };
            let mut visiting = HashSet::new();
            self.plan_one(
                t,
                catalog,
                &state,
                root,
                version,
                false,
                &stand_ins,
                &mut plan,
                &mut visiting,
            )?;
            let before = stand_ins.len();
            for s in &plan.steps {
                let Some(v) = catalog
                    .get(&s.key)
                    .and_then(|cm| cm.entry.version(&s.version).map(|v| (cm, v)))
                else {
                    continue;
                };
                for p in &v.1.provides {
                    let k = helper_key(&v.0.source_id, &p.id);
                    if !stand_ins.iter().any(|x| x.helper == k) {
                        stand_ins.push(StandIn {
                            helper: k,
                            version: p.version.clone(),
                            host: v.0.entry.name.clone(),
                        });
                    }
                }
            }
            if pass == 1 || stand_ins.len() == before {
                break plan;
            }
            pass += 1;
        };
        // Installing a helper that a mod that is on brings its own copy of makes no sense. Updating one
        // that is installed does: it stays off while that mod is on.
        if let Some(si) = stand_ins.iter().find(|x| x.helper == root.key)
            && !state.mods.contains_key(&root.key)
        {
            plan.blocked = Some(format!(
                "{} is on and brings its own {}; switch {} off to use {} on its own",
                si.host, root.entry.name, si.host, root.entry.name
            ));
        }
        for si in &stand_ins {
            let helper = catalog
                .get(&si.helper)
                .map(|c| c.entry.name.clone())
                .unwrap_or_else(|| si.helper.clone());
            let mut mods: Vec<String> = plan
                .steps
                .iter()
                .filter(|s| s.action != Action::Nothing)
                .filter_map(|s| catalog.get(&s.key))
                .filter(|cm| {
                    cm.entry
                        .requires
                        .iter()
                        .any(|r| helper_key(&cm.source_id, &r.id) == si.helper)
                })
                .map(|cm| cm.entry.name.clone())
                .collect();
            mods.extend(
                state
                    .mods
                    .values()
                    .filter(|m| m.enabled && m.host.is_none() && m.requires.contains(&si.helper))
                    .filter(|m| movable(m.files.iter().map(|f| &f.path)))
                    .map(|m| m.name.clone()),
            );
            mods.sort();
            mods.dedup();
            let off = state
                .mods
                .get(&si.helper)
                .filter(|m| m.enabled)
                .map(|m| m.name.clone());
            let foreign = self.foreign(t)?;
            let helper_files: Vec<String> = catalog
                .get(&si.helper)
                .map(|h| {
                    h.entry
                        .claims
                        .files
                        .iter()
                        .filter(|f| f.starts_with("{mods}/"))
                        .map(|f| f.to_lowercase())
                        .collect()
                })
                .unwrap_or_default();
            let own: Vec<String> = foreign
                .iter()
                .filter(|f| f.enabled && helper_files.contains(&f.path.to_lowercase()))
                .map(|f| f.name.clone())
                .collect();
            // The helper loaded plugins placed by hand beside it; once it is off, they stop loading.
            let loose: Vec<String> = if off.is_some() || !own.is_empty() {
                foreign
                    .into_iter()
                    .filter(|f| {
                        f.enabled
                            && f.path.starts_with("{mods}/")
                            && !f.path["{mods}/".len()..].contains('/')
                            && f.name.to_lowercase().ends_with(".asi")
                    })
                    .map(|f| f.name)
                    .collect()
            } else {
                vec![]
            };
            if !mods.is_empty() || off.is_some() || !own.is_empty() {
                plan.warnings.push(PlanWarning::Host {
                    host: si.host.clone(),
                    helper,
                    mods,
                    off,
                    own,
                    loose,
                });
            }
        }

        // Conflicts: claimed files and literal targets against mods that are on and not being replaced.
        let planned: HashSet<&str> = plan.steps.iter().map(|s| s.key.as_str()).collect();
        for step in plan
            .steps
            .iter()
            .filter(|s| matches!(s.action, Action::Install | Action::Update | Action::Enable))
        {
            let Some(cm) = catalog.get(&step.key) else {
                continue;
            };
            let targets = claimed_targets(cm, &step.version, &state);
            for m in state
                .mods
                .values()
                .filter(|m| m.enabled && !planned.contains(m.key.as_str()))
            {
                let theirs: HashSet<String> = m
                    .claims
                    .iter()
                    .map(lower)
                    .chain(m.files.iter().map(|f| lower(&f.path)))
                    .collect();
                if let Some(p) = targets.iter().find(|p| theirs.contains(*p)) {
                    plan.conflicts.push(PlanConflict {
                        new_key: step.key.clone(),
                        new_name: step.name.clone(),
                        other_key: m.key.clone(),
                        other_name: m.name.clone(),
                        path: p.clone(),
                    });
                }
                for c in &cm.entry.conflicts {
                    if m.id == *c && !plan.conflicts.iter().any(|x| x.other_key == m.key) {
                        plan.conflicts.push(PlanConflict {
                            new_key: step.key.clone(),
                            new_name: step.name.clone(),
                            other_key: m.key.clone(),
                            other_name: m.name.clone(),
                            path: String::new(),
                        });
                    }
                }
            }
            // Hotkeys: warning only.
            for hk in &cm.entry.claims.hotkeys {
                for m in state
                    .mods
                    .values()
                    .filter(|m| m.enabled && m.key != step.key)
                {
                    if let Some(other) = catalog.get(&m.key)
                        && other
                            .entry
                            .claims
                            .hotkeys
                            .iter()
                            .any(|h| h.eq_ignore_ascii_case(hk))
                    {
                        plan.warnings.push(PlanWarning::Hotkey {
                            key: step.key.clone(),
                            name: step.name.clone(),
                            other: m.name.clone(),
                            hotkey: hk.clone(),
                        });
                    }
                }
            }
            // Files already there that are not ours.
            let roots = t.roots();
            for p in &targets {
                let Ok(tp) = TokenPath::parse(p) else {
                    continue;
                };
                if tp.is_dir() || state.owner_of(&tp).is_some() {
                    continue;
                }
                let on = tp.resolve(&roots);
                if on.exists() || off_path(&on).exists() {
                    plan.warnings.push(PlanWarning::ForeignFile {
                        path: tp.to_string(),
                    });
                }
            }
        }
        Ok(plan)
    }

    #[allow(clippy::too_many_arguments)]
    fn plan_one<'c>(
        &self,
        t: Target,
        catalog: &'c Catalog,
        state: &InstallState,
        cm: &'c CatalogMod,
        version: Option<&str>,
        dependency: bool,
        stand_ins: &[StandIn],
        plan: &mut InstallPlan,
        visiting: &mut HashSet<String>,
    ) -> Result<()> {
        if !visiting.insert(cm.key.clone()) {
            return Ok(());
        }
        let v = match version {
            Some(v) => cm
                .entry
                .version(v)
                .ok_or_else(|| Error::NotFound(format!("{} {v}", cm.key)))?,
            None => cm.entry.latest().ok_or_else(|| {
                Error::NotFound(format!("{} has no downloadable version", cm.key))
            })?,
        };
        let checked = cm.trust != Trust::Unverified;
        match crate::compat::fit_version(v, t.build, &catalog.builds) {
            Fit::Works => {}
            Fit::Broken => {
                if plan.blocked.is_none() {
                    plan.blocked = Some(format!(
                        "{} does not work with {}",
                        cm.entry.name, t.build.name
                    ));
                }
            }
            Fit::Impossible { .. } => {
                if plan.blocked.is_none() {
                    plan.blocked = Some(format!(
                        "{} needs files beside the game, which is not possible with {}",
                        cm.entry.name, t.build.name
                    ));
                }
            }
            Fit::Likely { via } if checked => plan.warnings.push(PlanWarning::Likely {
                key: cm.key.clone(),
                name: cm.entry.name.clone(),
                via,
            }),
            Fit::MadeFor { builds } if checked => plan.warnings.push(PlanWarning::MadeFor {
                key: cm.key.clone(),
                name: cm.entry.name.clone(),
                builds,
            }),
            Fit::Untested if checked => plan.warnings.push(PlanWarning::Untested {
                key: cm.key.clone(),
                name: cm.entry.name.clone(),
            }),
            _ => {}
        }
        if cm.trust == Trust::Unverified {
            plan.warnings.push(PlanWarning::Unverified {
                key: cm.key.clone(),
                name: cm.entry.name.clone(),
                source: cm.source_name.clone(),
            });
        }
        // Helpers first.
        for req in &cm.entry.requires {
            let dep = catalog
                .resolve_requirement(&cm.source_id, &req.id)
                .ok_or_else(|| {
                    Error::NotFound(format!(
                        "{} needs '{}', which is not in any list",
                        cm.entry.name, req.id
                    ))
                })?;
            let need_min = req.min.as_deref();
            let installed = state.mods.get(&dep.key);
            let ok_version = |ver: &str| {
                need_min.is_none_or(|min| compare_versions(ver, min) != std::cmp::Ordering::Less)
            };
            if let Some(si) = stand_ins.iter().find(|x| x.helper == dep.key) {
                if !ok_version(&si.version) && plan.blocked.is_none() {
                    plan.blocked = Some(format!(
                        "{} needs {} {} or newer; the one {} brings is {}",
                        cm.entry.name,
                        dep.entry.name,
                        need_min.unwrap_or_default(),
                        si.host,
                        si.version
                    ));
                }
                continue;
            }
            match installed {
                Some(m) if ok_version(&m.version) => {
                    if !m.enabled {
                        plan.steps.push(PlannedMod {
                            key: dep.key.clone(),
                            name: dep.entry.name.clone(),
                            version: m.version.clone(),
                            action: Action::Enable,
                            dependency: true,
                            trust: dep.trust,
                            kind: dep.entry.kind,
                        });
                    }
                }
                _ => self.plan_one(
                    t, catalog, state, dep, None, true, stand_ins, plan, visiting,
                )?,
            }
        }
        let action = match state.mods.get(&cm.key) {
            None => Action::Install,
            Some(m) if m.version != v.version => Action::Update,
            Some(m) if !m.enabled => Action::Enable,
            Some(_) => Action::Nothing,
        };
        plan.steps.push(PlannedMod {
            key: cm.key.clone(),
            name: cm.entry.name.clone(),
            version: v.version.clone(),
            action,
            dependency,
            trust: cm.trust,
            kind: cm.entry.kind,
        });
        Ok(())
    }

    // ----- applying -------------------------------------------------------------------------------

    /// Carries out a plan: switches off `disable_first` (the user's answer to a conflict), then installs,
    /// updates or switches on each step, all in one transaction.
    pub fn apply(
        &self,
        t: Target,
        catalog: &Catalog,
        steps: &[PlannedMod],
        disable_first: &[String],
        progress: Progress,
    ) -> Result<Report> {
        let (roots, mut state) = self.prepare(t)?;
        // Download and verify everything before touching the build.
        let mut items: BTreeMap<String, (Item, ModVersion)> = BTreeMap::new();
        for s in steps
            .iter()
            .filter(|s| matches!(s.action, Action::Install | Action::Update))
        {
            let cm = catalog
                .get(&s.key)
                .ok_or_else(|| Error::NotFound(s.key.clone()))?;
            let v = cm
                .entry
                .version(&s.version)
                .ok_or_else(|| Error::NotFound(format!("{} {}", s.key, s.version)))?
                .clone();
            let item = library::ensure(
                self.http.as_ref(),
                &self.dirs,
                &s.key,
                &s.version,
                &v.asset,
                progress,
            )?;
            items.insert(s.key.clone(), (item, v));
        }

        let mut report = Report::default();
        // Mods already on a copy of a helper: updated in place, so not news afterwards.
        let hosted_before: HashSet<(String, String)> = state
            .mods
            .values()
            .filter_map(|m| m.host.as_ref().map(|h| (m.key.clone(), h.key.clone())))
            .collect();
        // The download can take long enough for another manager to claim this install.
        self.guard(t)?;
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "apply")?;
        for key in disable_first {
            if let Some(mut m) = state.mods.get(key).cloned()
                && m.enabled
            {
                report
                    .changed_files
                    .extend(toggle(&mut tx, &roots, &mut m, false)?);
                state.mods.insert(key.clone(), m);
                report.done.push(format!("off:{key}"));
            }
        }
        for s in steps {
            let cm = catalog
                .get(&s.key)
                .ok_or_else(|| Error::NotFound(s.key.clone()))?;
            match s.action {
                Action::Nothing => {}
                Action::Enable => {
                    let mut m = state
                        .mods
                        .get(&s.key)
                        .cloned()
                        .ok_or_else(|| Error::NotFound(s.key.clone()))?;
                    check_enable_conflicts(&state, &m)?;
                    report
                        .changed_files
                        .extend(toggle(&mut tx, &roots, &mut m, true)?);
                    state.mods.insert(s.key.clone(), m);
                    report.done.push(format!("on:{}", s.key));
                }
                Action::Install | Action::Update => {
                    let (item, v) = items.get(&s.key).expect("downloaded above");
                    // A mod on another mod's copy of a helper is updated where its rules put it;
                    // `settle` moves it back onto the copy.
                    if state.mods.get(&s.key).is_some_and(|m| m.host.is_some()) {
                        relocate(&mut tx, &self.dirs, &mut state, &roots, &s.key, None)?;
                    }
                    let old = state.mods.get(&s.key).cloned();
                    let mut keep = HashSet::new();
                    if let Some(old) = &old {
                        keep.extend(old.keep_on_update.iter().map(lower));
                        for k in &v.keep_on_update {
                            if let Ok(tp) = TokenPath::parse(k) {
                                keep.insert(lower(&tp));
                            }
                        }
                        report.changed_files.extend(remove_files(
                            &mut tx, &self.dirs, &mut state, &roots, old, &keep,
                        )?);
                        state.mods.remove(&s.key);
                    }
                    let enabled = old.as_ref().is_none_or(|o| o.enabled);
                    let mut m = deploy(
                        &mut tx,
                        &self.dirs,
                        &mut state,
                        &roots,
                        t.build,
                        cm,
                        v,
                        item,
                        enabled,
                        &keep,
                        &mut report,
                    )?;
                    provide_files(&mut m, catalog);
                    // Parts set up for the old version stay (in GTA VIsta's data folder), and so does why
                    // it is off (VISE's own ViceHook runs instead): it comes back on when VISE goes.
                    if let Some(o) = &old {
                        m.extras = o.extras.clone();
                        if !enabled {
                            m.off_for = o.off_for.clone();
                        }
                    }
                    report
                        .how_to_use
                        .insert(s.key.clone(), m.how_to_use.clone());
                    if m.installer.is_some() {
                        report.run_installers.push(s.key.clone());
                    }
                    // An older version chosen on purpose stays: no update is offered for it. The same
                    // version placed again (its rules changed) keeps what was chosen.
                    let same = old.as_ref().is_some_and(|o| o.version == s.version);
                    let latest =
                        cm.entry.latest().map(|l| l.version.as_str()) == Some(s.version.as_str());
                    if latest && !same {
                        state.pinned.remove(&s.key);
                    } else if !same {
                        state.pinned.insert(s.key.clone());
                    }
                    state.mods.insert(s.key.clone(), m);
                    report.done.push(format!(
                        "{}:{}",
                        if old.is_some() { "update" } else { "install" },
                        s.key
                    ));
                }
            }
        }
        settle(&mut tx, &self.dirs, &mut state, &roots, &mut report)?;
        for names in report.moved_on.values_mut() {
            names.retain(|n| {
                !state.mods.values().any(|m| {
                    &m.name == n
                        && m.host.as_ref().is_some_and(|h| {
                            hosted_before.contains(&(m.key.clone(), h.key.clone()))
                        })
                })
            });
        }
        report.moved_on.retain(|_, names| !names.is_empty());
        tx.commit(&state)?;
        // Keep the two newest library versions of what changed.
        for s in steps.iter().filter(|s| s.action == Action::Update) {
            let _ = library::prune(&self.dirs, &s.key, &[&s.version], 2);
            // Files an extra copies from the mod (a service script) follow the new version.
            self.refresh_extra_copies(t, catalog, &s.key);
        }
        Ok(report)
    }

    /// Places installed versions again whose entry in the list changed since they were placed: a curator
    /// added a file the version needs, or the copy of a helper it brings (VISE's ViceHook). A record from
    /// before 0.1.7 has no fingerprint; it is compared with what the rules place now. Settings files the
    /// version keeps stay, and so does whether each mod is on.
    pub fn refresh_installed(
        &self,
        t: Target,
        catalog: &Catalog,
        progress: Progress,
    ) -> Result<Report> {
        ownership::check_target(t)?;
        let state = self.state(t)?;
        let mut steps = vec![];
        let mut stamp = vec![];
        for m in state.mods.values().filter(|m| m.installer.is_none()) {
            let Some(cm) = catalog.get(&m.key) else {
                continue;
            };
            let Some(v) = cm.entry.version(&m.version) else {
                continue;
            };
            if v.installer.is_some() || v.install.is_empty() {
                continue;
            }
            let spec = version_spec(v);
            if m.spec.as_deref() == Some(spec.as_str()) {
                continue;
            }
            let changed = match &m.spec {
                Some(_) => true,
                None => {
                    let placed: HashSet<String> = m.files.iter().map(|f| lower(&f.path)).collect();
                    let now = library::get(&self.dirs, &m.key, &m.version)
                        .and_then(|i| rules::plan(&v.install, &i.meta.entries).ok())
                        .map(|ps| ps.iter().map(|p| lower(&p.to)).collect::<HashSet<_>>());
                    !v.provides.is_empty() || now.is_some_and(|n| n != placed)
                }
            };
            if changed {
                steps.push(PlannedMod {
                    key: m.key.clone(),
                    name: m.name.clone(),
                    version: m.version.clone(),
                    action: Action::Update,
                    dependency: false,
                    trust: cm.trust,
                    kind: cm.entry.kind,
                });
            } else {
                stamp.push((m.key.clone(), spec));
            }
        }
        // Records from 0.1.7 and 0.1.8 don't know which of the helper's files a copy replaces.
        let unfilled: Vec<String> = state
            .mods
            .values()
            .filter(|m| !steps.iter().any(|s| s.key == m.key))
            .filter(|m| m.provides.iter().any(|p| p.files.is_empty()))
            .map(|m| m.key.clone())
            .collect();
        let mut early = Report::default();
        if !stamp.is_empty() || !unfilled.is_empty() {
            let (roots, mut st) = self.prepare(t)?;
            for (k, spec) in stamp {
                if let Some(m) = st.mods.get_mut(&k) {
                    m.spec = Some(spec);
                }
            }
            let mut filled = false;
            for k in &unfilled {
                if let Some(m) = st.mods.get_mut(k) {
                    provide_files(m, catalog);
                    filled |= m.provides.iter().any(|p| !p.files.is_empty());
                }
            }
            if filled {
                let mut tx = Tx::begin(&self.dirs, &t.install.id, "refresh")?;
                settle(&mut tx, &self.dirs, &mut st, &roots, &mut early)?;
                tx.commit(&st)?;
            } else {
                st.save(&self.dirs)?;
            }
        }
        if steps.is_empty() {
            return Ok(early);
        }
        let mut r = self.apply(t, catalog, &steps, &[], progress)?;
        r.refreshed = steps.iter().map(|s| s.name.clone()).collect();
        // The how-to texts are for new installs; these were in already.
        r.how_to_use.clear();
        Ok(r)
    }

    /// Installs a mod with its helpers, answering conflicts by switching the other mods off.
    pub fn install(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
        version: Option<&str>,
        progress: Progress,
    ) -> Result<Report> {
        let plan = self.plan_install(t, catalog, key, version)?;
        if let Some(why) = plan.blocked {
            return Err(Error::Invalid(why));
        }
        if let Some(c) = plan.conflicts.first() {
            return Err(Error::Conflict(format!(
                "{} and {} use the same file ({})",
                c.new_name, c.other_name, c.path
            )));
        }
        self.apply(t, catalog, &plan.steps, &[], progress)
    }

    /// Switches a mod on or off. Switching off a helper that others need switches those off too when
    /// `cascade` is set; otherwise it fails with a conflict naming them.
    pub fn set_enabled(
        &self,
        t: Target,
        key: &str,
        enabled: bool,
        cascade: bool,
        disable_first: &[String],
    ) -> Result<Report> {
        let (roots, mut state) = self.prepare(t)?;
        let mut report = Report::default();
        let mut tx = Tx::begin(
            &self.dirs,
            &t.install.id,
            if enabled { "enable" } else { "disable" },
        )?;
        for k in disable_first {
            if let Some(mut m) = state.mods.get(k).cloned().filter(|m| m.enabled) {
                report
                    .changed_files
                    .extend(toggle(&mut tx, &roots, &mut m, false)?);
                state.mods.insert(k.clone(), m);
            }
        }
        let mut m = state
            .mods
            .get(key)
            .cloned()
            .ok_or_else(|| Error::NotFound(key.into()))?;
        if m.installer.is_some() {
            return Err(Error::Invalid(format!(
                "{} was put in place by its own installer and cannot be switched off; remove it instead",
                m.name
            )));
        }
        if enabled {
            if let Some((p, _)) = state.provider(key) {
                return Err(Error::Conflict(format!(
                    "{} is on and brings its own {}; switch {} off to use {} on its own",
                    p.name, m.name, p.name, m.name
                )));
            }
            // Helpers it needs come on too, except one that a mod that is on brings its own copy of. A
            // mod that ran on such a copy brings that mod back when the helper itself is not there.
            let mut helpers: Vec<String> = m
                .requires
                .iter()
                .filter(|r| state.provider(r).is_none())
                .cloned()
                .collect();
            if let Some(h) = &m.host
                && !state.mods.contains_key(&h.helper)
            {
                helpers.push(h.key.clone());
            }
            for r in helpers {
                if let Some(mut dep) = state.mods.get(&r).cloned().filter(|d| !d.enabled) {
                    check_enable_conflicts(&state, &dep)?;
                    report
                        .changed_files
                        .extend(toggle(&mut tx, &roots, &mut dep, true)?);
                    state.mods.insert(r.clone(), dep);
                }
            }
            check_enable_conflicts(&state, &m)?;
        } else {
            // Mods on its copy of a helper go back to the helper itself when it is installed
            // (`settle` moves them and switches it on); the others go off with it.
            let dependents: Vec<String> = state
                .dependents(key)
                .iter()
                .filter(|d| d.enabled && !state.goes_back_to_helper(d, key))
                .map(|d| d.key.clone())
                .collect();
            if !dependents.is_empty() && !cascade {
                let names: Vec<String> = dependents
                    .iter()
                    .filter_map(|k| state.mods.get(k).map(|m| m.name.clone()))
                    .collect();
                return Err(Error::Conflict(format!("needed by: {}", names.join(", "))));
            }
            for d in dependents {
                let mut dm = state.mods[&d].clone();
                report
                    .changed_files
                    .extend(toggle(&mut tx, &roots, &mut dm, false)?);
                state.mods.insert(d, dm);
            }
        }
        report
            .changed_files
            .extend(toggle(&mut tx, &roots, &mut m, enabled)?);
        state.mods.insert(key.into(), m);
        settle(&mut tx, &self.dirs, &mut state, &roots, &mut report)?;
        tx.commit(&state)?;
        report
            .done
            .push(format!("{}:{key}", if enabled { "on" } else { "off" }));
        Ok(report)
    }

    /// Updates to `version` (default: newest). The same call with an older version is "restore previous".
    pub fn update(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
        version: Option<&str>,
        progress: Progress,
    ) -> Result<Report> {
        let plan = self.plan_install(t, catalog, key, version)?;
        if let Some(why) = plan.blocked {
            return Err(Error::Conflict(why));
        }
        self.apply(t, catalog, &plan.steps, &[], progress)
    }

    /// The version to go back to: the newest one older than the installed one.
    pub fn previous_version(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
    ) -> Result<Option<String>> {
        let state = self.state(t)?;
        let Some(m) = state.mods.get(key) else {
            return Ok(None);
        };
        let Some(cm) = catalog.get(key) else {
            return Ok(None);
        };
        Ok(cm
            .entry
            .versions
            .iter()
            .filter(|v| compare_versions(&v.version, &m.version) == std::cmp::Ordering::Less)
            .filter(|v| v.available || library::get(&self.dirs, key, &v.version).is_some())
            .max_by(|a, b| compare_versions(&a.version, &b.version))
            .map(|v| v.version.clone()))
    }

    /// Removes a mod: only files that still match what GTA VIsta put there; changed files go to backups.
    /// Files that were in the way are put back. Fails if other mods need it, unless `cascade`.
    pub fn uninstall(&self, t: Target, key: &str, cascade: bool) -> Result<Report> {
        let (roots, mut state) = self.prepare(t)?;
        let m = state
            .mods
            .get(key)
            .cloned()
            .ok_or_else(|| Error::NotFound(key.into()))?;
        // Mods that run on its copy of a helper go back to the helper when it is installed; the others
        // go with it.
        let moves_back = |d: &InstalledMod| state.goes_back_to_helper(d, key);
        let back: Vec<String> = state
            .dependents(key)
            .into_iter()
            .filter(|d| moves_back(d))
            .map(|d| d.key.clone())
            .collect();
        let dependents: Vec<String> = state
            .dependents(key)
            .into_iter()
            .filter(|d| !moves_back(d))
            .map(|d| d.key.clone())
            .collect();
        if !dependents.is_empty() && !cascade {
            let names: Vec<String> = dependents
                .iter()
                .filter_map(|k| state.mods.get(k).map(|m| m.name.clone()))
                .collect();
            return Err(Error::Conflict(format!("needed by: {}", names.join(", "))));
        }
        let mut report = Report::default();
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "uninstall")?;
        for k in &back {
            relocate(&mut tx, &self.dirs, &mut state, &roots, k, None)?;
            report.moved_back.push(state.mods[k].name.clone());
        }
        let mut extra_dirs = vec![];
        for k in dependents.iter().chain(std::iter::once(&key.to_string())) {
            let mm = if k == key {
                m.clone()
            } else {
                state.mods[k].clone()
            };
            report.changed_files.extend(remove_files(
                &mut tx,
                &self.dirs,
                &mut state,
                &roots,
                &mm,
                &HashSet::new(),
            )?);
            restore_backups(&mut tx, &self.dirs, &mut state, &roots, k)?;
            for mut x in mm.extras.clone() {
                crate::ini::apply(&mut tx, &roots, &mut x.ini, false)?;
                extra_dirs.push(x.dir);
            }
            state.mods.remove(k);
            for l in state.lists.iter_mut() {
                l.mods.retain(|x| x != k);
            }
            state.pinned.remove(k);
            report.done.push(format!("uninstall:{k}"));
        }
        settle(&mut tx, &self.dirs, &mut state, &roots, &mut report)?;
        if let Some(sm) = state.safe_mode.as_mut() {
            sm.ours.retain(|k| state.mods.contains_key(k));
        }
        tx.commit(&state)?;
        for d in extra_dirs {
            if let Err(e) = crate::extras::remove_extra_dir(&self.dirs, &d) {
                tracing::warn!("could not remove an extra's folder: {e}");
            }
        }
        Ok(report)
    }

    // ----- manually placed files -------------------------------------------------------------------

    /// Manually placed mods, top-level VISE scripts and plugins, and known proxy loaders.
    pub fn foreign(&self, t: Target) -> Result<Vec<ForeignFile>> {
        let state = self.state(t)?;
        Ok(manual_files(t, &state)?
            .into_iter()
            .map(|(tp, file)| {
                let path = tp.to_string();
                let off_for = state
                    .foreign_off_for
                    .iter()
                    .find(|(p, _)| p.eq_ignore_ascii_case(&path))
                    .and_then(|(_, by)| state.mods.get(by))
                    .map(|m| m.name.clone());
                ForeignFile {
                    path,
                    name: tp.file_name().to_string(),
                    enabled: file.enabled,
                    size: file.size,
                    off_for,
                }
            })
            .collect())
    }

    /// Switches a manually placed file on or off by renaming it to/from `.off`.
    pub fn set_foreign_enabled(&self, t: Target, path: &str, enabled: bool) -> Result<()> {
        let (roots, mut state) = self.prepare(t)?;
        let tp = TokenPath::parse(path)?;
        let file = manual_files(t, &state)?.remove(&tp).ok_or_else(|| {
            Error::Invalid(format!("{path} is not a mod file GTA VIsta may touch"))
        })?;
        let held = state
            .foreign_off_for
            .iter()
            .find(|(p, _)| p.eq_ignore_ascii_case(&tp.to_string()))
            .map(|(p, by)| (p.clone(), by.clone()));
        if let Some((p, by)) = held {
            match state.mods.get(&by).filter(|m| m.enabled) {
                Some(m) if enabled => {
                    return Err(Error::Conflict(format!(
                        "{} is on and brings its own {}; switch {} off to use this one",
                        m.name,
                        tp.file_name(),
                        m.name
                    )));
                }
                // Switched by hand from now on.
                _ => {
                    state.foreign_off_for.remove(&p);
                }
            }
        }
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "foreign")?;
        if enabled && !file.enabled {
            tx.mv(&file.disk, &tp.resolve(&roots))?;
            state.foreign_disabled.retain(|p| lower(p) != lower(&tp));
        } else if !enabled && file.enabled {
            tx.mv(&file.disk, &off_path(&file.disk))?;
            if !state
                .foreign_disabled
                .iter()
                .any(|p| lower(p) == lower(&tp))
            {
                state.foreign_disabled.push(tp);
            }
        }
        tx.commit(&state)
    }

    // ----- safe mode --------------------------------------------------------------------------------

    /// "Play without mods": switches every mod off (ours and manually placed) and remembers which.
    pub fn safe_mode_on(&self, t: Target) -> Result<SafeMode> {
        let (roots, mut state) = self.prepare(t)?;
        if let Some(sm) = &state.safe_mode {
            return Ok(sm.clone());
        }
        let foreign = manual_files(t, &state)?;
        let mut sm = SafeMode {
            since: now(),
            ..Default::default()
        };
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "safe_mode_on")?;
        let keys: Vec<String> = state
            .mods
            .values()
            .filter(|m| m.enabled)
            .map(|m| m.key.clone())
            .collect();
        for k in keys {
            let mut m = state.mods[&k].clone();
            toggle(&mut tx, &roots, &mut m, false)?;
            state.mods.insert(k.clone(), m);
            sm.ours.push(k);
        }
        for (tp, file) in foreign {
            if file.enabled {
                tx.mv(&file.disk, &off_path(&file.disk))?;
                sm.foreign.push(tp);
            }
        }
        state.safe_mode = Some(sm.clone());
        tx.commit(&state)?;
        Ok(sm)
    }

    /// Switches back on what safe mode switched off.
    pub fn safe_mode_off(&self, t: Target) -> Result<()> {
        let (roots, mut state) = self.prepare(t)?;
        let Some(sm) = state.safe_mode.clone() else {
            return Ok(());
        };
        let foreign = manual_files(t, &state)?;
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "safe_mode_off")?;
        for k in &sm.ours {
            if let Some(mut m) = state.mods.get(k).cloned().filter(|m| !m.enabled) {
                toggle(&mut tx, &roots, &mut m, true)?;
                state.mods.insert(k.clone(), m);
            }
        }
        for tp in &sm.foreign {
            if let Some(file) = foreign.get(tp).filter(|f| !f.enabled) {
                tx.mv(&file.disk, &tp.resolve(&roots))?;
            }
        }
        state.safe_mode = None;
        settle(
            &mut tx,
            &self.dirs,
            &mut state,
            &roots,
            &mut Report::default(),
        )?;
        tx.commit(&state)
    }

    // ----- repair ----------------------------------------------------------------------------------

    /// Finishes or undoes an interrupted change, then compares the state with the disk.
    pub fn repair(&self, t: Target) -> Result<RepairReport> {
        ownership::check_target(t)?;
        let recovery = tx::recover(&self.dirs, &t.install.id)?;
        let state = self.state(t)?;
        let roots = t.roots();
        let roots_missing = !t.install.exe.is_file();
        let mut problems = vec![];
        if !roots_missing {
            for m in state.mods.values() {
                for f in &m.files {
                    let p = current_copy(&self.dirs, &state, &roots, m, f);
                    let kind = if !p.exists() {
                        Some(ProblemKind::Missing)
                    } else if m.keep_on_update.iter().any(|k| lower(k) == lower(&f.path)) {
                        None
                    } else if sha256_file(&p).ok().as_deref() != Some(f.sha256.as_str()) {
                        Some(ProblemKind::Changed)
                    } else {
                        None
                    };
                    if let Some(kind) = kind {
                        problems.push(Problem {
                            key: m.key.clone(),
                            name: m.name.clone(),
                            path: f.path.to_string(),
                            kind,
                        });
                    }
                }
            }
        }
        Ok(RepairReport {
            recovery,
            problems,
            roots_missing,
        })
    }

    /// Puts back missing files of a mod from the library (downloading again if needed).
    pub fn fix(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
        progress: Progress,
    ) -> Result<Report> {
        let (roots, mut state) = self.prepare(t)?;
        let m = state
            .mods
            .get(key)
            .cloned()
            .ok_or_else(|| Error::NotFound(key.into()))?;
        let item = match library::get(&self.dirs, key, &m.version) {
            Some(i) => i,
            None => {
                let cm = catalog
                    .get(key)
                    .ok_or_else(|| Error::NotFound(key.into()))?;
                let v = cm
                    .entry
                    .version(&m.version)
                    .ok_or_else(|| Error::NotFound(format!("{key} {}", m.version)))?;
                library::ensure(
                    self.http.as_ref(),
                    &self.dirs,
                    key,
                    &m.version,
                    &v.asset,
                    progress,
                )?
            }
        };
        let mut report = Report::default();
        self.guard(t)?;
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "fix")?;
        let mut updated = m.clone();
        for f in updated.files.iter_mut() {
            let p = current_copy(&self.dirs, &state, &roots, &m, f);
            if p.exists() {
                continue;
            }
            // A copy GTA VIsta set aside by mistake as someone else's file (an earlier clash over a
            // shared name such as `ViceHook.dll`): it is this mod's own, so it goes back.
            let found = state.backups.iter().position(|b| {
                b.sha256 == f.sha256
                    && (lower(&b.original) == lower(&f.path)
                        || lower(&b.original) == format!("{}.off", lower(&f.path)))
            });
            if let Some(i) = found {
                let b = state.backups.remove(i);
                let src = self
                    .dirs
                    .backups()
                    .join(&state.install_id)
                    .join(b.stored.replace('/', std::path::MAIN_SEPARATOR_STR));
                if src.exists() {
                    tx.mv(&src, &p)?;
                    report.done.push(format!("restored:{}", f.path));
                    continue;
                }
            }
            if !f.from.is_empty() {
                let src = item.file(&f.from);
                if let Some(parent) = p.parent() {
                    for d in tx.mkdirs(parent)? {
                        if let Some(tp) = to_token(&roots, &d) {
                            state.created_dirs.push(tp);
                        }
                    }
                }
                tx.copy(&src, &p)?;
                f.sha256 = item
                    .meta
                    .file_hashes
                    .get(&f.from)
                    .cloned()
                    .unwrap_or_default();
                report.done.push(format!("restored:{}", f.path));
            }
        }
        state.mods.insert(key.into(), updated);
        tx.commit(&state)?;
        Ok(report)
    }

    // ----- mod lists ------------------------------------------------------------------------------

    /// The install's mod lists; the active one shows what is on now.
    pub fn lists(&self, t: Target) -> Result<crate::lists::ListsView> {
        Ok(crate::lists::view(&self.state(t)?))
    }

    /// Saves a list: `mods` given, or what is on right now. Changes no files.
    pub fn save_list(
        &self,
        t: Target,
        name: &str,
        mods: Option<Vec<String>>,
    ) -> Result<crate::lists::ListsView> {
        let name = crate::lists::check_name(name)?;
        let mut state = self.state(t)?; // no files change: fine while the game runs
        let mods = mods.unwrap_or_else(|| crate::lists::current(&state));
        Self::keep_active_list(&mut state);
        match state.lists.iter_mut().find(|l| l.name == name) {
            Some(l) => l.mods = mods,
            None => state.lists.push(crate::lists::ModList { name, mods }),
        }
        state.save(&self.dirs)?;
        Ok(crate::lists::view(&state))
    }

    pub fn rename_list(&self, t: Target, from: &str, to: &str) -> Result<crate::lists::ListsView> {
        let to = crate::lists::check_name(to)?;
        let mut state = self.state(t)?;
        Self::keep_active_list(&mut state);
        if state.lists.iter().any(|l| l.name == to) {
            return Err(Error::Conflict(format!(
                "there is already a list called {to}"
            )));
        }
        let l = state
            .lists
            .iter_mut()
            .find(|l| l.name == from)
            .ok_or_else(|| Error::NotFound(from.into()))?;
        l.name = to.clone();
        if crate::lists::active_name(&state) == from {
            state.active_list = Some(to);
        }
        state.save(&self.dirs)?;
        Ok(crate::lists::view(&state))
    }

    /// Deletes a list (not the active one; switch first). Mods stay installed.
    pub fn delete_list(&self, t: Target, name: &str) -> Result<crate::lists::ListsView> {
        let mut state = self.state(t)?;
        if crate::lists::active_name(&state) == name {
            return Err(Error::Invalid(
                "switch to another list before deleting this one".into(),
            ));
        }
        state.lists.retain(|l| l.name != name);
        state.save(&self.dirs)?;
        Ok(crate::lists::view(&state))
    }

    /// Keeps a mod at its version (no updates offered) or offers updates again. Changes no files.
    pub fn set_pinned(&self, t: Target, key: &str, pinned: bool) -> Result<()> {
        let mut state = self.state(t)?;
        if !state.mods.contains_key(key) {
            return Err(Error::NotFound(key.into()));
        }
        if pinned {
            state.pinned.insert(key.into());
        } else {
            state.pinned.remove(key);
        }
        state.save(&self.dirs)
    }

    /// Stores what is on now in the active list, so switching back restores it.
    fn keep_active_list(state: &mut InstallState) {
        let active = crate::lists::active_name(state);
        let now = crate::lists::current(state);
        match state.lists.iter_mut().find(|l| l.name == active) {
            Some(l) => l.mods = now,
            None => state.lists.insert(
                0,
                crate::lists::ModList {
                    name: active,
                    mods: now,
                },
            ),
        }
    }

    /// Switches to a list: its mods (and the helpers they need) on, every other switchable mod off.
    /// Mods in the list that are not installed are reported as `missing:<key>`.
    pub fn switch_list(&self, t: Target, name: &str) -> Result<Report> {
        let (roots, mut state) = self.prepare(t)?;
        if state.safe_mode.is_some() {
            return Err(Error::Invalid(
                "\"Play without mods\" is on; switch it off first".into(),
            ));
        }
        Self::keep_active_list(&mut state);
        let list = state
            .lists
            .iter()
            .find(|l| l.name == name)
            .cloned()
            .ok_or_else(|| Error::NotFound(name.into()))?;
        let mut report = Report::default();
        // What must be on: the list's mods and, recursively, what they need.
        let mut want: Vec<String> = vec![];
        let mut todo: Vec<String> = list.mods.clone();
        while let Some(k) = todo.pop() {
            if want.contains(&k) {
                continue;
            }
            match state.mods.get(&k) {
                Some(m) => {
                    todo.extend(m.requires.iter().cloned());
                    want.push(k);
                }
                // A helper that is not installed, but that an installed mod brings a copy of.
                None => match state
                    .mods
                    .values()
                    .find(|p| p.provides.iter().any(|x| x.key == k))
                {
                    Some(p) => todo.push(p.key.clone()),
                    None => report.done.push(format!("missing:{k}")),
                },
            }
        }
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "switch_list")?;
        let keys: Vec<String> = crate::lists::switchable(&state)
            .map(|m| m.key.clone())
            .collect();
        for k in keys.iter().filter(|k| !want.contains(k)) {
            let mut m = state.mods[k].clone();
            if m.enabled {
                report
                    .changed_files
                    .extend(toggle(&mut tx, &roots, &mut m, false)?);
                report.done.push(format!("off:{k}"));
                state.mods.insert(k.clone(), m);
            }
        }
        for k in &want {
            let mut m = state.mods[k].clone();
            if !m.enabled {
                check_enable_conflicts(&state, &m)?;
                report
                    .changed_files
                    .extend(toggle(&mut tx, &roots, &mut m, true)?);
                report.done.push(format!("on:{k}"));
                state.mods.insert(k.clone(), m);
            }
        }
        state.active_list = Some(name.to_string());
        settle(&mut tx, &self.dirs, &mut state, &roots, &mut report)?;
        tx.commit(&state)?;
        Ok(report)
    }

    /// One of a mod's programs, ready to start: only a file GTA VIsta placed for that mod, while the
    /// mod is on, and only if it is still the exact file that was placed.
    pub fn program(&self, t: Target, key: &str, index: usize) -> Result<RunProgram> {
        let roots = self.check_roots(t)?;
        let state = self.state(t)?;
        let m = state
            .mods
            .get(key)
            .ok_or_else(|| Error::NotFound(key.into()))?;
        if !m.enabled {
            return Err(Error::Invalid(format!("{} is switched off", m.name)));
        }
        let p = m
            .programs
            .get(index)
            .ok_or_else(|| Error::NotFound(format!("program {index} of {key}")))?;
        let f = m
            .files
            .iter()
            .find(|f| f.path == p.path)
            .ok_or_else(|| Error::NotFound(p.path.to_string()))?;
        let path = p.path.resolve(&roots);
        if !crate::archive::is_program(&path.to_string_lossy()) || sha256_file(&path)? != f.sha256 {
            return Err(Error::Invalid(format!(
                "{} changed since GTA VIsta placed it; repair or reinstall {} first",
                p.path, m.name
            )));
        }
        Ok(RunProgram { path, args: vec![] })
    }

    /// The installer of a mod that its own installer puts in place, from GTA VIsta's checked library
    /// copy: to install (`uninstall` false, the version in the catalog) or to take it out.
    pub fn installer(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
        uninstall: bool,
    ) -> Result<RunProgram> {
        let state = self.state(t)?;
        let m = state
            .mods
            .get(key)
            .ok_or_else(|| Error::NotFound(key.into()))?;
        let rec = m
            .installer
            .as_ref()
            .ok_or_else(|| Error::Invalid(format!("{} has no installer", m.name)))?;
        let item = library::get(&self.dirs, key, &m.version)
            .ok_or_else(|| Error::NotFound(format!("the download of {} {}", m.name, m.version)))?;
        let path = item.file(&rec.file);
        let want = item
            .meta
            .file_hashes
            .get(&rec.file)
            .cloned()
            .unwrap_or_default();
        if !archive_is_program(&rec.file) || want.is_empty() || sha256_file(&path)? != want {
            return Err(Error::Invalid(format!(
                "the installer of {} is not the file GTA VIsta checked",
                m.name
            )));
        }
        let args = if uninstall {
            rec.uninstall_args.clone()
        } else {
            catalog
                .get(key)
                .and_then(|cm| cm.entry.version(&m.version))
                .and_then(|v| v.installer.as_ref())
                .map(|i| i.install_args.clone())
                .unwrap_or_default()
        };
        Ok(RunProgram { path, args })
    }

    /// Where the "Play" button should point: the build's own launcher when known.
    pub fn play_target(&self, t: Target) -> Option<PathBuf> {
        let play = t.build.play.as_ref()?;
        let roots = t.roots();
        let p = crate::paths::expand_build_template(&play.path, &roots.exe, &roots.root);
        p.is_file().then_some(p)
    }
}

fn archive_is_program(p: &str) -> bool {
    crate::archive::is_program(p)
}

/// The targets a version will claim, known before download: claimed files and literal `to` paths.
fn claimed_targets(cm: &CatalogMod, version: &str, state: &InstallState) -> Vec<String> {
    let mut out: Vec<String> = cm
        .entry
        .claims
        .files
        .iter()
        .filter_map(|c| TokenPath::parse(c).ok())
        .map(|t| lower(&t))
        .collect();
    if let Some(v) = cm.entry.version(version) {
        for r in &v.install {
            if let Ok(tp) = TokenPath::parse(&r.to)
                && !tp.is_dir()
            {
                out.push(lower(&tp));
            }
        }
    }
    // A mod already installed also claims what it has on disk.
    if let Some(m) = state.mods.get(&cm.key) {
        out.extend(m.claims.iter().map(lower));
    }
    out.sort();
    out.dedup();
    out
}

fn check_enable_conflicts(state: &InstallState, m: &InstalledMod) -> Result<()> {
    let mine: HashSet<String> = m
        .claims
        .iter()
        .map(lower)
        .chain(m.files.iter().map(|f| lower(&f.path)))
        .collect();
    for other in state.mods.values().filter(|o| o.enabled && o.key != m.key) {
        let clash = other
            .claims
            .iter()
            .map(lower)
            .chain(other.files.iter().map(|f| lower(&f.path)))
            .find(|p| mine.contains(p));
        if let Some(p) = clash {
            return Err(Error::Conflict(format!(
                "{} and {} use the same file ({p})",
                m.name, other.name
            )));
        }
    }
    Ok(())
}

/// Where a mod's own copy of a file is now: the name itself while the mod is on; while it is off,
/// `.off`, or its parked copy when `.off` holds another mod's copy (or is missing and a parked one exists).
fn current_copy(
    dirs: &DataDirs,
    state: &InstallState,
    roots: &Roots,
    m: &InstalledMod,
    f: &FileRecord,
) -> PathBuf {
    let on = f.path.resolve(roots);
    if m.enabled {
        return on;
    }
    let off = off_path(&on);
    let parked = parked_path(dirs, &state.install_id, &m.key, &f.path);
    if parked.exists() || (off.exists() && off_taken_by_other(state, m, f, &off)) {
        parked
    } else {
        off
    }
}

/// Whether the `.off` file at `off` is another switched-off mod's copy rather than `m`'s.
fn off_taken_by_other(state: &InstallState, m: &InstalledMod, f: &FileRecord, off: &Path) -> bool {
    let others: Vec<&FileRecord> = state
        .mods
        .values()
        .filter(|o| o.key != m.key && !o.enabled)
        .flat_map(|o| o.files.iter())
        .filter(|g| lower(&g.path) == lower(&f.path))
        .collect();
    if others.is_empty() {
        return false;
    }
    let sha = sha256_file(off).ok();
    sha.as_deref() != Some(f.sha256.as_str())
}

/// Renames a mod's files to/from `.off`, checking each file's hash. Returns files left alone.
fn toggle(tx: &mut Tx, roots: &Roots, m: &mut InstalledMod, enable: bool) -> Result<Vec<String>> {
    let mut skipped = vec![];
    // A mod its own installer put in place cannot be switched; it stays as it is.
    if m.enabled == enable || m.installer.is_some() {
        return Ok(skipped);
    }
    if !enable {
        crate::ini::apply(tx, roots, &mut m.ini, false)?;
    }
    for f in &m.files {
        let on = f.path.resolve(roots);
        let off = off_path(&on);
        // When `.off` holds another mod's copy of the same file, this mod's copy is parked instead.
        let parked = tx.parked(&m.key, &f.path);
        let keep = m.keep_on_update.iter().any(|k| lower(k) == lower(&f.path));
        let ours = |p: &Path| -> Result<bool> { Ok(keep || sha256_file(p)? == f.sha256) };
        if enable {
            let from = if off.exists() && ours(&off)? {
                Some(off)
            } else if parked.exists() {
                Some(parked)
            } else {
                None
            };
            let Some(from) = from else {
                if !on.exists() {
                    skipped.push(f.path.to_string());
                }
                continue;
            };
            if !ours(&from)? || on.exists() {
                skipped.push(f.path.to_string());
                continue;
            }
            tx.mv(&from, &on)?;
        } else {
            if !on.exists() {
                if !off.exists() && !parked.exists() {
                    skipped.push(f.path.to_string());
                }
                continue;
            }
            let to = if off.exists() { parked } else { off };
            if !ours(&on)? || to.exists() {
                skipped.push(f.path.to_string());
                continue;
            }
            tx.mv(&on, &to)?;
        }
    }
    if enable {
        crate::ini::apply(tx, roots, &mut m.ini, true)?;
    }
    m.enabled = enable;
    m.off_for = None;
    Ok(skipped)
}

/// Removes a mod's files (into the trash), except `keep`. Files whose hash changed go to backups.
fn remove_files(
    tx: &mut Tx,
    dirs: &DataDirs,
    state: &mut InstallState,
    roots: &Roots,
    m: &InstalledMod,
    keep: &HashSet<String>,
) -> Result<Vec<String>> {
    let mut changed = vec![];
    let mut ini = m.ini.clone();
    crate::ini::apply(tx, roots, &mut ini, false)?;
    for f in &m.files {
        if keep.contains(&lower(&f.path)) {
            continue;
        }
        let on = f.path.resolve(roots);
        let rel = format!(
            "{}{}",
            if f.path.root == RootToken::Exe {
                "exe/"
            } else {
                "mods/"
            },
            f.path.rel
        );
        // A copy parked because `.off` was taken is only ever this mod's.
        let parked = tx.parked(&m.key, &f.path);
        if parked.exists() {
            tx.trash(&parked, &format!("parked/{rel}"))?;
            continue;
        }
        // Where this mod's file should be first, then the other name (a changed file that could not be
        // renamed) unless another mod holds that name and the file is not this mod's copy.
        let held_by_other = |p: &Path, at_on: bool| {
            let others: Vec<&FileRecord> = state
                .mods
                .values()
                .filter(|o| o.key != m.key && o.enabled == at_on)
                .flat_map(|o| o.files.iter())
                .filter(|g| lower(&g.path) == lower(&f.path))
                .collect();
            if others.is_empty() {
                return false;
            }
            // Ours only when it has our hash and no other owner's.
            let sha = sha256_file(p).ok();
            sha.as_deref() != Some(f.sha256.as_str())
                || others
                    .iter()
                    .any(|g| Some(g.sha256.as_str()) == sha.as_deref())
        };
        let candidates = if m.enabled {
            [(on.clone(), true), (off_path(&on), false)]
        } else {
            [(off_path(&on), false), (on.clone(), true)]
        };
        let Some(p) = candidates
            .into_iter()
            .find(|(p, at_on)| p.exists() && !held_by_other(p, *at_on))
            .map(|(p, _)| p)
        else {
            continue;
        };
        if sha256_file(&p)? == f.sha256 {
            tx.trash(&p, &rel)?;
        } else {
            let stored = format!("changed/{}/{}", tx.id(), rel);
            let dest = dirs
                .backups()
                .join(&state.install_id)
                .join(stored.replace('/', std::path::MAIN_SEPARATOR_STR));
            tx.mv(&p, &dest)?;
            changed.push(f.path.to_string());
        }
    }
    Ok(changed)
}

/// Puts back the files a mod's install moved aside.
fn restore_backups(
    tx: &mut Tx,
    dirs: &DataDirs,
    state: &mut InstallState,
    roots: &Roots,
    key: &str,
) -> Result<()> {
    let mine: Vec<BackupRecord> = state
        .backups
        .iter()
        .filter(|b| b.for_mod == key)
        .cloned()
        .collect();
    for b in mine {
        let src = dirs
            .backups()
            .join(&state.install_id)
            .join(b.stored.replace('/', std::path::MAIN_SEPARATOR_STR));
        let dst = b.original.resolve(roots);
        if src.exists() && !dst.exists() {
            if let Some(parent) = dst.parent() {
                tx.mkdirs(parent)?;
            }
            tx.mv(&src, &dst)?;
            state.backups.retain(|x| x != &b);
        }
    }
    Ok(())
}

/// Removes folders GTA VIsta created that are now empty, deepest first.
fn remove_empty_dirs(tx: &mut Tx, state: &mut InstallState, roots: &Roots) -> Result<()> {
    let mut dirs = state.created_dirs.clone();
    dirs.sort_by_key(|d| {
        std::cmp::Reverse((
            d.root == RootToken::Mods,
            d.rel.matches('/').count(),
            d.rel.len(),
        ))
    });
    // Folders under {mods} before {mods} itself, and {mods} before folders under {exe} that contain it.
    dirs.sort_by_key(|d| std::cmp::Reverse(d.resolve(roots).components().count()));
    for d in dirs {
        let p = d.resolve(roots);
        if !p.exists() || tx.rmdir_if_empty(&p)? {
            state.created_dirs.retain(|x| x != &d);
        }
    }
    Ok(())
}

/// Copies one version's files into the build and returns its state record.
#[allow(clippy::too_many_arguments)]
fn deploy(
    tx: &mut Tx,
    dirs: &DataDirs,
    state: &mut InstallState,
    roots: &Roots,
    build: &BuildDef,
    cm: &CatalogMod,
    v: &ModVersion,
    item: &Item,
    enabled: bool,
    keep: &HashSet<String>,
    report: &mut Report,
) -> Result<InstalledMod> {
    if let Some(i) = &v.installer {
        if !item.file(&i.file).is_file() {
            return Err(Error::Invalid(format!(
                "the installer of {} is not in its download",
                cm.entry.name
            )));
        }
        let mut m = record(cm, v, enabled, vec![], vec![]);
        m.installer = Some(InstallerRecord {
            file: i.file.clone(),
            uninstall_args: i.uninstall_args.clone(),
            uninstall_help: i.uninstall_help.clone(),
        });
        // Only its installer knows what it changes: there is nothing to switch off.
        m.enabled = true;
        return Ok(m);
    }
    let (rules_used, mut claims): (Vec<_>, Vec<TokenPath>) = if v.install.is_empty() {
        let g = guess(&item.meta.entries);
        if g.uncertain {
            return Err(Error::Invalid(format!(
                "could not work out where the files of {} go",
                cm.entry.name
            )));
        }
        (
            g.rules,
            g.claims
                .iter()
                .filter_map(|c| TokenPath::parse(c).ok())
                .collect(),
        )
    } else {
        (v.install.clone(), vec![])
    };
    claims.extend(
        cm.entry
            .claims
            .files
            .iter()
            .filter_map(|c| TokenPath::parse(c).ok()),
    );
    let placements: Vec<Placement> = rules::plan(&rules_used, &item.meta.entries)?;
    if !build.exe_files && placements.iter().any(|p| p.to.root == RootToken::Exe) {
        return Err(Error::Invalid(format!(
            "{} needs files beside the game, which is not possible with {}",
            cm.entry.name, build.name
        )));
    }
    let mut files = vec![];
    for p in &placements {
        // Another installed mod may own this path while it is switched off (its file is `.off`); then the
        // name without `.off` is free. Two mods can never sit on the same name at the same time.
        let other_owners: Vec<&InstalledMod> = state
            .mods
            .values()
            .filter(|m| m.key != cm.key && m.files.iter().any(|f| lower(&f.path) == lower(&p.to)))
            .collect();
        if let Some(owner) = other_owners.iter().find(|o| o.enabled == enabled) {
            return Err(Error::Conflict(format!(
                "{} and {} use the same file ({})",
                cm.entry.name, owner.name, p.to
            )));
        }
        let owned_on = other_owners.iter().any(|o| o.enabled);
        let owned_off = other_owners.iter().any(|o| !o.enabled);
        let on = p.to.resolve(roots);
        let dst = if enabled {
            on.clone()
        } else if owned_off && off_path(&on).exists() {
            tx.parked(&cm.key, &p.to)
        } else {
            off_path(&on)
        };
        let hash = item
            .meta
            .file_hashes
            .get(&p.from)
            .cloned()
            .unwrap_or_default();
        let size = item
            .meta
            .entries
            .iter()
            .find(|e| e.path == p.from)
            .map(|e| e.size)
            .unwrap_or(0);

        if keep.contains(&lower(&p.to)) && (on.exists() || off_path(&on).exists()) {
            // A settings file kept from the previous version: leave it, record what is there.
            let existing = if on.exists() {
                on.clone()
            } else {
                off_path(&on)
            };
            files.push(FileRecord {
                path: p.to.clone(),
                from: p.from.clone(),
                sha256: sha256_file(&existing)?,
                size,
            });
            continue;
        }
        // Something already there that is not ours: set it aside, to be put back on uninstall.
        for (existing, owned) in [(on.clone(), owned_on), (off_path(&on), owned_off)] {
            if existing.exists() && !owned {
                let actual_rel = if existing == on {
                    p.to.clone()
                } else {
                    TokenPath {
                        root: p.to.root,
                        rel: format!("{}.off", p.to.rel),
                    }
                };
                let stored = format!(
                    "foreign/{}/{}{}",
                    tx.id(),
                    if p.to.root == RootToken::Exe {
                        "exe/"
                    } else {
                        "mods/"
                    },
                    actual_rel.rel
                );
                let sha = sha256_file(&existing)?;
                // A switched-off mod's own copy left under the name (an earlier clash over a shared
                // name): it goes to that mod's parked place, not to the backups.
                let parked_owner = other_owners
                    .iter()
                    .filter(|o| !o.enabled)
                    .find(|o| {
                        o.files
                            .iter()
                            .any(|g| lower(&g.path) == lower(&p.to) && g.sha256 == sha)
                            && !parked_path(dirs, &state.install_id, &o.key, &p.to).exists()
                    })
                    .map(|o| o.key.clone());
                if let Some(owner) = parked_owner {
                    tx.mv(&existing, &tx.parked(&owner, &p.to))?;
                    continue;
                }
                let dest = dirs
                    .backups()
                    .join(&state.install_id)
                    .join(stored.replace('/', std::path::MAIN_SEPARATOR_STR));
                tx.mv(&existing, &dest)?;
                state.backups.push(BackupRecord {
                    original: actual_rel.clone(),
                    stored,
                    sha256: sha,
                    for_mod: cm.key.clone(),
                });
                state.foreign_disabled.retain(|x| lower(x) != lower(&p.to));
                report.backed_up.push(actual_rel.to_string());
            }
        }
        if let Some(parent) = dst.parent() {
            for d in tx.mkdirs(parent)? {
                if let Some(tp) = to_token(roots, &d) {
                    state.created_dirs.push(tp);
                }
            }
        }
        tx.copy(&item.file(&p.from), &dst)?;
        files.push(FileRecord {
            path: p.to.clone(),
            from: p.from.clone(),
            sha256: hash,
            size,
        });
    }
    claims.sort();
    claims.dedup();
    let mut m = record(cm, v, enabled, files, claims);
    m.programs = v
        .launch
        .iter()
        .filter_map(|l| {
            m.files
                .iter()
                .find(|f| f.from.eq_ignore_ascii_case(&l.from))
                .map(|f| ProgramRecord {
                    label: l.label.clone(),
                    path: f.path.clone(),
                })
        })
        .collect();
    m.ini = v
        .ini
        .iter()
        .filter_map(|s| {
            Some(IniRecord {
                file: TokenPath::parse(&s.file).ok()?,
                section: s.section.clone(),
                key: s.key.clone(),
                value: s.value.clone(),
                previous: None,
                applied: false,
            })
        })
        .collect();
    if enabled {
        crate::ini::apply(tx, roots, &mut m.ini, true)?;
    }
    Ok(m)
}

/// The state record of a mod about to be placed (files and claims already worked out).
fn record(
    cm: &CatalogMod,
    v: &ModVersion,
    enabled: bool,
    files: Vec<FileRecord>,
    claims: Vec<TokenPath>,
) -> InstalledMod {
    let requires = cm
        .entry
        .requires
        .iter()
        .map(|r| helper_key(&cm.source_id, &r.id))
        .collect::<Vec<_>>();
    let mut how = BTreeMap::new();
    for lang in ["en", "nl"] {
        let s = localized(&cm.entry.how_to_use, lang);
        if !s.is_empty() {
            how.insert(lang.to_string(), s.to_string());
        }
    }
    InstalledMod {
        key: cm.key.clone(),
        id: cm.entry.id.clone(),
        name: cm.entry.name.clone(),
        source: cm.source_id.clone(),
        version: v.version.clone(),
        enabled,
        kind: cm.entry.kind,
        files,
        claims,
        requires,
        keep_on_update: v
            .keep_on_update
            .iter()
            .filter_map(|k| TokenPath::parse(k).ok())
            .collect(),
        installed_at: now(),
        how_to_use: how,
        programs: vec![],
        installer: None,
        ini: vec![],
        extras: vec![],
        off_for: None,
        spec: Some(version_spec(v)),
        provides: v
            .provides
            .iter()
            .filter_map(|p| {
                Some(ProvideRecord {
                    key: helper_key(&cm.source_id, &p.id),
                    version: p.version.clone(),
                    plugins: TokenPath::parse(&p.plugins).ok().filter(|t| t.is_dir())?,
                    files: vec![],
                })
            })
            .collect(),
        host: None,
    }
}

/// A copy of a helper that a mod brings, for planning.
struct StandIn {
    helper: String,
    version: String,
    host: String,
}

/// The copies of helpers that mods that are on bring.
fn state_stand_ins(state: &InstallState) -> Vec<StandIn> {
    state
        .mods
        .values()
        .filter(|m| m.enabled)
        .flat_map(|m| {
            m.provides.iter().map(|p| StandIn {
                helper: p.key.clone(),
                version: p.version.clone(),
                host: m.name.clone(),
            })
        })
        .collect()
}

/// The files in the mods folder of each helper `m` brings its own copy of, from the helper's claims.
fn provide_files(m: &mut InstalledMod, catalog: &Catalog) {
    for p in &mut m.provides {
        if let Some(h) = catalog.get(&p.key) {
            p.files = h
                .entry
                .claims
                .files
                .iter()
                .filter_map(|f| TokenPath::parse(f).ok())
                .filter(|f| f.root == RootToken::Mods)
                .collect();
        }
    }
}

/// Fingerprint of what decides where a version's files go: its rules, the files kept on update and
/// the helpers it brings a copy of.
fn version_spec(v: &ModVersion) -> String {
    let bytes =
        serde_json::to_vec(&(&v.install, &v.keep_on_update, &v.provides)).unwrap_or_default();
    crate::crypto::sha256_bytes(&bytes)
}

/// The key of helper `id` as `requires` holds it for a mod from `source`.
fn helper_key(source: &str, id: &str) -> String {
    if source == crate::catalog::OFFICIAL_ID {
        id.to_string()
    } else {
        format!("{source}/{id}")
    }
}

// ----- mods that run on another mod's copy of a helper ---------------------------------------------
//
// VISE brings a ViceHook of its own. While VISE is on, the ViceHook mods that are on run on it: their
// files for `{mods}` move to VISE's plugins folder, and ViceHook itself stays off, since only one
// `ViceHook.dll` can run in the game. Once VISE goes, they move back and ViceHook comes on again.

/// Whether a mod with these files can move to a plugins folder. A `.dll` straight in the mods folder is
/// loaded by the build itself, not by the helper, so a mod with one stays where it is.
fn movable<'a>(mut files: impl Iterator<Item = &'a TokenPath>) -> bool {
    !files.any(|p| {
        p.root == RootToken::Mods && !p.rel.contains('/') && p.rel.to_lowercase().ends_with(".dll")
    })
}

/// The copy of a helper a mod should run on now: one that a mod that is on brings, of a helper this mod
/// needs. `None`: it runs on the helper itself.
fn wanted_host(state: &InstallState, m: &InstalledMod) -> Option<HostRecord> {
    // A mod already on a copy was movable when it moved; its files are no longer in the mods folder.
    if m.installer.is_some()
        || (m.host.is_none()
            && (!m.files.iter().any(|f| f.path.root == RootToken::Mods)
                || !movable(m.files.iter().map(|f| &f.path))))
    {
        return None;
    }
    m.requires.iter().find_map(|r| {
        let (p, pr) = state.provider(r)?;
        (p.key != m.key).then(|| HostRecord {
            key: p.key.clone(),
            helper: r.clone(),
            plugins: pr.plugins.clone(),
            files: vec![],
        })
    })
}

/// `p` moved from folder `from` to folder `to`, when it lies in `from`.
fn rebase(p: &TokenPath, from: &TokenPath, to: &TokenPath) -> Option<TokenPath> {
    if p.root != from.root {
        return None;
    }
    let rest = p.rel.strip_prefix(from.rel.as_str())?;
    if rest.is_empty() {
        return None;
    }
    Some(TokenPath {
        root: to.root,
        rel: format!("{}{rest}", to.rel),
    })
}

/// Moves a mod's files onto a host's plugins folder (`to`), or back to the mods folder (`None`), whether
/// the mod is on or off. A file of someone else's in the way is set aside, to be put back when the mod
/// goes; a file of another mod there is a conflict.
fn relocate(
    tx: &mut Tx,
    dirs: &DataDirs,
    state: &mut InstallState,
    roots: &Roots,
    key: &str,
    to: Option<HostRecord>,
) -> Result<()> {
    let mut m = state
        .mods
        .get(key)
        .cloned()
        .ok_or_else(|| Error::NotFound(key.into()))?;
    let mods_root = TokenPath {
        root: RootToken::Mods,
        rel: String::new(),
    };
    let map = |p: &TokenPath| -> Option<TokenPath> {
        match (&m.host, &to) {
            (None, Some(h)) => rebase(p, &mods_root, &h.plugins),
            (Some(old), None) if old.files.contains(p) => rebase(p, &old.plugins, &mods_root),
            _ => None,
        }
    };
    if m.host.is_some() == to.is_some() {
        return Ok(());
    }
    let mut files = vec![];
    let mut moved = vec![];
    for f in &m.files {
        let Some(np) = map(&f.path) else {
            files.push(f.clone());
            continue;
        };
        let src = current_copy(dirs, state, roots, &m, f);
        let on = np.resolve(roots);
        let dst = if m.enabled {
            on.clone()
        } else if off_path(&on).exists() {
            tx.parked(&m.key, &np)
        } else {
            off_path(&on)
        };
        if src.exists() {
            if dst.exists() {
                if let Some(o) = state.owner_of(&np).filter(|o| o.key != m.key) {
                    return Err(Error::Conflict(format!(
                        "{} and {} use the same file ({np})",
                        m.name, o.name
                    )));
                }
                let actual = if dst == on {
                    np.clone()
                } else {
                    TokenPath {
                        root: np.root,
                        rel: format!("{}.off", np.rel),
                    }
                };
                let stored = format!(
                    "foreign/{}/{}{}",
                    tx.id(),
                    if actual.root == RootToken::Exe {
                        "exe/"
                    } else {
                        "mods/"
                    },
                    actual.rel
                );
                let sha = sha256_file(&dst)?;
                let dest = dirs
                    .backups()
                    .join(&state.install_id)
                    .join(stored.replace('/', std::path::MAIN_SEPARATOR_STR));
                tx.mv(&dst, &dest)?;
                state.backups.push(BackupRecord {
                    original: actual,
                    stored,
                    sha256: sha,
                    for_mod: m.key.clone(),
                });
            }
            if let Some(parent) = dst.parent() {
                for d in tx.mkdirs(parent)? {
                    if let Some(tp) = to_token(roots, &d) {
                        state.created_dirs.push(tp);
                    }
                }
            }
            tx.mv(&src, &dst)?;
        }
        moved.push(np.clone());
        files.push(FileRecord {
            path: np,
            ..f.clone()
        });
    }
    let follow = |p: &TokenPath| map(p).unwrap_or_else(|| p.clone());
    let own: HashSet<String> = m.files.iter().map(|f| lower(&f.path)).collect();
    m.claims = m.claims.iter().map(follow).collect();
    m.keep_on_update = m.keep_on_update.iter().map(follow).collect();
    for p in m.programs.iter_mut() {
        p.path = follow(&p.path);
    }
    // ini values in the mod's own files follow them; those in another mod's file stay.
    for i in m.ini.iter_mut().filter(|i| own.contains(&lower(&i.file))) {
        i.file = follow(&i.file);
    }
    m.files = files;
    m.host = to.map(|h| HostRecord { files: moved, ..h });
    state.mods.insert(key.to_string(), m);
    Ok(())
}

/// Puts every mod that is on where it should run, after any change: on a copy of a helper that a mod
/// that is on brings, or else on the helper itself. A helper never runs beside such a copy; without one,
/// a helper switched off for it comes back on for the mods that need it.
fn settle(
    tx: &mut Tx,
    dirs: &DataDirs,
    state: &mut InstallState,
    roots: &Roots,
    report: &mut Report,
) -> Result<()> {
    let on: Vec<String> = state
        .mods
        .values()
        .filter(|m| m.enabled)
        .map(|m| m.key.clone())
        .collect();
    for k in &on {
        let m = &state.mods[k];
        let want = wanted_host(state, m);
        if want.as_ref().map(|h| &h.key) == m.host.as_ref().map(|h| &h.key) {
            continue;
        }
        let name = m.name.clone();
        if m.host.is_some() {
            relocate(tx, dirs, state, roots, k, None)?;
            if want.is_none() {
                report.moved_back.push(name.clone());
            }
        }
        if let Some(h) = want {
            let host = state.mods[&h.key].name.clone();
            relocate(tx, dirs, state, roots, k, Some(h))?;
            report.moved_on.entry(host).or_default().push(name);
        }
    }
    let stood_in: Vec<(String, String)> = state
        .mods
        .values()
        .filter(|m| m.enabled)
        .flat_map(|m| m.provides.iter().map(|p| (p.key.clone(), m.key.clone())))
        .collect();
    for (h, by) in &stood_in {
        if let Some(mut real) = state.mods.get(h).cloned().filter(|r| r.enabled) {
            report
                .changed_files
                .extend(toggle(tx, roots, &mut real, false)?);
            real.off_for = Some(by.clone());
            report.done.push(format!("off:{h}"));
            state.mods.insert(h.clone(), real);
        }
    }
    // Someone else's copy of such a helper (VIctory Bogdy ships its own ViceHook.dll in mods) goes
    // off too, and comes back on when the mod that stood in for it goes.
    let copies: Vec<(TokenPath, String)> = state
        .mods
        .values()
        .filter(|m| m.enabled)
        .flat_map(|m| {
            m.provides
                .iter()
                .flat_map(|p| p.files.iter().map(|f| (f.clone(), m.key.clone())))
        })
        .collect();
    for (f, by) in &copies {
        let key = f.to_string();
        if state.owner_of(f).is_some()
            || state
                .foreign_off_for
                .keys()
                .any(|k| k.eq_ignore_ascii_case(&key))
        {
            continue;
        }
        let on = f.resolve(roots);
        let off = off_path(&on);
        if on.is_file() && !off.exists() {
            tx.mv(&on, &off)?;
            if !state.foreign_disabled.iter().any(|p| lower(p) == lower(f)) {
                state.foreign_disabled.push(f.clone());
            }
            state.foreign_off_for.insert(key, by.clone());
            report.foreign_off.push(f.file_name().to_string());
        }
    }
    let back: Vec<String> = state
        .foreign_off_for
        .iter()
        .filter(|(_, by)| !state.mods.get(*by).is_some_and(|m| m.enabled))
        .map(|(p, _)| p.clone())
        .collect();
    for p in back {
        state.foreign_off_for.remove(&p);
        let Ok(f) = TokenPath::parse(&p) else {
            continue;
        };
        let on = f.resolve(roots);
        let off = off_path(&on);
        if off.is_file() && !on.exists() && state.owner_of(&f).is_none() {
            tx.mv(&off, &on)?;
            state.foreign_disabled.retain(|x| lower(x) != lower(&f));
            report.foreign_on.push(f.file_name().to_string());
        }
    }
    let needed: std::collections::BTreeSet<String> = state
        .mods
        .values()
        .filter(|m| m.enabled)
        .flat_map(|m| m.requires.iter().cloned())
        .filter(|r| !stood_in.iter().any(|(h, _)| h == r))
        .collect();
    for h in needed {
        if let Some(mut real) = state
            .mods
            .get(&h)
            .cloned()
            .filter(|r| !r.enabled && r.off_for.is_some() && r.installer.is_none())
            && check_enable_conflicts(state, &real).is_ok()
        {
            report
                .changed_files
                .extend(toggle(tx, roots, &mut real, true)?);
            report.done.push(format!("on:{h}"));
            state.mods.insert(h, real);
        }
    }
    remove_empty_dirs(tx, state, roots)
}
