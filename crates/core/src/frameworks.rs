//! Read-only dependency inventory. A file, an enabled provider and evidence that
//! a plugin initialized on the previous launch are three different observations.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::SystemTime;

use serde::Serialize;

pub(crate) mod evidence;
pub(crate) fn staged_uikit(hash: &str) -> Option<&'static str> {
    evidence::uikit_version(Some(hash))
}
pub mod launches;
mod native;
mod pe;
mod resolution;
mod shvi;
#[cfg(test)]
mod tests;

use crate::engine::Target;
use crate::framework_rules::{self, FrameworkRules};
use crate::manage::ManagedItem;
use crate::model::BuildDef;
use crate::paths::{Roots, TokenPath};
use crate::repositories::RepositoryLinks;
use crate::state::InstallState;

use evidence::{Manifest, SessionLog};
use resolution::{Analysis, add_issue};

use crate::{Result, catalog::Catalog, session::Session};

/// Static loader hints for the installation guide only. Never execute a staged library.
pub(crate) fn staged_interfaces(path: &Path) -> Vec<&'static str> {
    let mut hints = Vec::new();
    if plain(path, false)
        && let Some(pe) = pe::inspect(path)
    {
        let imports = |name| pe.imports.iter().any(|dll| dll == name);
        if pe.exports("vise_plugin_init") || imports("vise_core.dll") {
            hints.push("vise");
        }
        if imports("vicehook.dll") {
            hints.push("vicehook");
        }
        if pe.exports("shvi_plugin_load") || imports("scripthookvi.dll") {
            hints.push("shvi");
        }
        if pe.exports("kerosene_addon_info")
            || pe.exports("kerosene_addon_init")
            || imports("kerosene.asi")
        {
            hints.push("kerosene");
        }
    }
    hints
}

#[derive(Debug, Serialize)]
pub struct FrameworkReport {
    /// Only desktop scans publish a revision for the offline key-binding worker.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binding_revision: Option<String>,
    pub launch: launches::Report,
    pub fingerprint: String,
    pub runner_dir: std::path::PathBuf,
    pub repairs: Vec<crate::manage::recovery::Repair>,
    pub distributions: Vec<crate::manage::recovery::Distribution>,
    pub install_id: String,
    pub runner: String,
    pub runner_version: Option<String>,
    pub build: Option<String>,
    pub scanned_at: String,
    pub session_at: Option<String>,
    pub rules_origin: String,
    pub components: Vec<Component>,
    pub mods: Vec<ModReport>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bundle_files: Vec<BundleFile>,
    pub issues: Vec<Issue>,
    pub inventory: crate::inventory::Inventory,
}

/// Local installer evidence for Manage. Project metadata belongs to the main
/// file, and does not grant ownership or create a saved link.
#[derive(Debug, Serialize)]
pub struct BundleFile {
    pub path: String,
    pub sha256: String,
    pub project: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installer: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Component {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub project: Option<String>,
    pub path: Option<String>,
    pub parent: Option<String>,
    /// Interface level and launcher observations are separate from release versions.
    pub abi: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub loaded_files: Vec<String>,
    pub native_dlls: Option<usize>,
    pub status: String,
    pub provides: Vec<String>,
    pub dependencies: Vec<Dependency>,
    pub evidence: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ModReport {
    pub path: String,
    pub name: String,
    pub project: Option<String>,
    pub version: Option<String>,
    pub status: String,
    pub dependencies: Vec<Dependency>,
    pub evidence: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Dependency {
    pub id: String,
    pub provider: Option<String>,
    pub min: Option<String>,
    pub optional: bool,
    pub status: String,
    pub evidence: String,
}

#[derive(Debug, Serialize)]
pub struct Issue {
    pub id: String,
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub action: String,
    pub component: Option<String>,
    pub path: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct LogLine {
    pub source: String,
    pub text: String,
    pub level: String,
}

pub(crate) fn target<'a>(
    session: &'a Session,
    builds: &'a [BuildDef],
    install_id: &str,
) -> Result<Target<'a>> {
    let t = session.target(builds, None)?;
    if t.install.id != install_id {
        return Err(crate::Error::Other(
            "The active game changed. Rescan frameworks.".into(),
        ));
    }
    if !plain(&t.install.exe, false) {
        return Err(crate::Error::FolderMissing(t.install.exe_dir()));
    }
    Ok(t)
}

pub fn logs(session: &Session, install_id: &str) -> Result<Vec<LogLine>> {
    let builds = session.builds_offline();
    Ok(SessionLog::read(&target(session, &builds, install_id)?.roots()).lines)
}

/// A recent build mismatch takes priority over the target named in a bundle.
pub(crate) fn diagnostic_versions(roots: &Roots) -> (Option<String>, Option<String>) {
    let bundle = Manifest::read(&roots.exe);
    let observed = SessionLog::read(roots).build;
    let compatible = bundle.build.as_deref() == Some("1.0.2.1");
    (
        observed.or(bundle.build),
        bundle.vise.filter(|_| compatible),
    )
}

/// A direct child is unsafe too if one of its ancestors is a junction.
pub(crate) fn plain(path: &Path, directory: bool) -> bool {
    path.ancestors()
        .filter(|p| !p.as_os_str().is_empty())
        .all(|p| {
            let Ok(meta) = p.symlink_metadata() else {
                return false;
            };
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 != 0 {
                    return false;
                }
            }
            !meta.is_symlink()
                && if directory || p != path {
                    meta.is_dir()
                } else {
                    meta.is_file()
                }
        })
}

struct File {
    token: String,
    loader: &'static str,
    name: String,
    enabled: bool,
    modified: Option<SystemTime>,
    version: Option<String>,
    project: Option<String>,
    owner: Option<String>,
    signature: Option<pe::Metadata>,
    hash: Option<String>,
    evidence: Vec<String>,
}

impl File {
    fn from_item(item: ManagedItem, disk: &Path, loader: &'static str) -> Self {
        let name = item.name.to_ascii_lowercase();
        let available = item.enabled && plain(disk, false);
        let modified = available
            .then(|| fs::metadata(disk).ok()?.modified().ok())
            .flatten();
        let signature = if available && !name.ends_with(".luau") {
            pe::inspect(disk)
        } else {
            None
        };
        let project = item
            .project_link
            .or(item.link)
            .filter(|_| !item.changed)
            .map(|l| l.url)
            .or_else(|| {
                let mut hits = item.candidates.iter().filter(|c| c.reason == "hash");
                let hit = hits.next()?;
                hits.next().is_none().then(|| hit.url.clone())
            });
        let mut evidence = vec![];
        // A package match, including an exact staged-file hash, identifies
        // the mod's release. Bundled helpers need their own evidence.
        let version = if name == "scripthookvi.dll"
            && (item.evidence == Some("hash")
                || project.as_deref().is_some_and(|u| {
                    u.eq_ignore_ascii_case("https://github.com/Matotoru/LootGoblinTracker")
                })) {
            evidence.push(
                "A package release does not identify this ScriptHookVI runtime version.".into(),
            );
            None
        } else if name == "uikit.dll" {
            let version = evidence::uikit_version(item.sha256.as_deref());
            if let Some(v) = version {
                evidence.push(format!("UiKit {v} identified by DLL SHA-256."));
            } else if item.installed_version.is_some() {
                evidence.push("The mod release does not establish the UiKit version.".into());
            }
            version.map(str::to_owned)
        } else if matches!(
            name.as_str(),
            "wardrobestudioarchives.dll" | "0-wardrobestudiorow.asi" | "lootgoblinscripthookvi.asi"
        ) {
            None
        } else {
            if let Some(kind) = item.evidence {
                evidence.push(format!("Installations: {kind}"));
            }
            item.installed_version
        };
        if item.changed {
            evidence.push("The file has changed since it was linked.".into());
        }
        if available && !name.ends_with(".luau") && signature.is_none() {
            evidence.push("No readable Windows x64 import table.".into());
        }
        Self {
            token: item.path,
            loader,
            name,
            enabled: item.enabled,
            modified,
            signature,
            project,
            version,
            owner: None,
            hash: item.sha256,
            evidence,
        }
    }

    fn exe_root(&self) -> bool {
        self.token.starts_with("{exe}/") && self.token.matches('/').count() == 1
    }

    fn status(&self) -> &'static str {
        if !self.enabled {
            "disabled"
        } else if self.modified.is_none() || self.hash.is_none() {
            "unknown"
        } else {
            "detected"
        }
    }
}

fn inventory(
    session: &Session,
    t: Target,
    catalog: &Catalog,
    state: &InstallState,
) -> Result<(Vec<File>, crate::inventory::Inventory)> {
    let roots = t.roots();
    let mut observed = crate::inventory::observe(session, t, state)?;
    // A corrupt matches sidecar must not hide the runner or erase inventory evidence.
    observed.managed = match session.manage_inventory(t, catalog, &observed) {
        Ok(items) => Some(items),
        Err(_) => {
            observed.gap("Project links");
            None
        }
    };
    if let Some(rows) = observed.managed.as_deref() {
        observed.installation =
            match crate::installation::report_with_inventory(session, &t.install.id, rows) {
                Ok(report) => Some(report),
                Err(_) => {
                    observed.gap("Installation records");
                    None
                }
            };
    }
    let manual: BTreeMap<_, _> = observed
        .managed
        .iter()
        .flatten()
        .map(|m| (m.path.as_str(), m))
        .collect();
    let mut files: Vec<File> = Vec::new();
    for record in &observed.files {
        if record.role == "support" || record.path.ends_with(".off") {
            continue;
        }
        let owner = record.owner.as_ref().and_then(|key| state.mods.get(key));
        let changed = record.deployment_changed;
        let managed = manual
            .get(record.path.as_str())
            .map(|m| (*m).clone())
            .unwrap_or_else(|| ManagedItem {
                path: record.path.clone(),
                name: record.name.clone(),
                enabled: record.enabled,
                installed_version: owner.filter(|_| !changed).map(|m| m.version.clone()),
                evidence: owner.map(|_| "deployment"),
                link: None,
                project_link: None,
                candidates: vec![],
                changed,
                sha256: record.sha256.clone(),
            });
        let mut f = File::from_item(managed, &record.location, record.loader);
        if let Some(owner) = owner {
            f.owner = Some(owner.key.clone());
            f.project = catalog.get(&owner.key).map(|c| c.entry.homepage.clone());
        }
        files.push(f);
    }
    evidence::supporting_files(&roots, &mut files);
    Ok((files, observed))
}

pub fn scan(
    session: &Session,
    install_id: &str,
    catalog: Option<&Catalog>,
) -> Result<FrameworkReport> {
    let builds = session.builds_offline();
    let t = target(session, &builds, install_id)?;
    let roots = t.roots();
    let (rules, rules_origin) = framework_rules::load(&session.dirs)?;
    let empty = Catalog {
        builds: vec![],
        mods: vec![],
        problems: vec![],
        offline: true,
        generated: None,
    };
    let catalog = catalog.unwrap_or(&empty);
    let fingerprint = crate::locations::resolve(session, t).fingerprint;
    let state = session.engine.state(t)?;
    let (files, inventory) = inventory(session, t, catalog, &state)?;
    let links = session.config.repositories();
    let context = Context {
        files: &files,
        rules: &rules,
        catalog,
        state: &state,
        links: &links,
        manifest: Manifest::read(&roots.exe),
        log: SessionLog::read(&roots),
    };
    let mut report = FrameworkReport {
        binding_revision: None,
        launch: Default::default(),
        fingerprint,
        runner_dir: t.install.exe_dir(),
        repairs: vec![],
        distributions: vec![],
        install_id: install_id.into(),
        runner: t.build.name.clone(),
        runner_version: t
            .install
            .version
            .clone()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| evidence::launcher_version(&t.install.exe)),
        build: context
            .log
            .build
            .clone()
            .or_else(|| context.manifest.build.clone()),
        scanned_at: chrono::Utc::now().to_rfc3339(),
        session_at: context
            .log
            .at
            .map(|time| chrono::DateTime::<chrono::Utc>::from(time).to_rfc3339()),
        rules_origin,
        components: vec![],
        mods: vec![],
        bundle_files: evidence::bundle_files(&context, &roots),
        issues: vec![],
        inventory,
    };
    context.collect(
        &mut report,
        &roots,
        t.install.build_id == "vodka",
        &t.install.exe,
    );
    report.inventory.annotate(&report.mods, &report.components);
    crate::manage::recovery::enrich(session, t, &mut report)?;
    crate::locations::require(session, install_id, &report.fingerprint)?;
    Ok(report)
}

struct Context<'a> {
    files: &'a [File],
    rules: &'a FrameworkRules,
    catalog: &'a Catalog,
    state: &'a InstallState,
    links: &'a [RepositoryLinks],
    manifest: Manifest,
    log: SessionLog,
}

impl Context<'_> {
    fn bridge(&self, f: &File) -> bool {
        if f.name != "vicehook.dll" {
            return false;
        }
        f.signature
            .as_ref()
            .is_some_and(|pe| pe.exports("vise_compat_vicehook_init"))
            || ((f.exe_root() || f.token.eq_ignore_ascii_case("{exe}/plugins/ViceHook.dll"))
                && (self.manifest.matches(&f.token, f.hash.as_deref()) == Some(true)
                    || self.manifest.bridge
                        && self.manifest.matches(&f.token, f.hash.as_deref()).is_none()
                    || self.log.bridge && self.log.event(&f.name, f.modified).is_some()))
    }

    fn component_file(&self, rule: &framework_rules::FrameworkRule) -> Option<&File> {
        self.files
            .iter()
            .filter(|f| {
                rule.files.iter().any(|n| n.eq_ignore_ascii_case(&f.name))
                    && match rule.id.as_str() {
                        "vicehook" => !self.bridge(f),
                        "vise-vicehook" => self.bridge(f),
                        _ => true,
                    }
            })
            .max_by_key(|f| (f.enabled, f.name == "vise_core.dll", f.exe_root()))
    }

    fn unique_enabled(&self, f: &File) -> bool {
        f.status() == "detected"
            && !self.files.iter().any(|other| {
                other.enabled
                    && other.name == f.name
                    && other.token != f.token
                    && (other.loader == f.loader
                        || (f.loader == "vicehook" && other.loader == "vise"))
            })
    }

    fn event(&self, f: &File) -> Option<&evidence::Event> {
        if f.loader == "shvi"
            || f.loader == "unknown"
            || !self.unique_enabled(f)
            || (f.name == "vicehook.dll" && !self.bridge(f))
        {
            return None;
        }
        self.log.event(&f.name, f.modified)
    }

    fn component(
        &self,
        rule: &framework_rules::FrameworkRule,
        file: &File,
        report: &mut FrameworkReport,
    ) -> Component {
        let mut item = Component::from_rule(rule);
        item.path = Some(file.token.clone());
        item.status = file.status().into();
        item.version = file.version.clone();
        item.evidence.clone_from(&file.evidence);
        item.evidence.push(format!("File: {}", file.token));
        let confirmed = self.manifest.matches(&file.token, file.hash.as_deref());
        if confirmed == Some(false) && file.enabled {
            item.evidence
                .push("Current file differs from the VISE installer record.".into());
            add_issue(
                report,
                "mismatch",
                "warning",
                Some(&rule.id),
                Some(&file.token),
                format!("{} differs from the recorded VISE bundle.", file.token),
            );
        } else if confirmed == Some(true) {
            item.evidence
                .push("SHA-256 matches the VISE installer manifest.".into());
        }
        if confirmed != Some(false) && file.enabled {
            let bundle = match rule.id.as_str() {
                "vise" => self.manifest.vise.clone(),
                "vise-vicehook" => self.manifest.vicehook.clone(),
                "kerosene" if confirmed == Some(true) => self.manifest.kerosene.clone(),
                _ => None,
            };
            if let Some(version) = bundle {
                item.evidence.push(format!("vise-bundle.json: {version}"));
                item.version = Some(version);
            }
        }
        if let Some(evt) = self.event(file) {
            item.evidence.push(format!("vise.log: {}", evt.text));
            item.status = evt.status.into();
            if item.version.is_none() {
                item.version.clone_from(&evt.version);
            }
        }
        match rule.id.as_str() {
            "vise-vicehook" => {
                item.provides.push("vicehook".into());
                if file.token.starts_with("{mods}/") {
                    add_issue(
                        report,
                        "loader_conflict",
                        "warning",
                        Some("vise-vicehook"),
                        Some(&file.token),
                        "VISE bridge copied into the native mods folder.".into(),
                    );
                }
            }
            "vicehook"
                if self.log.external
                    && item.status == "detected"
                    && file.modified <= self.log.at =>
            {
                item.status = "loaded".into();
                item.evidence
                    .push("vise.log: external ViceHook.dll loaded".into());
            }
            _ => {}
        }
        item
    }

    fn collect(&self, report: &mut FrameworkReport, roots: &Roots, vodka: bool, runner: &Path) {
        let mut by_file = BTreeMap::new();
        for rule in &self.rules.frameworks {
            if rule.id == "native" {
                let mut c = Component::from_rule(rule);
                c.status = if plain(&roots.mods, true) {
                    "detected"
                } else {
                    "unknown"
                }
                .into();
                if vodka {
                    c.path = Some(
                        if roots.mods == roots.exe.join("mods") {
                            "{exe}/mods"
                        } else {
                            "{mods}"
                        }
                        .into(),
                    );
                    c.native_dlls = Some(
                        report
                            .inventory
                            .files
                            .iter()
                            .filter(|f| f.eligible && f.loader == "native")
                            .count(),
                    );
                    native::annotate(&mut c, roots, self.files, runner);
                } else {
                    c.evidence.push("Runner configuration identifies the native mods folder. Runtime activation is unconfirmed.".into());
                }
                report.components.push(c);
            } else if let Some(file) = self.component_file(rule) {
                let mut c = self.component(rule, file, report);
                if rule.id == "shvi" {
                    let unique = self
                        .files
                        .iter()
                        .filter(|f| f.enabled && f.name == file.name)
                        .count()
                        == 1;
                    if c.project.is_none() {
                        c.project.clone_from(&file.project);
                    }
                    shvi::annotate(&mut c, roots, file, unique, runner);
                }
                by_file.insert(file.token.as_str(), c.id.clone());
                report.components.push(c);
            }
        }
        if let Some(vise) = report.components.iter().find(|c| c.id == "vise")
            && let Some(rule) = self.rules.frameworks.iter().find(|r| r.id == "vise-shvi")
        {
            let mut shvi = Component::from_rule(rule);
            shvi.status = if vise.status == "loaded" {
                "detected".into()
            } else {
                vise.status.clone()
            };
            shvi.provides.push("shvi".into());
            // The plugin ABI is not the installed release. Only describe the range
            // documented for this particular VISE version and matching core file.
            if vise.usable()
                && self
                    .manifest
                    .vise
                    .as_deref()
                    .map(|v| v.trim_start_matches('v'))
                    == Some("0.9.1")
                && self.files.iter().any(|f| {
                    Some(&f.token) == vise.path.as_ref()
                        && self.manifest.matches(&f.token, f.hash.as_deref()) == Some(true)
                })
            {
                shvi.abi = Some("1.0–1.14".into());
                shvi.evidence.push("VISE 0.9.1 documents shvi_plugin_load support through ABI 1.14. A compatible plugin can use the bridge without starting the standalone DLL.".into());
            } else {
                shvi.evidence.push("VISE includes a ScriptHook VI plugin bridge. Its supported ABI range is unconfirmed.".into());
            }
            report.components.push(shvi);
        }
        // Two copies can both be classified as the bridge. Count actual files
        // before collapsing physical instances into their component cards.
        let competing = self
            .files
            .iter()
            .filter(|f| f.enabled && f.name == "vicehook.dll")
            .nth(1)
            .is_some();
        if competing {
            let standalone = report
                .components
                .iter()
                .any(|c| c.id == "vicehook" && c.usable());
            add_issue(
                report,
                "loader_conflict",
                "warning",
                Some(if standalone {
                    "vicehook"
                } else {
                    "vise-vicehook"
                }),
                None,
                "Multiple enabled copies of ViceHook.dll can compete for the same plugins.".into(),
            );
        }
        // Inventory already compares eligible files across loader boundaries by digest.
        let analysis = Analysis::new(self, report, competing);
        // Compute all providers first. The order of rules or filenames cannot
        // influence which provider an edge resolves to.
        let mut needed = BTreeSet::new();
        for rule in &self.rules.frameworks {
            let Some(index) = report.components.iter().position(|c| c.id == rule.id) else {
                continue;
            };
            let f = self.component_file(rule);
            let active = report.components[index].usable();
            let deps = analysis.resolve(
                f,
                Some(&rule.id),
                &rule.requires,
                &rule.conflicts,
                active,
                report,
            );
            needed.extend(
                deps.iter()
                    .filter(|d| !d.optional && d.provider.is_none() && active)
                    .map(|d| d.id.clone()),
            );
            report.components[index].dependencies = deps;
        }
        for f in self.files.iter().filter(|f| !f.exe_root()) {
            let component = by_file
                .get(f.token.as_str())
                .and_then(|id| report.components.iter().find(|c| c.id == *id));
            let row = if let Some(c) = component {
                ModReport {
                    path: f.token.clone(),
                    name: c.name.clone(),
                    project: c.project.clone(),
                    version: c.version.clone(),
                    dependencies: c.dependencies.clone(),
                    status: c.status.clone(),
                    evidence: c.evidence.clone(),
                }
            } else {
                analysis.mod_report(f, report)
            };
            if row.status == "failed" {
                add_issue(
                    report,
                    "failed",
                    "error",
                    by_file.get(f.token.as_str()).map(String::as_str),
                    Some(&f.token),
                    format!("vise.log reported a load failure for {}.", f.name),
                );
            }
            if f.name == "stashbag.asi"
                && self.log.game_input_missing
                && matches!(f.loader, "vicehook" | "vise")
                && self.unique_enabled(f)
                && f.enabled
                && f.modified.is_some_and(|at| Some(at) <= self.log.at)
            {
                add_issue(
                    report,
                    "stash_gameinput",
                    "warning",
                    None,
                    Some(&f.token),
                    "vise.log: Stash Bag could not access GameInput on the last launch.".into(),
                );
            }
            if matches!(row.status.as_str(), "detected" | "loaded") {
                needed.extend(
                    row.dependencies
                        .iter()
                        .filter(|d| !d.optional && d.provider.is_none())
                        .map(|d| d.id.clone()),
                );
            }
            report.mods.push(row);
        }
        for id in needed {
            if !report.components.iter().any(|c| c.id == id)
                && let Some(rule) = self.rules.frameworks.iter().find(|r| r.id == id)
            {
                report.components.push(Component::from_rule(rule));
            }
        }
    }
}

impl Component {
    fn from_rule(rule: &framework_rules::FrameworkRule) -> Self {
        Self {
            id: rule.id.clone(),
            name: rule.name.clone(),
            project: rule.project.clone(),
            parent: rule.parent.clone(),
            abi: None,
            loaded_files: vec![],
            native_dlls: None,
            status: "missing".into(),
            path: None,
            version: None,
            provides: vec![],
            dependencies: vec![],
            evidence: vec![],
        }
    }

    fn usable(&self) -> bool {
        matches!(self.status.as_str(), "detected" | "loaded")
    }
}
