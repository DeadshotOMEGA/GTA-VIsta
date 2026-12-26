//! Location hints are read-only. A suggested executable never authorizes a launch.
use crate::{
    Error, Result, americas,
    config::Install,
    crypto::sha256_bytes,
    engine::Target,
    frameworks::plain,
    inventory,
    ownership::{Protected, overlaps, path_key},
    packages::Folder,
    paths::local_app_data,
    session::Session,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Paths {
    pub larp_exe: PathBuf,
    game_dir: PathBuf,
    data_dir: PathBuf,
    pub mods_dir: PathBuf,
}
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Launch {
    pub disable_native_mods: bool,
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct Vodka {
    pub paths: Paths,
    pub launch: Launch,
}

pub(crate) fn vodka_config(local: &Path) -> Option<Vodka> {
    let roaming = if std::env::var_os("LOCALAPPDATA").as_deref() == Some(local.as_os_str()) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else {
        local.join("Roaming")
    };
    let p = roaming.join("app.skuza.vodka/launcher-config.json");
    if !plain(&p, false) || p.metadata().ok()?.len() > 1_048_576 {
        return None;
    }
    serde_json::from_str(fs::read_to_string(p).ok()?.trim_start_matches('\u{feff}')).ok()
}
pub(crate) fn vodka(i: &Install) -> Option<Vodka> {
    if i.build_id != "vodka" {
        return None;
    }
    vodka_config(&local_app_data()).filter(|v| {
        v.paths
            .larp_exe
            .as_os_str()
            .eq_ignore_ascii_case(i.exe.as_os_str())
    })
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct GameLocations {
    pub launcher: Option<PathBuf>,
    pub working: Option<PathBuf>,
    pub game: Option<PathBuf>,
    pub saves: Option<PathBuf>,
    pub mods: Option<PathBuf>,
    pub plugins: Option<PathBuf>,
    pub scripts: Option<PathBuf>,
}
#[derive(Debug, Serialize)]
pub struct ResolvedLocations {
    pub install_id: String,
    pub runner: PathBuf,
    pub values: GameLocations,
    pub overrides: GameLocations,
    pub missing: Vec<String>,
    pub save_profiles: Vec<PathBuf>,
    pub additional: Option<PathBuf>,
    pub fingerprint: String,
}
fn invalid(msg: &str) -> Error {
    Error::Invalid(msg.into())
}
pub fn game_dir(s: &Session, i: &Install) -> Option<PathBuf> {
    let manual = s.config.locations.get(&i.id).and_then(|p| p.game.clone());
    manual
        .or_else(|| {
            vodka(i)
                .map(|c| c.paths.game_dir)
                .filter(|p| p.is_absolute() && plain(&p.join("game_scarlett_master.exe"), false))
        })
        .or_else(|| {
            americas::detect()
                .filter(|a| a.has_exe(&i.exe))
                .and_then(|a| a.game_folder)
        })
        .filter(|p| p.is_absolute() && plain(p, true))
}
fn suggested_launcher(i: &Install, game: Option<&Path>) -> Option<PathBuf> {
    let al = americas::detect().filter(|a| a.has_exe(&i.exe));
    if let Some(a) = al {
        for dir in [
            game,
            a.game_folder.as_deref().and_then(Path::parent),
            a.game_folder.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            let exe = dir.join("AmericasLauncher.exe");
            if plain(&exe, false) {
                return Some(exe);
            }
        }
        if let Some(p) = americas::launcher_exe() {
            return Some(p);
        }
    }
    let p = i.exe_dir().join("vodka-launcher.exe");
    (i.build_id == "vodka" && plain(&p, false)).then_some(p)
}

pub(crate) fn loader_dirs(s: &Session, i: &Install) -> (PathBuf, PathBuf, bool) {
    let exe = i.exe_dir();
    let d = inventory::vise_dirs(&exe);
    let missing = d.is_none();
    let (p, l) = d.unwrap_or_else(|| ("plugins".into(), "scripts".into()));
    let pref = s.config.locations.get(&i.id);
    (
        pref.and_then(|v| v.plugins.clone())
            .unwrap_or_else(|| exe.join(p)),
        pref.and_then(|v| v.scripts.clone())
            .unwrap_or_else(|| exe.join(l)),
        missing,
    )
}
pub(crate) fn save_profiles(i: &Install) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let user = vodka(i).map(|v| v.paths.data_dir);
    let legacy = local_app_data().join("larp/data");
    for root in user
        .iter()
        .chain((i.build_id == "vodka" || i.build_id == "larpcity").then_some(&legacy))
    {
        if !root.is_absolute() || !plain(root, true) {
            continue;
        }
        if let Ok(d) = fs::read_dir(root) {
            for item in d.take(128).flatten() {
                let n = item.file_name();
                if n.len() == 8
                    && n.to_string_lossy().bytes().all(|c| c.is_ascii_hexdigit())
                    && plain(&item.path(), true)
                    && !out.contains(&item.path())
                {
                    out.push(item.path())
                }
            }
        }
    }
    out
}
fn restricted(p: &Path) -> bool {
    !p.is_absolute()
        || p.parent().is_none()
        || p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        || p.to_string_lossy().starts_with(r"\\")
}
fn check_application(p: &Path) -> Result<()> {
    if restricted(p)
        || !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        || !plain(p, false)
    {
        return Err(invalid(
            "Locate an existing local Windows launcher executable (.exe).",
        ));
    }
    Ok(())
}
fn check_folder(p: &Path) -> Result<()> {
    if restricted(p) || !plain(p, true) {
        return Err(invalid(
            "Choose an existing local folder without links or junctions.",
        ));
    }
    Ok(())
}
impl ResolvedLocations {
    pub fn folder(&self, key: &str) -> Result<PathBuf> {
        let p = match key {
            "runner" => Some(self.runner.clone()),
            "launcher" => self
                .values
                .launcher
                .as_deref()
                .and_then(Path::parent)
                .map(Path::to_owned),
            k => self.values.get(k).cloned(),
        }
        .ok_or_else(|| invalid("Locate this folder in Settings."))?;
        check_folder(&p)?;
        Ok(p)
    }
}
impl GameLocations {
    fn slot(&mut self, k: &str) -> Result<&mut Option<PathBuf>> {
        match k {
            "launcher" => Ok(&mut self.launcher),
            "working" => Ok(&mut self.working),
            "game" => Ok(&mut self.game),
            "saves" => Ok(&mut self.saves),
            "mods" => Ok(&mut self.mods),
            "plugins" => Ok(&mut self.plugins),
            "scripts" => Ok(&mut self.scripts),
            _ => Err(invalid("Unknown location.")),
        }
    }
    fn get(&self, k: &str) -> Option<&PathBuf> {
        match k {
            "launcher" => self.launcher.as_ref(),
            "working" => self.working.as_ref(),
            "game" => self.game.as_ref(),
            "saves" => self.saves.as_ref(),
            "mods" => self.mods.as_ref(),
            "plugins" => self.plugins.as_ref(),
            "scripts" => self.scripts.as_ref(),
            _ => None,
        }
    }
}
pub fn resolve(s: &Session, t: Target) -> ResolvedLocations {
    let i = t.install;
    let mut v = s.config.locations.get(&i.id).cloned().unwrap_or_default();
    let overrides = v.clone();
    let (plugins, scripts, _) = loader_dirs(s, i);
    let save_profiles = save_profiles(i);
    let runner = i.exe_dir();
    v.game = game_dir(s, i).or(v.game);
    if v.saves.is_none() && save_profiles.len() == 1 {
        v.saves = save_profiles.first().cloned()
    }
    v.launcher = v
        .launcher
        .or_else(|| suggested_launcher(i, v.game.as_deref()));
    v.working = v
        .working
        .or_else(|| v.launcher.as_deref()?.parent().map(Path::to_owned));
    v.mods = Some(t.roots().mods);
    v.plugins = Some(plugins);
    v.scripts = Some(scripts);
    let additional = vodka(i)
        .map(|v| v.paths.mods_dir)
        .filter(|p| !p.as_os_str().is_empty() && v.mods.as_ref() != Some(p));
    let mut missing: Vec<String> = [
        "working", "launcher", "game", "mods", "saves", "plugins", "scripts",
    ]
    .into_iter()
    .filter(|k| {
        v.get(k).is_some_and(|p| match *k {
            "launcher" => check_application(p).is_err(),
            "game" => !plain(&p.join("game_scarlett_master.exe"), false),
            _ => !plain(p, true),
        })
    })
    .map(str::to_owned)
    .collect();
    if !plain(&i.exe, false) {
        missing.push("runner".into())
    }
    let fingerprint = sha256_bytes(
        format!(
            "{:?}/{:?}/{:?}/{:?}/{:?}/{:?}",
            i.exe,
            v,
            overrides,
            additional,
            missing,
            vodka(i).map(|a| a.launch.disable_native_mods)
        )
        .as_bytes(),
    );
    ResolvedLocations {
        install_id: i.id.clone(),
        runner,
        values: v,
        overrides,
        missing,
        save_profiles,
        additional,
        fingerprint,
    }
}
pub fn current(s: &Session, id: &str) -> Result<ResolvedLocations> {
    let builds = s.builds_offline();
    let t = s.target(&builds, None)?;
    if t.install.id != id {
        return Err(invalid("The active game changed. Refresh Settings."));
    }
    Ok(resolve(s, t))
}
pub fn require(s: &Session, id: &str, stamp: &str) -> Result<ResolvedLocations> {
    let now = current(s, id)?;
    if now.fingerprint != stamp {
        return Err(invalid(
            "The game or its folders changed. Refresh and review again.",
        ));
    }
    Ok(now)
}
pub fn check_storage(s: &Session, i: &Install, key: &Path) -> Result<()> {
    let pref = s.config.locations.get(&i.id);
    let (plugins, scripts, _) = loader_dirs(s, i);
    let game = game_dir(s, i);
    let launcher = pref
        .and_then(|p| p.launcher.clone())
        .or_else(|| suggested_launcher(i, game.as_deref()));
    let mut protected = vec![
        Some(plugins),
        Some(scripts),
        game,
        pref.and_then(|p| p.saves.clone()),
        pref.and_then(|p| p.working.clone()),
        launcher.and_then(|p| p.parent().map(Path::to_owned)),
    ];
    protected.extend(save_profiles(i).into_iter().map(Some));
    if let Some(v) = vodka(i) {
        protected.push(Some(v.paths.mods_dir));
    }
    for root in protected.into_iter().flatten().filter(|p| p.is_absolute()) {
        if overlaps(key, &path_key(&root)?) {
            return Err(invalid(
                "Choose storage outside game, launcher, save and loader folders.",
            ));
        }
    }
    Ok(())
}
pub fn save(
    s: &mut Session,
    id: &str,
    stamp: &str,
    key: &str,
    path: Option<PathBuf>,
) -> Result<()> {
    let now = require(s, id, stamp)?;
    let mut config = s.config.clone();
    let changes = config.locations.entry(id.into()).or_default();
    let builds = s.builds_offline();
    let t = s.target(&builds, None)?;
    if let Some(p) = path.as_deref() {
        if key == "launcher" {
            check_application(p)?
        } else {
            check_folder(p)?
        }
        if key == "game" && !plain(&p.join("game_scarlett_master.exe"), false) {
            return Err(invalid(
                "Choose the folder containing game_scarlett_master.exe.",
            ));
        }
        let dir = if key == "launcher" {
            p.parent().unwrap()
        } else {
            p
        };
        crate::applications::check_location(s, dir, false)?;
        let k = path_key(dir)?;
        for dest in [Folder::Downloads, Folder::Staging, Folder::Applications] {
            if overlaps(&k, &path_key(&s.storage_path(dest))?) {
                return Err(invalid("Keep game locations separate from VIsta storage."));
            }
        }
        if matches!(key, "mods" | "plugins" | "scripts") {
            Protected::read()?.check(p)?;
            if path_key(&now.runner)?.starts_with(&k) || overlaps(&k, &path_key(&s.dirs.home)?) {
                return Err(invalid("Choose a separate loader folder."));
            }
            for other in &s.config.installs {
                let Some(build) = builds.iter().find(|b| b.id == other.build_id) else {
                    continue;
                };
                let v = resolve(
                    s,
                    Target {
                        install: other,
                        build,
                    },
                );
                if other.id != id && overlaps(&k, &path_key(&v.runner)?) {
                    return Err(invalid("Choose a loader folder outside other runners."));
                }
                for protected in v
                    .save_profiles
                    .iter()
                    .map(PathBuf::as_path)
                    .chain(v.values.working.as_deref())
                    .chain(v.values.launcher.as_deref().and_then(Path::parent))
                {
                    let root = path_key(protected)?;
                    if root.starts_with(&k)
                        || v.save_profiles.iter().any(|p| p == protected) && k.starts_with(&root)
                    {
                        return Err(invalid(
                            "Choose a loader folder separate from saves and launcher files.",
                        ));
                    }
                }
                for name in ["mods", "plugins", "scripts", "saves"] {
                    if other.id == id && name == key {
                        continue;
                    }
                    if let Some(root) = v.values.get(name)
                        && overlaps(&k, &path_key(root)?)
                    {
                        return Err(invalid(
                            "Loader folders cannot overlap saves or another loader folder.",
                        ));
                    }
                }
                if let Some(g) = v.values.game
                    && path_key(&g)?.starts_with(&k)
                {
                    return Err(invalid(
                        "Choose a loader folder separate from the game root.",
                    ));
                }
            }
        } else if matches!(key, "saves" | "working" | "launcher") {
            for k2 in ["mods", "plugins", "scripts"] {
                if let Some(d) = now.values.get(k2)
                    && (k.starts_with(&path_key(d)?)
                        || key == "saves" && overlaps(&k, &path_key(d)?))
                {
                    return Err(invalid(
                        "Saves and launcher files must stay outside loader folders.",
                    ));
                }
            }
        }
    }
    *changes.slot(key)? = path.clone();
    if key == "mods" {
        let game = config.installs.iter_mut().find(|i| i.id == id).unwrap();
        game.mods_dir = path.or_else(|| {
            americas::detect()?
                .candidates
                .into_iter()
                .find(|c| c.exe == game.exe)?
                .mods_dir
        });
        let target = Target {
            install: game,
            build: t.build,
        };
        crate::ownership::check_target(target)?;
        s.check_install_paths(target, &builds, &[])?;
    }
    config.save(&s.dirs.config_file())?;
    s.config = config;
    Ok(())
}
pub fn launcher(s: &Session, id: &str, stamp: &str) -> Result<Command> {
    let current = require(s, id, stamp)?;
    let app = current
        .overrides
        .launcher
        .ok_or_else(|| invalid("Confirm a launcher application in Settings first."))?;
    let dir = current
        .values
        .working
        .ok_or_else(|| invalid("Select a working directory in Settings."))?;
    check_application(&app)?;
    check_folder(&dir)?;
    let mut command = Command::new(app);
    command.current_dir(dir);
    Ok(command)
}
