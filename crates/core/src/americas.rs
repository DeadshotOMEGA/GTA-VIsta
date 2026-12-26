//! Reads Americas Launcher's settings (read-only) so the user does not have to pick folders again.
//!
//! Americas Launcher (github.com/isaac-btw/AmericasLauncher) keeps everything in
//! `%LOCALAPPDATA%\AmericasLauncher\config.json`. Empty folder fields mean its defaults.
//! GTA VIsta never writes to Americas Launcher's files.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::paths::{local_app_data, normalize};

/// The fields GTA VIsta uses. Unknown fields are ignored, so new launcher versions keep working.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct AlConfig {
    pub game_folder: String,
    pub game_exe: String,
    pub selected_runner_id: String,
    pub vodka_install_dir: String,
    pub linked_runners: BTreeMap<String, String>,
    pub cnf_folder: String,
    pub cnf_community_folder: String,
    pub cnf_amd_folder: String,
    pub cnf_community_tag: String,
    pub cnf_tag: String,
    pub cnf_amd_tag: String,
    pub cnf_selected: String,
    #[serde(alias = "ReVIctoryFolder")]
    pub re_victory_folder: String,
    pub fox_hound_folder: String,
    pub nvidia_folder: String,
    pub nvidia_tag: String,
    pub custom_runners_dir: String,
    pub language: String,
}

/// A build Americas Launcher set up, ready to become a GTA VIsta install.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AlCandidate {
    pub build_id: String,
    pub exe: PathBuf,
    pub label: String,
    pub mods_dir: Option<PathBuf>,
    /// VISE directories are relative to the executable even when the mods folder is redirected.
    pub scripts_dir: Option<PathBuf>,
    pub plugins_dir: Option<PathBuf>,
    pub version: Option<String>,
    /// The build Americas Launcher shows first (its last choice).
    pub preferred: bool,
}

/// What GTA VIsta found in Americas Launcher's settings.
#[derive(Debug, Clone, Serialize)]
pub struct AlImport {
    pub config_path: PathBuf,
    pub game_folder: Option<PathBuf>,
    pub language: Option<String>,
    pub candidates: Vec<AlCandidate>,
}

impl AlImport {
    /// Whether Americas Launcher set up this exe.
    pub fn has_exe(&self, exe: &Path) -> bool {
        self.candidates
            .iter()
            .any(|c| c.exe.as_os_str().eq_ignore_ascii_case(exe.as_os_str()))
    }
}

pub fn launcher_home() -> PathBuf {
    local_app_data().join("AmericasLauncher")
}

/// Where Americas Launcher's exe usually is, for the "Play" button.
pub fn launcher_exe() -> Option<PathBuf> {
    let p = local_app_data()
        .join("Programs")
        .join("AmericasLauncher")
        .join("AmericasLauncher.exe");
    p.is_file().then_some(p)
}

fn non_empty(s: &str) -> Option<PathBuf> {
    let t = s.trim();
    (!t.is_empty()).then(|| PathBuf::from(t))
}

fn marker_exe(source: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(source.join(".al-exe.txt")).ok()?;
    let relative = non_empty(text.trim_start_matches('\u{feff}'))?;
    let exe = normalize(&source.join(relative));
    (exe.starts_with(source) && exe.is_file()).then_some(exe)
}

/// Match the launcher's RunDir for linked copies, including standalone release folders.
fn linked_source(bin: &Path) -> &Path {
    if bin
        .file_name()
        .is_some_and(|s| s.eq_ignore_ascii_case("release"))
        && let Some(parent) = bin.parent()
        && parent
            .file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case("target"))
    {
        return parent.parent().unwrap_or(bin);
    }
    bin
}

/// Resolve only the runner's mod option. Never evaluate file placeholders or launch commands.
/// A missing option uses the launcher's default. An empty option unsets LARP_MODS_DIR.
fn vodka_mods(
    home: &Path,
    config: &AlConfig,
    id: &str,
    source: &Path,
    bin: &Path,
    default: PathBuf,
) -> Option<PathBuf> {
    let bytes = match std::fs::read(home.join("launch-options.json")) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(default),
        Err(_) => return None,
    };
    let options: serde_json::Value =
        serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).ok()?;
    let mut value = &options;
    for key in ["runners", id, "env", "LARP_MODS_DIR"] {
        let Some((_, next)) = value
            .as_object()?
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
        else {
            return Some(default);
        };
        value = next;
    }
    let raw = value.as_str()?;
    if raw.is_empty() {
        return Some(bin.join("mods"));
    }
    if raw.contains("{file:")
        || raw.trim().is_empty()
        || (raw.contains("{gameFolder}") && config.game_folder.is_empty())
        || (raw.contains("{gameExe}") && config.game_exe.is_empty())
    {
        return None;
    }
    let expanded = raw
        .replace("{sourceDir}", &source.to_string_lossy())
        .replace("{gameFolder}", &config.game_folder)
        .replace("{gameExe}", &config.game_exe);
    if expanded.contains(['{', '}', '\0']) {
        return None;
    }
    let path = normalize(&bin.join(expanded));
    (path.is_absolute() && path.parent().is_some() && !bin.starts_with(&path)).then_some(path)
}

/// Reads `config.json` (or the `.bak` copy Americas Launcher keeps when the main file is broken).
pub fn read_config(home: &Path) -> Option<(PathBuf, AlConfig)> {
    for name in ["config.json", "config.json.bak"] {
        let p = home.join(name);
        if let Ok(bytes) = std::fs::read(&p) {
            let text = String::from_utf8_lossy(&bytes);
            let text = text.trim_start_matches('\u{feff}');
            if let Ok(c) = serde_json::from_str::<AlConfig>(text) {
                return Some((p, c));
            }
        }
    }
    None
}

/// Finds Americas Launcher's settings and turns every build it set up into a candidate.
/// Returns `None` when Americas Launcher is not installed or has never been set up.
pub fn detect() -> Option<AlImport> {
    detect_in(&launcher_home(), &local_app_data())
}

pub fn detect_in(home: &Path, lad: &Path) -> Option<AlImport> {
    let (config_path, c) = read_config(home)?;
    let mut out: Vec<AlCandidate> = Vec::new();
    let mut push = |build: &str,
                    exe: PathBuf,
                    label: String,
                    mods: Option<PathBuf>,
                    version: Option<String>,
                    preferred: bool| {
        if exe.is_file()
            && !out
                .iter()
                .any(|o| o.exe.as_os_str().eq_ignore_ascii_case(exe.as_os_str()))
        {
            let Some(bin) = exe.parent() else { return };
            out.push(AlCandidate {
                build_id: build.into(),
                scripts_dir: (build == "vodka").then(|| bin.join("scripts")),
                plugins_dir: (build == "vodka").then(|| bin.join("plugins")),
                exe,
                label,
                mods_dir: mods,
                version,
                preferred,
            });
        }
    };
    let tag = |t: &str| (!t.trim().is_empty()).then(|| t.trim().to_string());
    let selected = c.cnf_selected.trim().to_lowercase();
    let runner = c.selected_runner_id.trim().to_lowercase();

    // CNF-Larp variants (LarpCity based): <folder>\bin\larp.exe.
    let cnf = [
        (
            "community",
            &c.cnf_community_folder,
            "CNF-Larp-Community",
            "Larpcity Community",
            &c.cnf_community_tag,
        ),
        (
            "original",
            &c.cnf_folder,
            "CNF-Larp",
            "CNF-Larp",
            &c.cnf_tag,
        ),
        (
            "amd",
            &c.cnf_amd_folder,
            "CNF-Larp-AMD",
            "Larp-AMD",
            &c.cnf_amd_tag,
        ),
    ];
    for (key, folder, default_dir, label, t) in cnf {
        let dir = non_empty(folder).unwrap_or_else(|| lad.join(default_dir));
        let preferred = (runner.is_empty() || runner == "cnf")
            && (selected == key || (selected.is_empty() && key == "community"));
        push(
            "larpcity",
            dir.join("bin").join("larp.exe"),
            label.to_string(),
            (key != "original").then(|| dir.join("mods")),
            tag(t),
            preferred,
        );
    }

    // Runners built from source: <runners root>\sources\<id>\<exe>.
    let runners_root = non_empty(&c.custom_runners_dir).unwrap_or_else(|| home.to_path_buf());
    let sources = runners_root.join("sources");
    // Americas Launcher 3.4.9+ uses this managed mods folder even for a linked VODKA.
    // VodkaRoot is for data and cache. VISE still uses the actual executable's directory.
    // Binary releases live alongside, and can outlast, the old source checkout.
    // A data/cache root alone never identifies a runner.
    let linked_vodka = c
        .linked_runners
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case("vodka") && !v.trim().is_empty());
    let mut release_preferred = false;
    let launcher = crate::locations::vodka_config(lad);
    let configured = non_empty(&c.vodka_install_dir);
    let mut releases = Vec::new();
    for bin in configured
        .iter()
        .cloned()
        .chain(
            launcher
                .as_ref()
                .and_then(|v| v.paths.larp_exe.parent().map(Path::to_owned)),
        )
        .chain([lad.join("vodka")])
    {
        let exe = bin.join("vodka.exe");
        if !bin.is_absolute()
            || !crate::frameworks::plain(&exe, false)
            || releases.iter().any(|(e, _, _): &(PathBuf, _, _)| {
                e.as_os_str().eq_ignore_ascii_case(exe.as_os_str())
            })
        {
            continue;
        }
        let marker = bin.join(".al-release.txt");
        let fields = if crate::frameworks::plain(&marker, false)
            && marker.metadata().is_ok_and(|m| m.len() <= 4096)
        {
            std::fs::read_to_string(marker).unwrap_or_default()
        } else {
            String::new()
        };
        let active = fields.lines().any(|l| l.trim() == "active=1")
            && fields
                .lines()
                .any(|l| l.trim().eq_ignore_ascii_case("exe=vodka.exe"));
        let matching = launcher.as_ref().is_some_and(|cfg| {
            cfg.paths
                .larp_exe
                .as_os_str()
                .eq_ignore_ascii_case(exe.as_os_str())
        });
        let explicit = configured.as_ref().is_some_and(|p| p == &bin);
        if !active && !explicit && !matching {
            continue;
        }
        let version = fields
            .lines()
            .find_map(|l| l.strip_prefix("tag="))
            .and_then(tag);
        releases.push((
            exe,
            version,
            (matching && active, explicit, matching, active),
        ));
    }
    releases.sort_by_key(|(_, _, score)| std::cmp::Reverse(*score));
    for (exe, version, _) in releases {
        let bin = exe.parent().unwrap();
        let Some(mods) = vodka_mods(home, &c, "vodka", bin, bin, bin.join("mods")) else {
            continue;
        };
        let preferred = runner == "vodka" && !linked_vodka && !release_preferred;
        release_preferred |= preferred;
        push(
            "vodka",
            exe,
            "VODKA release".into(),
            Some(mods),
            version,
            preferred,
        );
    }
    let mut vodka_profiles = [("vodka", "VODKA"), ("vodka-rdna", "VODKA-RDNA")];
    // Two profiles can link the same exe. Keep the selected profile's paths in that case.
    if runner == "vodka-rdna" {
        vodka_profiles.reverse();
    }
    for (id, label) in vodka_profiles {
        let src = sources.join(id);
        let release = src.join("target").join("release");
        let linked = c
            .linked_runners
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(id))
            .and_then(|(_, path)| non_empty(path));
        let exe = linked
            .clone()
            .or_else(|| marker_exe(&src))
            .unwrap_or_else(|| release.join("vodka.exe"));
        if !exe.is_absolute()
            || !exe.is_file()
            || !exe
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("vodka.exe"))
        {
            continue;
        }
        let bin = exe.parent().unwrap();
        let source = if linked.is_some() {
            linked_source(bin)
        } else {
            &src
        };
        let default = if id == "vodka-rdna" {
            // An isolated local app-data root must never resolve to the player's roaming data.
            let roaming = if std::env::var_os("LOCALAPPDATA").as_deref() == Some(lad.as_os_str()) {
                let Some(path) = std::env::var_os("APPDATA") else {
                    continue;
                };
                PathBuf::from(path)
            } else {
                lad.join("Roaming")
            };
            roaming.join("app.vglalala.vodka-rdna").join("mods")
        } else {
            release.join("mods")
        };
        let Some(mods) = vodka_mods(home, &c, id, source, bin, default) else {
            tracing::warn!("Skipping {id} because the launcher's mods folder cannot be resolved");
            continue;
        };
        push(
            "vodka",
            exe,
            label.into(),
            Some(mods),
            None,
            runner == id && !release_preferred,
        );
    }
    if let Ok(rd) = std::fs::read_dir(&sources) {
        for e in rd.flatten() {
            let src = e.path();
            let id = e.file_name().to_string_lossy().to_string();
            if id.eq_ignore_ascii_case("vodka") || id.eq_ignore_ascii_case("vodka-rdna") {
                continue;
            }
            let exes = match marker_exe(&src) {
                Some(exe) => vec![exe],
                None => [
                    "vodka.exe",
                    "larp.exe",
                    "victory.exe",
                    "clancy.exe",
                    "darner.exe",
                ]
                .into_iter()
                .map(|name| src.join("target").join("release").join(name))
                .collect(),
            };
            for exe in exes {
                let name = exe
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                let build = match name.as_str() {
                    "vodka.exe" => "vodka",
                    "larp.exe" => "larpcity",
                    "victory.exe" => "victory",
                    "clancy.exe" => "clancy",
                    "darner.exe" => "darner",
                    _ => continue,
                };
                let mods = (build == "vodka").then(|| exe.parent().unwrap().join("mods"));
                push(
                    build,
                    exe,
                    pretty(&id),
                    mods,
                    None,
                    runner.eq_ignore_ascii_case(&id),
                );
            }
        }
    }

    // Darner and VIctory live next to the game files.
    let game = non_empty(&c.game_exe)
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("game_scarlett_master.exe"))
                && crate::frameworks::plain(p, false)
        })
        .and_then(|p| p.parent().map(Path::to_owned))
        .or_else(|| non_empty(&c.game_folder));
    let darner_dir = non_empty(&c.nvidia_folder).or_else(|| game.clone());
    if let Some(d) = darner_dir {
        push(
            "darner",
            d.join("darner.exe"),
            "Darner".into(),
            None,
            tag(&c.nvidia_tag),
            false,
        );
    }
    for dir in [non_empty(&c.re_victory_folder), game.clone()]
        .into_iter()
        .flatten()
    {
        push(
            "victory",
            dir.join("victory.exe"),
            "VIctory".into(),
            None,
            None,
            false,
        );
    }

    Some(AlImport {
        config_path,
        game_folder: game,
        language: tag(&c.language),
        candidates: out,
    })
}

fn pretty(id: &str) -> String {
    let mut s = id.replace(['-', '_'], " ");
    if let Some(first) = s.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn imports_cnf_vodka_and_darner() {
        let t = tempfile::tempdir().unwrap();
        let lad = t.path().join("lad");
        let home = lad.join("AmericasLauncher");
        let game = t.path().join("Game");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(lad.join("CNF-Larp-Community/bin")).unwrap();
        fs::write(lad.join("CNF-Larp-Community/bin/larp.exe"), b"x").unwrap();
        fs::create_dir_all(home.join("sources/vodka/target/release")).unwrap();
        fs::write(home.join("sources/vodka/target/release/vodka.exe"), b"x").unwrap();
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("darner.exe"), b"x").unwrap();
        let cfg = format!(
            "\u{feff}{{\"GameFolder\":{:?},\"CnfSelected\":\"Community\",\"CnfCommunityTag\":\"v1.3.1\",\"Language\":\"nl\",\"Unknown\":1}}",
            game.to_string_lossy()
        );
        fs::write(home.join("config.json"), cfg).unwrap();

        let imp = detect_in(&home, &lad).unwrap();
        assert_eq!(imp.language.as_deref(), Some("nl"));
        let ids: Vec<&str> = imp.candidates.iter().map(|c| c.build_id.as_str()).collect();
        assert_eq!(ids, ["larpcity", "vodka", "darner"]);
        let cnf = &imp.candidates[0];
        assert!(cnf.preferred);
        assert_eq!(cnf.version.as_deref(), Some("v1.3.1"));
        assert_eq!(cnf.mods_dir, Some(lad.join("CNF-Larp-Community/mods")));
        assert_eq!(
            imp.candidates[1].mods_dir.as_deref(),
            Some(home.join("sources/vodka/target/release/mods").as_path())
        );
    }

    #[test]
    fn linked_vodka_uses_managed_mods_but_local_vise_folders() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("AmericasLauncher");
        let managed = t.path().join("Custom runners");
        let release = managed.join("sources/vodka/target/release");
        let linked = t.path().join("Player copy/target/release");
        fs::create_dir_all(&home).unwrap();
        for bin in [&release, &linked] {
            fs::create_dir_all(bin).unwrap();
            fs::write(bin.join("vodka.exe"), b"x").unwrap();
        }
        let config = serde_json::json!({
            "CustomRunnersDir": managed, "VodkaRoot": t.path().join("data"),
            "LinkedRunners": {"vodka": linked.join("vodka.exe")}, "SelectedRunnerId": "vodka"
        });
        fs::write(home.join("config.json"), config.to_string()).unwrap();
        let detect = || detect_in(&home, t.path()).unwrap().candidates;
        let candidates = detect();
        assert_eq!(candidates.len(), 1);
        let v = &candidates[0];
        assert!(v.preferred);
        assert_eq!(v.exe, linked.join("vodka.exe"));
        assert_eq!(v.mods_dir, Some(release.join("mods")));
        assert_eq!(v.scripts_dir, Some(linked.join("scripts")));
        assert_eq!(v.plugins_dir, Some(linked.join("plugins")));
        for (value, expected) in [
            ("{sourceDir}/shared", t.path().join("Player copy/shared")),
            ("../mod-pack", t.path().join("Player copy/target/mod-pack")),
            ("", linked.join("mods")),
        ] {
            let options = serde_json::json!({"runners":{"VODKA":{"env":{"larp_mods_dir":value}}}});
            fs::write(home.join("launch-options.json"), options.to_string()).unwrap();
            let v = &detect()[0];
            assert_eq!(v.mods_dir, Some(expected));
            assert_eq!(v.scripts_dir, Some(linked.join("scripts")));
            assert_eq!(v.plugins_dir, Some(linked.join("plugins")));
        }
        let options = br#"{"runners":{"vodka":{"env":{"LARP_MODS_DIR":"{file:local.txt}"}}}}"#;
        fs::write(home.join("launch-options.json"), options).unwrap();
        assert!(detect().is_empty());
    }

    #[test]
    fn marker_selects_one_vodka_executable_and_ignores_the_data_root() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("AmericasLauncher");
        let src = home.join("sources/vodka");
        let release = src.join("target/release");
        let bin = src.join("custom");
        fs::create_dir_all(&release).unwrap();
        fs::create_dir_all(&bin).unwrap();
        fs::write(release.join("vodka.exe"), b"old").unwrap();
        fs::write(bin.join("vodka.exe"), b"new").unwrap();
        fs::write(src.join(".al-exe.txt"), "\u{feff}custom/vodka.exe\n").unwrap();
        fs::write(home.join("config.json"), br#"{"VodkaRoot":"data"}"#).unwrap();
        let imp = detect_in(&home, t.path()).unwrap();
        assert_eq!(imp.candidates.len(), 1);
        assert_eq!(imp.candidates[0].mods_dir, Some(release.join("mods")));
        assert_eq!(imp.candidates[0].exe, bin.join("vodka.exe"));
        assert_eq!(imp.candidates[0].scripts_dir, Some(bin.join("scripts")));
        assert_eq!(imp.candidates[0].plugins_dir, Some(bin.join("plugins")));
    }

    #[test]
    fn matching_release_precedes_legacy_build_and_keeps_runner_paths_separate() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("AmericasLauncher");
        let legacy = home.join("sources/vodka/target/release");
        let release = t.path().join("vodka");
        let roaming = t.path().join("Roaming/app.skuza.vodka");
        for p in [&legacy, &release, &roaming] {
            fs::create_dir_all(p).unwrap();
        }
        for p in [&legacy, &release] {
            fs::write(p.join("vodka.exe"), "fixture").unwrap();
        }
        fs::write(
            home.join("config.json"),
            r#"{"SelectedRunnerId":"vodka","VodkaRoot":"data","VodkaInstallDir":""}"#,
        )
        .unwrap();
        fs::write(
            release.join(".al-release.txt"),
            "exe=vodka.exe\nactive=1\ntag=v0.8.1",
        )
        .unwrap();
        fs::write(roaming.join("launcher-config.json"),serde_json::json!({"paths":{"larpExe":release.join("vodka.exe"),"modsDir":t.path().join("extra")}}).to_string()).unwrap();
        let imp = detect_in(&home, t.path()).unwrap();
        let current = imp.candidates.iter().find(|c| c.preferred).unwrap();
        assert_eq!(current.exe, release.join("vodka.exe"));
        assert_eq!(current.version.as_deref(), Some("v0.8.1"));
        assert_eq!(current.mods_dir, Some(release.join("mods")));
        assert!(
            imp.candidates
                .iter()
                .any(|c| !c.preferred && c.exe == legacy.join("vodka.exe"))
        );
    }

    #[test]
    fn missing_config_is_none() {
        let t = tempfile::tempdir().unwrap();
        assert!(detect_in(&t.path().join("nope"), t.path()).is_none());
    }

    #[test]
    fn falls_back_to_bak() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("config.json"), b"{broken").unwrap();
        fs::write(t.path().join("config.json.bak"), b"{\"Language\":\"en\"}").unwrap();
        let (p, c) = read_config(t.path()).unwrap();
        assert!(p.ends_with("config.json.bak"));
        assert_eq!(c.language, "en");
    }
}
