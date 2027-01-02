//! Scanning stays local. Only explicit workspace commands can save a setting or request a README.
mod discovery;
mod editor;
pub use discovery::{Inspection, inspect_config};
mod export;
mod handbook;
mod keyboard;
mod lootgoblin;
mod native;
mod scan_ignore;
mod workspace;
pub use export::{Export, render};
pub use handbook::lookup;
pub use workspace::{Request, backup_dir, enrich, perform};
pub fn save_export(s: &Session, path: &Path, request: &Export, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or_else(stale)?;
    if directory(parent) != Ok(true)
        || path.extension().and_then(|s| s.to_str()) != Some(&request.format)
        || {
            let key = crate::ownership::path_key(path)?;
            let mut protected = vec![s.dirs.home.clone()];
            for game in &s.config.installs {
                protected.push(game.exe_dir().to_owned());
                protected.extend(game.mods_dir.clone());
            }
            protected.iter().any(|root| {
                crate::ownership::path_key(root).map_or(true, |dir| key.starts_with(dir))
            })
        }
        || path
            .symlink_metadata()
            .is_ok_and(|m| linked(&m) || !m.is_file() || m.permissions().readonly())
    {
        return Err(workspace::problem(
            "Choose a writable export location outside the game and profile.",
        ));
    }
    crate::ownership::Protected::read()?.check(path)?;
    use std::io::Write;
    let mut tmp =
        tempfile::NamedTempFile::new_in(parent).map_err(|_| crate::Error::ReadOnly(path.into()))?;
    tmp.write_all(bytes)
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|_| crate::Error::DiskFull)?;
    tmp.persist(path)
        .map_err(|_| crate::Error::ReadOnly(path.into()))?;
    Ok(())
}
pub use editor::Proposal;
pub use handbook::Results;
mod parse;
mod review;
mod staged;
pub use review::{apply_reviews, decide};
pub use staged::{StagedBindings, scan_staged};

use crate::{
    Result,
    crypto::sha256_bytes,
    frameworks::FrameworkReport,
    installation::snapshot::{directory, linked},
    packages::Folder,
    session::Session,
};
use parse::{Fact, Parsed, chord};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

const RULES: &str = "keys-1";
const FILE: u64 = 2 * 1024 * 1024;
const TOTAL: u64 = 16 * FILE;
const ENTRIES: usize = 50000;
const ACTIONS: usize = 4096;

#[derive(Clone, Serialize)]
pub struct Report {
    pub hints: Vec<native::Hint>,
    pub workspace: workspace::Desk,
    pub install_id: String,
    pub fingerprint: String,
    pub revision: String,
    pub scanned_at: String,
    pub complete: bool,
    pub checked: usize,
    pub skipped: usize,
    pub visited: usize,
    pub bytes: u64,
    pub reused: usize,
    pub warnings: BTreeMap<&'static str, usize>,
    pub scan_issues: Vec<ScanIssue>,
    pub ignored_files: Vec<String>,
    pub unknown: Vec<String>,
    pub uncertain: Vec<String>,
    pub actions: Vec<Action>,
    pub groups: Vec<Group>,
    pub unresolved: usize,
}
#[derive(Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScanIssue {
    pub reason: &'static str,
    pub scope: &'static str,
    pub source: Option<String>,
    pub path: Option<String>,
    pub count: usize,
}
#[derive(Clone, Serialize)]
pub struct Action {
    pub stable: String,
    pub edit: Option<editor::Capability>,
    pub records: Vec<String>,
    pub alternate: Option<String>,
    pub issue: Option<String>,
    pub id: String,
    pub provider: String,
    pub project: Option<String>,
    pub loader: &'static str,
    pub system: bool,
    pub name: String,
    pub key: keyboard::KeyId,
    pub chord: String,
    pub context: &'static str,
    pub active: bool,
    pub confidence: &'static str,
    pub configurable: bool,
    pub default: Option<String>,
    pub evidence: Vec<Evidence>,
    #[serde(skip)]
    proof: BTreeSet<String>,
    // Inventory tokens are relative. Never expose absolute paths or file proofs.
    owner_path: String,
}
#[derive(Clone, Serialize)]
pub struct Evidence {
    pub path: String,
    pub selector: String,
    pub value: String,
    pub source: &'static str,
    pub version: Option<String>,
    pub reason: &'static str,
}
#[derive(Clone, Serialize)]
pub struct Group {
    pub id: String,
    pub key: keyboard::KeyId,
    pub participants: Vec<String>,
    pub kind: &'static str,
    pub reason: &'static str,
    pub reviewed: bool,
}
#[derive(Clone)]
struct Owner {
    label: String,
    path: String,
    project: Option<String>,
    version: Option<String>,
    loader: &'static str,
    active: bool,
    system: bool,
    hash: String,
    file_digest: Option<String>,
}
fn lower(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}
fn digest(value: impl Serialize) -> String {
    sha256_bytes(&serde_json::to_vec(&value).expect("binding identity"))
}
pub struct Context {
    id: String,
    stamp: String,
    pub revision: String,
    roots: Vec<(PathBuf, String, &'static str)>,
    excluded: Vec<PathBuf>,
    inventory_gap: bool,
    lootgoblin: std::result::Result<Option<crate::applications::BindingCopy>, ()>,
    owners: BTreeMap<String, Owner>,
    plugins: Vec<PathBuf>,
    siblings: BTreeMap<String, Vec<String>>,
    runner: Owner,
    vise: Option<String>,
    vodka: bool,
    lmb: bool,
    root_hash: String,
    ignore_path: Option<PathBuf>,
}
impl Context {
    pub fn new(s: &Session, r: &FrameworkReport, revision: String) -> Result<Self> {
        let locations = crate::locations::require(s, &r.install_id, &r.fingerprint)?;
        let install = s.install(None)?;
        let inv = &r.inventory;
        let l = &inv.roots;
        let mut roots = vec![
            (l.plugins.clone(), "{plugins}".into(), "vise"),
            (l.scripts.clone(), "{scripts}".into(), "vise"),
            (l.mods.clone(), "{mods}".into(), "native"),
            (r.runner_dir.clone(), "{runner}".into(), "runner"),
        ];
        for (i, n) in l.native.iter().enumerate() {
            roots.push((n.clone(), format!("{{native{}}}", i + 1), "native"))
        }
        roots.sort_by_key(|(p, _, _)| std::cmp::Reverse(p.components().count()));
        let mut excluded = vec![
            s.dirs.home.clone(),
            s.storage_path(Folder::Downloads),
            s.storage_path(Folder::Staging),
            s.storage_path(Folder::Applications),
        ];
        excluded.extend(crate::applications::linked_roots(s)?);
        excluded.extend(locations.values.saves);
        excluded.extend(locations.save_profiles);
        excluded.extend(
            locations
                .values
                .game
                .filter(|p| lower(p) != lower(&r.runner_dir)),
        );
        let links = s.config.repositories();
        let mut owners = BTreeMap::new();
        let mut siblings: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let vise = r
            .components
            .iter()
            .find(|c| c.id == "vise")
            .and_then(|c| c.version.clone());
        for file in &inv.files {
            let component = r
                .components
                .iter()
                .find(|c| c.path.as_deref() == Some(file.path.as_str()));
            let path = lower(&file.location);
            let special = matches!(
                file.name.to_lowercase().as_str(),
                "vise-menu.asi" | "vise-mnk.asi" | "vise_core.dll" | "uikit.dll"
            );
            let owner = Owner {
                label: file.name.clone(),
                path: file.path.clone(),
                project: file
                    .project
                    .clone()
                    .or_else(|| component.and_then(|c| c.project.clone()))
                    .map(|p| {
                        crate::repositories::RepositoryLinks::primary_for(&links, &p).to_string()
                    })
                    .or_else(|| file.owner.clone()),
                version: file
                    .version
                    .clone()
                    .or_else(|| component.and_then(|c| c.version.clone()))
                    .or_else(|| special.then(|| vise.clone()).flatten()),
                loader: file.loader,
                active: file.enabled
                    && (file.eligible
                        || (install.build_id == "larp-more-better"
                            && l.vise_vicehook
                            && l.native_enabled
                            && file.loader == "vicehook"
                            && file.role == "plugin"
                            && file.location.parent() == Some(l.mods.as_path()))
                        || (special && l.vise && file.role != "support" && file.loader == "vise")),
                system: special || matches!(file.role, "framework" | "runtime"),
                file_digest: file.sha256.clone(),
                hash: digest((
                    &file.sha256,
                    &file.owner,
                    file.enabled,
                    file.eligible,
                    file.role,
                )),
            };
            if let Some(parent) = file.location.parent() {
                siblings
                    .entry(lower(parent))
                    .or_default()
                    .push(path.clone())
            }
            owners.insert(path, owner);
        }
        // A changed host can change how the same control is interpreted.
        let hosts: BTreeMap<_, _> = owners
            .values()
            .filter(|o| {
                o.active
                    && matches!(
                        o.label.to_ascii_lowercase().as_str(),
                        "vise_core.dll" | "vise-luau.asi" | "vicehook.dll" | "scripthookvi.dll"
                    )
            })
            .map(|o| (o.label.to_ascii_lowercase(), o.hash.clone()))
            .collect();
        for o in owners.values_mut() {
            let host = match o.loader {
                "vise" => Some("vise_core.dll"),
                "shvi" => Some("scripthookvi.dll"),
                "vicehook" => Some("vicehook.dll"),
                _ => None,
            };
            let runtime = o
                .label
                .to_ascii_lowercase()
                .ends_with(".luau")
                .then(|| hosts.get("vise-luau.asi"));
            o.hash = digest((&o.hash, host.and_then(|h| hosts.get(h)), runtime))
        }
        let runner = Owner {
            label: r.runner.clone(),
            path: "{runner}".into(),
            project: None,
            version: r.runner_version.clone().or_else(|| {
                if install.build_id != "larp-more-better" {
                    return None;
                }
                let data = workspace::regular(&r.runner_dir.join("BUILD.txt"), 16384).ok()??;
                let text = std::str::from_utf8(&data).ok()?;
                let v = text.lines().find_map(|s| s.strip_prefix("version="))?;
                text.starts_with(&format!("LarpMoreBetter {v} "))
                    .then(|| v.to_owned())
            }),
            loader: "runner",
            system: true,
            active: true,
            file_digest: None,
            hash: digest((&install.id, &r.runner_version)),
        };
        let root_hash = digest((&r.install_id, &roots, RULES));
        Ok(Self {
            id: r.install_id.clone(),
            stamp: r.fingerprint.clone(),
            revision,
            roots,
            excluded,
            inventory_gap: inv.warnings.iter().any(|w| w != "reviewed-conflicts"),
            lootgoblin: crate::applications::binding_copy(s, &r.install_id, lootgoblin::PROJECT)
                .map_err(|_| ()),
            owners,
            plugins: inv
                .files
                .iter()
                .filter(|f| f.enabled && f.role == "plugin")
                .map(|f| f.location.clone())
                .collect(),
            siblings,
            runner,
            vise,
            vodka: install.build_id == "vodka",
            lmb: install.build_id == "larp-more-better",
            root_hash,
            ignore_path: workspace::home(s, &r.install_id)
                .ok()
                .map(|dir| dir.join("ignored-scan-files.json")),
        })
    }
    pub fn validate(&self, s: &Session, id: &str) -> Result<()> {
        if self.id != id || s.install(None)?.id != id {
            return Err(stale());
        }
        crate::locations::require(s, id, &self.stamp)?;
        Ok(())
    }
    fn owner(&self, path: &Path, name: &str) -> Option<&Owner> {
        if let Some(o) = self.owners.get(&lower(path)) {
            return Some(o);
        }
        let parent = path.parent()?;
        let stem = name
            .rsplit_once('.')
            .map(|p| p.0)
            .unwrap_or(name)
            .trim_end_matches("-settings")
            .trim_end_matches("_settings");
        let lookup = |dir: &Path, base: &str| {
            let mut items = self
                .siblings
                .get(&lower(dir))?
                .iter()
                .filter_map(|id| self.owners.get(id))
                .filter(|o| {
                    o.label
                        .to_lowercase()
                        .rsplit_once('.')
                        .is_some_and(|p| p.0 == base)
                });
            let first = items.next()?;
            items.next().is_none().then_some(first)
        };
        lookup(parent, stem)
            .or_else(|| {
                stem.strip_suffix("-keys")
                    .and_then(|base| lookup(parent, base))
            })
            .or_else(|| {
                lookup(
                    parent.parent()?,
                    &parent.file_name()?.to_string_lossy().to_lowercase(),
                )
            })
    }
}
fn stale() -> crate::Error {
    crate::Error::Conflict("keyBindings.stale".into())
}

#[derive(Default)]
pub struct Cache(BTreeMap<String, (String, Arc<Parsed>)>);
struct Scan<'a> {
    ctx: &'a Context,
    report: Report,
    ignored: BTreeSet<String>,
    cache: &'a Cache,
    staged: bool,
    next: Cache,
    seen: BTreeSet<String>,
    claims: BTreeMap<String, Action>,
    overrides: BTreeSet<(String, String)>,
    saved: Vec<(String, String, String, String)>,
    excluded: Vec<String>,
    covered: BTreeSet<String>,
}
impl Scan<'_> {
    fn ignored(&self, token: &str) -> bool {
        self.ignored.contains(token)
    }
    fn gap(&mut self, reason: &'static str, scope: &'static str, token: Option<&str>) {
        self.report.complete = false;
        self.report.skipped += 1;
        *self.report.warnings.entry(reason).or_default() += 1;
        let (source, path) = token.map_or((None, None), |token| {
            let (source, path) = token.split_once('/').unwrap_or((token, ""));
            (Some(source), (!path.is_empty()).then_some(path))
        });
        self.report.scan_issues.push(ScanIssue {
            reason,
            scope,
            source: source.map(str::to_owned),
            path: path.map(str::to_owned),
            count: 1,
        });
    }
    fn claim(&mut self, o: &Owner, f: &Fact, token: &str, hash: &str) {
        let binding = if f.source == "setting" {
            parse::setting_chord(&f.selector, &f.value)
        } else {
            chord(&f.value)
        };
        let Some((key, label)) = binding else {
            return;
        };
        let active = f.active && o.active;
        let id = digest((&o.path, &f.name, &label, f.context, active));
        if self.claims.len() >= ACTIONS && !self.claims.contains_key(&id) {
            self.gap("limit", "scan", None);
            return;
        }
        let reason = if !active {
            "inactive"
        } else if f.name == "snapshot" {
            "gated"
        } else if f.name == "hudMenu" && f.confidence == "default" {
            "saved"
        } else {
            f.source
        };
        let evidence = Evidence {
            path: token.into(),
            selector: f.selector.clone(),
            value: f.value.clone(),
            source: f.source,
            version: o.version.clone(),
            reason,
        };
        let a = self.claims.entry(id.clone()).or_insert_with(|| Action {
            stable: digest((&o.path, &o.project, &f.name, token, &f.selector)),
            edit: None,
            records: vec![],
            alternate: None,
            issue: None,
            id,
            provider: o.label.clone(),
            project: o.project.clone(),
            loader: o.loader,
            system: o.system,
            name: f.name.clone(),
            key,
            chord: label,
            context: f.context,
            active,
            confidence: f.confidence,
            configurable: f.configurable,
            default: f.default.clone(),
            evidence: vec![],
            proof: BTreeSet::new(),
            owner_path: o.path.clone(),
        });
        if f.source == "setting" {
            a.confidence = f.confidence;
            a.configurable = true
        }
        if a.evidence.len() < 8 {
            a.evidence.push(evidence)
        }
        a.proof
            .insert(digest((&o.path, &o.hash, token, hash, &f.selector)));
        self.covered.insert(o.path.clone());
    }
    fn builtin(&mut self, o: &Owner, name: &str, key: &str, context: &'static str) {
        if self.overrides.contains(&(o.path.clone(), name.into())) {
            return;
        }
        let mut f = Fact::new(name, key, RULES, "builtin");
        f.context = context;
        f.configurable = matches!(name, "viseMenu" | "mouse");
        self.claim(o, &f, &o.path, RULES)
    }
    fn defaults(&mut self) {
        let c = self.ctx;
        if c.lmb && version(&c.runner.version) == "0.8.1" {
            for (name, key) in [
                ("perspective", "F7"),
                ("performance", "F9"),
                ("settings", "F10"),
            ] {
                self.builtin(&c.runner, name, key, "global");
            }
        }
        if c.vodka && version(&c.runner.version) == "0.8.1" {
            for (name, key) in [
                ("foot", "F5"),
                ("cursor", "F6"),
                ("camera", "F7"),
                ("centre", "F8"),
                ("performance", "F9"),
                ("settings", "F10"),
                ("alerts", "F11"),
            ] {
                self.builtin(
                    &c.runner,
                    name,
                    key,
                    if name == "alerts" {
                        "unknown"
                    } else {
                        "global"
                    },
                );
            }
        }
        if version(&c.vise) == "0.9.7" {
            for o in c.owners.values().filter(|o| o.loader == "vise") {
                match o.label.to_lowercase().as_str() {
                    "vise-menu.asi" => self.builtin(o, "viseMenu", "F4", "unknown"),
                    "vise-mnk.asi" => self.builtin(o, "mouse", "F2", "unknown"),
                    "vise_core.dll" => self.builtin(o, "hub", "F10", "unknown"),
                    _ => (),
                }
            }
        }
    }
    fn walk(&mut self, dir: &Path, token: &str, loader: &'static str, depth: usize) {
        if depth > 24 {
            self.gap("limit", "folder", Some(token));
            return;
        }
        if depth == 0
            && (!dir.is_absolute()
                || dir.parent().is_none()
                || dir
                    .components()
                    .any(|p| matches!(p, std::path::Component::ParentDir)))
        {
            self.gap("access", "folder", Some(token));
            return;
        }
        let k = lower(dir);
        if self
            .excluded
            .iter()
            .any(|x| k == *x || k.strip_prefix(x).is_some_and(|s| s.starts_with('/')))
        {
            return;
        }
        match directory(dir) {
            Ok(false) if depth == 0 && token != "{runner}" && !self.staged => return,
            Ok(true) => (),
            _ => {
                self.gap("access", "folder", Some(token));
                return;
            }
        }
        let Ok(key) = crate::ownership::path_key(dir) else {
            self.gap("access", "folder", Some(token));
            return;
        };
        let key = lower(&key);
        if self
            .excluded
            .iter()
            .any(|x| key == *x || key.strip_prefix(x).is_some_and(|s| s.starts_with('/')))
            || !self.seen.insert(key)
        {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            self.gap("access", "folder", Some(token));
            return;
        };
        for entry in entries {
            if self.report.visited >= ENTRIES
                || self.report.bytes >= TOTAL
                || self.claims.len() >= ACTIONS
            {
                self.gap("limit", "scan", None);
                return;
            }
            self.report.visited += 1;
            let Ok(entry) = entry else {
                self.gap("access", "folder", Some(token));
                continue;
            };
            let name = entry.file_name().to_string_lossy().to_string();
            let lower_name = name.to_lowercase();
            if prune(&lower_name)
                || self.staged && crate::packages::stage_support_directory(&lower_name)
            {
                continue;
            }
            let path = entry.path();
            let entry_token = format!("{token}/{name}");
            let Ok(meta) = entry.metadata() else {
                self.gap("access", "entry", Some(&entry_token));
                continue;
            };
            if linked(&meta) {
                self.gap("link", "entry", Some(&entry_token));
                continue;
            }
            let token = entry_token;
            if meta.is_dir() {
                let loader = if lower_name == "shvi" { "shvi" } else { loader };
                self.walk(&path, &token, loader, depth + 1);
            } else if meta.is_file() {
                let base = lower_name
                    .trim_end_matches(".off")
                    .trim_end_matches(".disabled");
                let Some((stem, ext)) = base.rsplit_once('.') else {
                    continue;
                };
                if base.ends_with(".theone.ini") {
                    continue;
                }
                if matches!(
                    ext,
                    "ini" | "cfg" | "json" | "xml" | "toml" | "lua" | "luau"
                ) || (!self.staged
                    && matches!(ext, "md" | "txt")
                    && matches!(stem, "controls" | "hotkeys" | "readme"))
                {
                    if self.ignored(&token) {
                        continue;
                    }
                    if meta.len() > FILE || meta.len() > TOTAL - self.report.bytes {
                        if meta.len() > FILE {
                            self.gap("size", "file", Some(&token));
                        } else {
                            self.gap("size", "scan", None);
                        }
                        continue;
                    }
                    self.file(&path, &meta, &token, loader);
                }
            }
        }
    }
    fn file(&mut self, path: &Path, meta: &fs::Metadata, token: &str, loader: &'static str) {
        let id = lower(path);
        let filename = path.file_name().unwrap().to_string_lossy();
        let lower_name = filename.to_lowercase();
        let base = lower_name
            .trim_end_matches(".off")
            .trim_end_matches(".disabled");
        let (stem, ext) = base.rsplit_once('.').unwrap();
        if path.parent().map(directory) != Some(Ok(true)) {
            self.gap("access", "file", Some(token));
            return;
        }
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.custom_flags(0x00200000); // FILE_FLAG_OPEN_REPARSE_POINT
        }
        let Ok(mut file) = options.open(path) else {
            self.gap("access", "file", Some(token));
            return;
        };
        if !file
            .metadata()
            .is_ok_and(|m| !linked(&m) && m.is_file() && m.len() == meta.len())
        {
            self.gap("changed", "file", Some(token));
            return;
        }
        let mut buf = vec![];
        let ok = (&mut file)
            .take((meta.len() + 1).min(TOTAL - self.report.bytes))
            .read_to_end(&mut buf);
        self.report.bytes += buf.len() as u64;
        if ok.is_err()
            || buf.len() as u64 != meta.len()
            || !path.symlink_metadata().is_ok_and(|m| {
                !linked(&m) && m.len() == meta.len() && m.modified().ok() == meta.modified().ok()
            })
        {
            self.gap("changed", "file", Some(token));
            return;
        }
        let hash = sha256_bytes(&buf);
        let parsed = if let Some((old, cached)) = self.cache.0.get(&id)
            && old == &hash
        {
            self.report.reused += 1;
            cached.clone()
        } else {
            match std::str::from_utf8(&buf)
                .map_err(|_| ())
                .and_then(|s| parse::parse(base, ext, s.trim_start_matches('\u{feff}')))
            {
                Ok(p) => Arc::new(p),
                Err(_) => {
                    self.gap("syntax", "file", Some(token));
                    return;
                }
            }
        };
        self.report.checked += 1;
        if self
            .ctx
            .owners
            .get(&id)
            .and_then(|o| o.file_digest.as_deref())
            .is_some_and(|d| d != hash)
        {
            self.gap("changed", "file", Some(token));
            return;
        }
        self.next.0.insert(id, (hash.clone(), parsed.clone()));
        let ctx = self.ctx;
        let owner = ctx.owner(path, base);
        if parsed.unresolved {
            self.report.uncertain.push(token.into())
        }
        if let Some(v) = &parsed.saved
            && base == lower_name
            && let Some(owner) = owner.filter(|o| o.label.eq_ignore_ascii_case("status-hud.luau"))
        {
            self.saved
                .push((token.into(), v.clone(), hash.clone(), owner.path.clone()))
        }
        if parsed.facts.is_empty() && parsed.overrides.is_empty() {
            return;
        }
        let loose = Owner {
            label: filename.split('.').next().unwrap_or(stem).into(),
            path: token.into(),
            project: None,
            version: None,
            loader,
            active: base == lower_name,
            system: false,
            file_digest: None,
            hash: hash.clone(),
        };
        let o = owner.unwrap_or(&loose);
        if self.ctx.lmb
            && base == lower_name
            && o.label.eq_ignore_ascii_case("kerosene.asi")
            && parsed.overrides.iter().any(|s| s == "keroseneAuto")
        {
            let f = Fact::new("openMenu", "F4", "menu_key=auto", "guide");
            self.claim(o, &f, token, &hash);
        }
        for skip in parsed.overrides.iter().filter(|_| lower_name == base) {
            self.overrides.insert((o.path.clone(), skip.clone()));
        }
        for fact in &parsed.facts {
            let mut f = fact.clone();
            if base == "settings.json"
                && f.selector.ends_with("menu_vk")
                && path
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|p| p.eq_ignore_ascii_case("AgiisEuphoria"))
                && ctx
                    .owners
                    .values()
                    .any(|o| o.label.eq_ignore_ascii_case("agiis_euphoria.luau") && o.active)
            {
                // The Luau edition reads VISE storage, not the old native mod's file.
                continue;
            }
            if lower_name != base {
                f.active = false
            }
            if f.name == "viseMenu" && owner.is_some() && version(&ctx.vise) == "0.9.7" {
                f.default = Some("Insert / F4".into())
            }
            if f.name == "mfgMenu"
                && self.ctx.lmb
                && path.parent().is_some_and(|dir| {
                    directory(&dir.join("mfg")) == Ok(true)
                        && dir
                            .join("mfg/MFGUnlocker.dll")
                            .symlink_metadata()
                            .is_ok_and(|m| m.is_file() && !linked(&m))
                })
            {
                let mut mfg = loose.clone();
                mfg.label = "MFG Unlocker".into();
                self.claim(&mfg, &f, token, &hash);
                continue;
            }
            if owner.is_none() && !self.staged && f.source != "guide" && f.name != "hudMenu" {
                f.confidence = "uncertain";
            }
            self.claim(o, &f, token, &hash)
        }
    }
}
fn version(v: &Option<String>) -> &str {
    v.as_deref().unwrap_or_default().trim_start_matches('v')
}
fn prune(n: &str) -> bool {
    crate::installation::snapshot::ignored(n)
        || n.starts_with('.')
        || n.starts_with("backup-")
        || n.ends_with("_backup")
        || n.starts_with("example.")
        || n.contains(".sample.")
        || n.ends_with("_cache")
        || n.ends_with("-examples")
        || n.ends_with(".bak")
        || n.ends_with(".backup")
        || n.ends_with("-cache")
        || matches!(
            n,
            "cache"
                | "caches"
                | "webcache"
                | "shadercache"
                | "gpucache"
                | "assets"
                | "generated"
                | "textures"
                | "vendor"
                | "runtime"
                | "runtimes"
                | "node_modules"
                | "target"
                | "downloads"
                | "staging"
                | "applications"
                | "apps"
                | "portable"
                | "backup"
                | "backups"
                | "installer"
                | "installers"
                | "uninstall"
                | "examples"
                | "example"
                | "samples"
                | "sample"
                | "lib"
                | "libs"
                | "libraries"
                | "library"
                | "locales"
                | "locale"
                | "languages"
                | "translations"
                | "lang"
                | "i18n"
                | "saves"
                | "save"
                | "profiles"
                | "logs"
                | "temp"
                | "tmp"
                | "game"
                | "gamefiles"
                | "packages"
        )
}

pub use scan_ignore::set_scan_ignore;

pub fn scan(ctx: &Context, cache: &mut Cache) -> Report {
    scan_scope(ctx, cache, false)
}

fn scan_scope(ctx: &Context, cache: &mut Cache, staged: bool) -> Report {
    let ignored = if staged {
        BTreeSet::new()
    } else {
        scan_ignore::active(ctx).unwrap_or_default()
    };
    let report = Report {
        hints: vec![],
        workspace: workspace::Desk::default(),
        install_id: ctx.id.clone(),
        fingerprint: ctx.stamp.clone(),
        revision: ctx.revision.clone(),
        scanned_at: chrono::Utc::now().to_rfc3339(),
        complete: true,
        checked: 0,
        skipped: 0,
        visited: 0,
        bytes: 0,
        reused: 0,
        warnings: BTreeMap::new(),
        scan_issues: vec![],
        ignored_files: ignored.iter().cloned().collect(),
        actions: vec![],
        groups: vec![],
        unresolved: 0,
        unknown: vec![],
        uncertain: vec![],
    };
    let mut s = Scan {
        ctx,
        report,
        ignored,
        cache,
        staged,
        next: Cache::default(),
        seen: BTreeSet::new(),
        claims: BTreeMap::new(),
        overrides: BTreeSet::new(),
        saved: vec![],
        excluded: ctx
            .excluded
            .iter()
            .flat_map(|p| {
                let mut result = vec![lower(p)];
                if directory(p) == Ok(true)
                    && let Ok(k) = crate::ownership::path_key(p)
                {
                    result.push(lower(&k))
                }
                result
            })
            .collect(),
        covered: BTreeSet::new(),
    };
    if ctx.inventory_gap {
        s.gap("inventory", "scan", None)
    }
    for (path, token, loader) in &ctx.roots {
        s.walk(path, token, loader, 0)
    }
    if !staged {
        discovery::scan(&mut s);
        s.defaults();
        lootgoblin::scan(&mut s);
        native::scan(&mut s);
    }
    for mut a in s.claims.into_values() {
        if a.name == "hudMenu"
            && let [(token, v, h, owner)] = s.saved.as_slice()
            && a.owner_path == *owner
            && let Some((key, label)) = chord(v)
        {
            a.id = digest((&a.id, &label));
            a.default = Some(a.chord);
            a.chord = label;
            a.key = key;
            a.confidence = "configured";
            a.evidence.insert(
                0,
                Evidence {
                    path: token.clone(),
                    selector: "menu_key".into(),
                    value: v.clone(),
                    source: "setting",
                    version: None,
                    reason: "override",
                },
            );
            a.proof.insert(digest((token, h)));
        }
        s.report.actions.push(a)
    }
    for o in ctx.owners.values() {
        if o.active
            && !s.covered.contains(&o.path)
            && [".dll", ".asi"]
                .iter()
                .any(|&e| o.label.to_lowercase().ends_with(e))
        {
            s.report.unknown.push(o.path.clone())
        }
    }
    s.report
        .actions
        .sort_by_key(|a| (a.key, a.provider.to_lowercase(), a.id.clone()));
    if !staged {
        review::classify(&mut s.report, &ctx.root_hash);
    }
    s.report.scan_issues.sort();
    s.report.scan_issues.dedup_by(|issue, previous| {
        if (issue.reason, issue.scope, &issue.source, &issue.path)
            == (
                previous.reason,
                previous.scope,
                &previous.source,
                &previous.path,
            )
        {
            previous.count += issue.count;
            true
        } else {
            false
        }
    });
    let Scan { next, report, .. } = s;
    *cache = next;
    report
}
