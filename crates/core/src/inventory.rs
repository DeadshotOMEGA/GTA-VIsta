//! Per-game, read-only observations. An inventory item is not a grant to move, remove or
//! toggle a file. The write path still validates the original engine's allowlist.
use crate::{
    Error, Result,
    config::{Install, write_json_atomic},
    crypto::sha256_bytes,
    engine::{ForeignFile, Target},
    frameworks::{self, plain},
    guess::PROXY_NAMES,
    installation::{
        InstallationReport,
        snapshot::{self, directory, linked},
    },
    manage::ManagedItem,
    ownership::{Protected, overlaps, path_key},
    packages::Folder,
    paths::{Roots, TokenPath, check_relative, expand_build_template},
    session::Session,
    state::InstallState,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};

mod conflicts;
use conflicts::PluginConflict;
pub use conflicts::{expire_absent, review_duplicate};

#[derive(Debug, Serialize)]
pub struct Inventory {
    pub files: Vec<InventoryFile>,
    pub roots: LoaderRoots,
    pub warnings: Vec<String>,
    pub conflicts: Vec<PluginConflict>,
    pub managed: Option<Vec<ManagedItem>>,
    pub installation: Option<InstallationReport>,
}

#[derive(Debug, Serialize)]
pub struct InventoryFile {
    pub path: String,
    pub name: String,
    pub location: PathBuf,
    pub loader: &'static str,
    pub role: &'static str,
    pub enabled: bool,
    pub eligible: bool,
    pub sha256: Option<String>,
    pub version: Option<String>,
    pub project: Option<String>,
    pub owner: Option<String>,
    pub toggle: bool,
    pub linkable: bool,
    pub evidence: Vec<String>,
    pub size: u64,
    #[serde(skip)]
    pub(crate) stamp: String,
    #[serde(skip)]
    pub(crate) deployment_changed: bool,
    #[serde(skip)]
    manual: bool,
}

#[derive(Debug, Serialize)]
pub struct LoaderRoots {
    pub mods: PathBuf,
    pub plugins: PathBuf,
    pub scripts: PathBuf,
    pub script_token: String,
    pub native: Vec<PathBuf>,
    pub native_enabled: bool,
    pub vise: bool,
    pub luau: bool,
    pub vicehook: bool,
    pub vise_vicehook: bool,
    pub shvi: bool,
    pub bridge: bool,
}

impl Inventory {
    pub(crate) fn manual(&self) -> Vec<(ForeignFile, Option<String>)> {
        self.files
            .iter()
            .filter(|f| f.manual)
            .map(|f| {
                (
                    ForeignFile {
                        path: f.path.clone(),
                        name: f.name.clone(),
                        enabled: f.enabled,
                        size: f.size,
                        off_for: None,
                    },
                    f.sha256.clone(),
                )
            })
            .collect()
    }

    pub(crate) fn gap(&mut self, token: &str) {
        if self.warnings.len() < 8 && !self.warnings.iter().any(|w| w == token) {
            self.warnings.push(token.into());
        }
    }

    /// Join by resolved path only. A component's version can differ from its package.
    pub(crate) fn annotate(
        &mut self,
        rows: &[crate::frameworks::ModReport],
        components: &[crate::frameworks::Component],
    ) {
        let mut by_path: BTreeMap<_, _> = rows
            .iter()
            .map(|r| (r.path.as_str(), (&r.project, &r.version, &r.evidence)))
            .collect();
        for component in components {
            if let Some(token) = &component.path {
                by_path.insert(
                    token,
                    (&component.project, &component.version, &component.evidence),
                );
            }
        }
        // Disabled and supporting files can have an explicit, still-valid project
        // link even though they do not take part in framework detection.
        let linked: BTreeMap<_, _> = self
            .managed
            .iter()
            .flatten()
            .filter(|item| !item.changed && item.sha256.is_some())
            .filter_map(|item| {
                let link = item.project_link.as_ref().or(item.link.as_ref())?;
                Some((item.path.as_str(), &link.url))
            })
            .collect();
        for f in &mut self.files {
            if let Some((project, version, evidence)) = by_path.get(f.path.as_str()) {
                f.project = (*project).clone();
                f.version = (*version).clone();
                f.evidence.extend(evidence.iter().cloned());
            }
            if f.project.is_none() {
                f.project = linked.get(f.path.as_str()).copied().cloned();
            }
        }
    }
}

// VISE interprets these settings relative to the runner. A malformed preference must
// never turn into a scan of the whole game or of arbitrary external directories.
pub(crate) fn vise_dirs(exe: &Path) -> Option<(String, String)> {
    let mut dirs = ("plugins".to_owned(), "scripts".to_owned());
    let p = exe.join("vise.ini");
    if p.symlink_metadata()
        .is_err_and(|e| e.kind() == ErrorKind::NotFound)
    {
        return Some(dirs);
    }
    if !plain(&p, false) {
        return None;
    }
    let mut buf = String::new();
    fs::File::open(&p)
        .ok()?
        .take(262145)
        .read_to_string(&mut buf)
        .ok()?;
    if buf.len() > 262144 {
        return None;
    }
    for line in buf.trim_start_matches('\u{feff}').lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let slot = match key.trim().to_ascii_lowercase().as_str() {
            "plugins_dir" => &mut dirs.0,
            "scripts_dir" => &mut dirs.1,
            _ => continue,
        };
        let value = value.split([';', '#']).next()?.trim().replace('\\', "/");
        if value.is_empty()
            || value.len() > 1024
            || value.split('/').count() > 20
            || check_relative(&value).is_err()
            || value.to_ascii_lowercase().split('/').any(excluded)
        {
            return None;
        }
        *slot = value;
    }
    Some(dirs)
}

fn excluded(name: &str) -> bool {
    snapshot::ignored(name)
        || matches!(
            name,
            ".disabled"
                | "examples"
                | "lib"
                | "libraries"
                | "downloads"
                | "staging"
                | "node_modules"
                | "runtime"
                | "sdk"
                | "vendor"
        )
}

// Read only the matching launcher's explicit switch for this runner. Inspecting a
// different Americas profile (or VIsta's own process environment) would be misleading.
fn native_allowed(t: Target) -> Option<bool> {
    let Some(key) = t.build.no_mods_env.as_deref() else {
        return Some(true);
    };
    if let Some(cfg) = crate::locations::vodka(t.install)
        && cfg.launch.disable_native_mods
    {
        return Some(false);
    }
    if t.install.origin != crate::config::Origin::AmericasLauncher {
        return Some(true);
    }
    let Some(import) = crate::americas::detect() else {
        return Some(true);
    };
    let Some(candidate) = import.candidates.iter().find(|c| {
        c.exe
            .as_os_str()
            .eq_ignore_ascii_case(t.install.exe.as_os_str())
    }) else {
        return Some(true);
    };
    if let Some(previous) = &t.install.mods_dir
        && let Some(current) = &candidate.mods_dir
        && path_key(previous).ok()? != path_key(current).ok()?
    {
        return None;
    }
    let path = import.config_path.parent()?.join("launch-options.json");
    if path
        .symlink_metadata()
        .is_err_and(|e| e.kind() == ErrorKind::NotFound)
    {
        return Some(true);
    }
    if !plain(&path, false) || path.metadata().ok()?.len() > 1024 * 1024 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let data: serde_json::Value =
        serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).ok()?;
    let id = if candidate.label.eq_ignore_ascii_case("vodka-rdna") {
        "vodka-rdna"
    } else {
        &t.build.id
    };
    let mut node = &data;
    for part in ["runners", id, "env", key] {
        let Some((_, v)) = node
            .as_object()?
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(part))
        else {
            return Some(true);
        };
        node = v;
    }
    Some(node.as_str()? != "1")
}

fn native_token(roots: &Roots, dir: &Path) -> String {
    if dir == roots.mods {
        "{mods}".to_owned()
    } else if dir == roots.exe.join("mods") {
        "{exe}/mods".to_owned()
    } else {
        // A supplementary root is an observation only. Never turn one into a writable token.
        format!(
            "{{native-{}}}",
            &sha256_bytes(dir.to_string_lossy().to_lowercase().as_bytes())[..12]
        )
    }
}

fn native_dirs(
    s: &Session,
    t: Target,
    plugins: &Path,
    scripts: &Path,
    warnings: &mut Vec<String>,
) -> Result<Vec<PathBuf>> {
    let roots = t.roots();
    let mut dirs = Vec::new();
    let mut keys = BTreeSet::new();
    let protected = Protected::read()?;
    let exe_key = path_key(&roots.exe)?;
    let blocked = [
        s.storage_path(Folder::Downloads),
        s.storage_path(Folder::Staging),
        s.storage_path(Folder::Applications),
        s.dirs.home.clone(),
        roots.exe.join("plugins"),
        roots.exe.join("scripts"),
        plugins.to_owned(),
        scripts.to_owned(),
    ]
    .map(|path| path_key(&path));
    let extra = crate::locations::vodka(t.install)
        .map(|v| v.paths.mods_dir)
        .filter(|d| !d.as_os_str().is_empty());
    let prefs = s.config.locations.get(&t.install.id);
    let save_keys = crate::locations::save_profiles(t.install)
        .into_iter()
        .chain(prefs.and_then(|p| p.saves.clone()))
        .map(|p| path_key(&p))
        .collect::<Result<Vec<_>>>()?;
    let launcher_keys = [
        prefs.and_then(|p| p.working.as_deref()),
        prefs.and_then(|p| p.launcher.as_deref()?.parent()),
    ]
    .into_iter()
    .flatten()
    .map(path_key)
    .collect::<Result<Vec<_>>>()?;
    for dir in extra
        .into_iter()
        .chain(std::iter::once(roots.mods.clone()))
        .chain(
            t.build
                .mods_dirs
                .iter()
                .map(|template| expand_build_template(template, &roots.exe, &roots.root)),
        )
    {
        if !dir.is_absolute()
            || dir.parent().is_none()
            || dir
                .components()
                .any(|c| c == std::path::Component::ParentDir)
            || directory(&dir).is_err()
            || protected.check(&dir).is_err()
        {
            warnings.push(dir.display().to_string());
            continue;
        }
        let Ok(key) = path_key(&dir) else {
            warnings.push(dir.display().to_string());
            continue;
        };
        if keys.contains(&key) {
            continue;
        }
        if exe_key.starts_with(&key)
            || save_keys.iter().any(|k| overlaps(&key, k))
            || launcher_keys.iter().any(|k| k.starts_with(&key))
            || blocked
                .iter()
                .any(|b| b.as_ref().is_ok_and(|b| overlaps(&key, b)))
            || keys.iter().any(|k: &PathBuf| overlaps(k, &key))
        {
            warnings.push(dir.display().to_string());
            continue;
        }
        keys.insert(key);
        dirs.push(dir);
    }
    Ok(dirs)
}

/// The tracker still watches the legacy trees for moved files and supporting assets.
/// Add non-overlapping runner search roots using the same tokens as the UI and receipts.
pub(crate) fn tracking_roots(s: &Session, t: Target) -> Result<Vec<(String, PathBuf)>> {
    let roots = t.roots();
    let (plug, script, _) = crate::locations::loader_dirs(s, t.install);
    let dirs = native_dirs(s, t, &plug, &script, &mut Vec::new())?;
    let mut extra = Vec::new();
    for dir in dirs.into_iter().filter(|d| d != &roots.mods) {
        extra.push((native_token(&roots, &dir), dir));
    }
    let mut covered = vec![
        path_key(&roots.exe.join("plugins"))?,
        path_key(&roots.exe.join("scripts"))?,
        path_key(&roots.mods)?,
    ];
    for dir in [plug, script] {
        let key = path_key(&dir)?;
        if !covered.iter().any(|k| overlaps(k, &key)) {
            covered.push(key);
            extra.push((loader_token(&roots, &dir), dir));
        }
    }
    Ok(extra)
}

fn loader_token(roots: &Roots, dir: &Path) -> String {
    if let Ok(rel) = dir.strip_prefix(&roots.exe) {
        format!("{{exe}}/{}", rel.to_string_lossy().replace('\\', "/"))
    } else {
        native_token(roots, dir)
    }
}

struct Scanner<'a> {
    out: Inventory,
    target: Target<'a>,
    owners: BTreeMap<PathBuf, (&'a str, &'a str)>,
    seen: BTreeSet<PathBuf>,
    entries: usize,
    bytes: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum Area {
    Exe,
    Native,
    Plugins,
    Scripts,
    ScriptSupport,
    Shvi,
    Bridge,
    Support,
    Parked,
}

impl Scanner<'_> {
    fn read(&mut self, dir: &Path, token: &str, area: Area) {
        match directory(dir) {
            Ok(false) => return,
            Err(()) => return self.out.gap(token),
            Ok(true) => {}
        }
        let Ok(key) = path_key(dir) else {
            return self.out.gap(token);
        };
        if !self.seen.insert(key.clone()) {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return self.out.gap(token);
        };
        let mut subdirs = Vec::new();
        for entry in entries {
            if self.entries == 0 {
                return self.out.gap(token);
            }
            self.entries -= 1;
            let Ok(entry) = entry else {
                self.out.gap(token);
                continue;
            };
            let Ok(actual) = entry.file_name().into_string() else {
                self.out.gap(token);
                continue;
            };
            let lower = actual.to_ascii_lowercase();
            let base = lower.strip_suffix(".off").unwrap_or(&lower);
            if area == Area::Exe && !PROXY_NAMES.contains(&base) && base != "scripthookvi.dll" {
                continue;
            }
            let script_tree = matches!(area, Area::Scripts | Area::ScriptSupport);
            if check_relative(&actual).is_err()
                || (excluded(&lower)
                    && !(script_tree && matches!(lower.as_str(), "lib" | "libraries")))
            {
                continue;
            }
            let Ok(meta) = entry.path().symlink_metadata() else {
                self.out.gap(token);
                continue;
            };
            if linked(&meta) {
                self.out.gap(&format!("{token}/{actual}"));
                continue;
            }
            if meta.is_dir() {
                let child = format!("{token}/{actual}");
                if script_tree {
                    if child.matches('/').count() <= 32 {
                        subdirs.push((entry.path(), child, Area::ScriptSupport));
                    } else {
                        self.out.gap(&child);
                    }
                } else if area == Area::Native && token == "{mods}" && lower != "shvi" {
                    subdirs.push((entry.path(), child, Area::Support));
                }
                continue;
            }
            let Some((_, ext)) = base.rsplit_once('.') else {
                continue;
            };
            if !meta.is_file()
                || !matches!(ext, "dll" | "asi" | "luau")
                || (matches!(area, Area::Shvi | Area::Bridge) && ext != "asi")
            {
                continue;
            }
            let name = &actual[..base.len()];
            let enabled = actual.len() == name.len() && area != Area::Parked;
            let other = if enabled {
                dir.join(format!("{name}.off"))
            } else {
                dir.join(name)
            };
            let collision = area != Area::Parked
                && !other
                    .symlink_metadata()
                    .is_err_and(|e| e.kind() == ErrorKind::NotFound);
            let owner = self.owners.get(&key.join(name.to_lowercase())).copied();
            let mut path = format!("{token}/{name}");
            if collision {
                self.out.gap(&path);
                if !enabled {
                    path = format!("{token}/{actual}")
                }
            }
            let location = entry.path();
            let digest = snapshot::digest(&location, &meta, &mut self.bytes);
            if digest.is_none() {
                self.out.gap(&path)
            }
            let proxy = area == Area::Exe;
            let sensitive = matches!(
                base,
                "vicehook.dll"
                    | "scripthookvi.dll"
                    | "uikit.dll"
                    | "lootgoblinscripthookvi.asi"
                    | "vise-luau.asi"
                    | "vise_core.dll"
            );
            let role = if matches!(area, Area::Parked | Area::Support | Area::ScriptSupport) {
                "support"
            } else if proxy || sensitive {
                if matches!(
                    base,
                    "scripthookvi.dll" | "lootgoblinscripthookvi.asi" | "vise-luau.asi"
                ) {
                    "runtime"
                } else {
                    "framework"
                }
            } else {
                match (area, ext) {
                    (Area::Scripts, "luau") => "script",
                    (Area::Native, "dll" | "asi")
                    | (Area::Plugins | Area::Shvi | Area::Bridge, "asi") => "plugin",
                    _ => "support",
                }
            };
            let loader = match (area, ext) {
                (Area::Shvi | Area::Bridge, _) => "shvi",
                (Area::Plugins | Area::Scripts, _) => "vise",
                (Area::Native, "dll") => "native",
                (Area::Native, "asi") => "vicehook",
                (Area::Exe, _) if base == "vicehook.dll" => "vicehook",
                (Area::Exe, _) if base == "scripthookvi.dll" => "shvi",
                (Area::Exe, _) => "vise",
                _ => "unknown",
            };
            let legacy = match area {
                Area::Native => token == "{mods}",
                Area::Support => {
                    token.starts_with("{mods}/")
                        || (self.target.build.exe_files
                            && matches!(token, "{exe}/plugins" | "{exe}/scripts"))
                }
                Area::Exe => self.target.build.exe_files && PROXY_NAMES.contains(&base),
                Area::Plugins | Area::Scripts => {
                    self.target.build.exe_files
                        && matches!(token, "{exe}/plugins" | "{exe}/scripts")
                }
                _ => false,
            };
            let manual = owner.is_none()
                && !collision
                && (legacy
                    || matches!(
                        area,
                        Area::Shvi | Area::Bridge | Area::Scripts | Area::Plugins | Area::Native
                    ))
                && TokenPath::parse(&path).is_ok();
            let linkable = manual && digest.is_some();
            let toggle = legacy && linkable;
            let enabled_host = match loader {
                "native" => self.out.roots.native_enabled,
                "vicehook" if area == Area::Exe => self.out.roots.vise,
                "vicehook" => {
                    self.out.roots.native_enabled && plain(&dir.join("ViceHook.dll"), false)
                }
                "vise" if area == Area::Scripts => self.out.roots.luau,
                "vise" => self.out.roots.vise,
                "shvi" if area == Area::Bridge => self.out.roots.bridge,
                "shvi" => {
                    self.out.roots.native_enabled
                        && dir
                            .parent()
                            .and_then(Path::parent)
                            .is_some_and(|p| plain(&p.join("ScriptHookVI.dll"), false))
                }
                _ => false,
            };
            let eligible = enabled && enabled_host && role != "support";
            self.out.files.push(InventoryFile {
                path,
                name: name.into(),
                location,
                role,
                loader,
                deployment_changed: owner.is_some_and(|(_, expected)| {
                    digest
                        .as_deref()
                        .is_none_or(|h| !h.eq_ignore_ascii_case(expected))
                }),
                owner: owner.map(|(key, _)| key.to_owned()),
                enabled,
                eligible,
                sha256: digest,
                size: meta.len(),
                version: None,
                project: None,
                toggle,
                manual,
                linkable,
                stamp: format!("{:?}/{:?}", meta.modified().ok(), meta.created().ok()),
                evidence: vec![format!("{token} · {loader}")],
            });
        }
        for (dir, token, area) in subdirs {
            if self.entries == 0 {
                self.out.gap(&token);
                break;
            }
            self.read(&dir, &token, area)
        }
    }
}

pub(crate) fn observe(s: &Session, t: Target, state: &InstallState) -> Result<Inventory> {
    let roots = t.roots();
    let (plugins, scripts, uncertain) = crate::locations::loader_dirs(s, t.install);
    let mut warnings = vec![];
    if uncertain {
        warnings.push("{exe}/vise.ini".into());
    }
    let plug = loader_token(&roots, &plugins);
    let script = loader_token(&roots, &scripts);
    let active = state.safe_mode.is_none();
    let native_enabled = active
        && native_allowed(t).unwrap_or_else(|| {
            warnings.push("launch-options.json".into());
            false
        });
    let vise = active
        && !warnings.iter().any(|w| w == "{exe}/vise.ini")
        && plain(&roots.exe.join("vise_core.dll"), false)
        && !(plain(&roots.exe.join("xinput1_4.dll.off"), false)
            && !plain(&roots.exe.join("xinput1_4.dll"), false));
    let luau = vise && plain(&plugins.join("vise-luau.asi"), false);
    let bridge =
        vise && matches!(
            t.build.id.as_str(),
            "larpcity" | "victory" | "victory-bogdy"
        ) && plain(&plugins.join("LootGoblinScriptHookVI.asi"), false);
    let dirs = native_dirs(s, t, &plugins, &scripts, &mut warnings)?;
    let vise_vicehook = vise
        && (plain(&roots.exe.join("ViceHook.dll"), false)
            || plain(&plugins.join("ViceHook.dll"), false));
    let vicehook = vise_vicehook
        || (native_enabled
            && dirs
                .iter()
                .any(|dir| plain(&dir.join("ViceHook.dll"), false)));
    let shvi = native_enabled
        && dirs
            .iter()
            .any(|dir| plain(&dir.join("ScriptHookVI.dll"), false));
    let out = Inventory {
        roots: LoaderRoots {
            mods: roots.mods.clone(),
            plugins: plugins.clone(),
            scripts: scripts.clone(),
            script_token: script.clone(),
            native: dirs.clone(),
            native_enabled,
            vise,
            luau,
            vicehook,
            vise_vicehook,
            shvi,
            bridge,
        },
        warnings,
        files: vec![],
        conflicts: vec![],
        managed: None,
        installation: None,
    };
    let owners = state
        .mods
        .values()
        .flat_map(|m| m.files.iter().map(|r| (m.key.as_str(), r)))
        .filter_map(|(k, r)| {
            let path = r.path.resolve(&roots);
            let parent = path.parent()?;
            (directory(parent) == Ok(true)).then_some(())?;
            Some((
                path_key(parent)
                    .ok()?
                    .join(r.path.file_name().to_lowercase()),
                (k, r.sha256.as_str()),
            ))
        })
        .collect();
    let mut scan = Scanner {
        out,
        target: t,
        owners,
        seen: BTreeSet::new(),
        entries: snapshot::MAX_ENTRIES,
        bytes: snapshot::MAX_TOTAL,
    };
    scan.read(&roots.exe, "{exe}", Area::Exe);
    for (dir, rel, area) in [
        (&plugins, &plug, Area::Plugins),
        (&scripts, &script, Area::Scripts),
    ] {
        scan.read(dir, rel, area);
        scan.read(
            &dir.join(".disabled"),
            &format!("{rel}/.disabled"),
            Area::Parked,
        );
    }
    // Leave links to the previous default locations visible after a redirect. These
    // files cannot supply an active framework or plugin at the new destination.
    for default in ["plugins", "scripts"] {
        if !plug.eq_ignore_ascii_case(&format!("{{exe}}/{default}"))
            && !script.eq_ignore_ascii_case(&format!("{{exe}}/{default}"))
        {
            scan.read(
                &roots.exe.join(default),
                &format!("{{exe}}/{default}"),
                Area::Support,
            );
        }
    }
    if matches!(
        t.build.id.as_str(),
        "larpcity" | "victory" | "victory-bogdy"
    ) {
        scan.read(
            &plugins.join("shvi/plugins"),
            &format!("{plug}/shvi/plugins"),
            Area::Bridge,
        );
    }
    for dir in dirs {
        let token = native_token(&roots, &dir);
        scan.read(&dir, &token, Area::Native);
        scan.read(
            &dir.join("shvi/plugins"),
            &format!("{token}/shvi/plugins"),
            Area::Shvi,
        );
    }
    scan.out.files.sort_by_cached_key(|f| f.path.to_lowercase());
    conflicts::detect(&mut scan.out, s, t);
    Ok(scan.out)
}
