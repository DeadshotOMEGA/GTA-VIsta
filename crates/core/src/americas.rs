//! Reads Americas Launcher's settings (read-only) so the user does not have to pick folders again.
//!
//! Americas Launcher (github.com/isaac-btw/AmericasLauncher) keeps everything in
//! `%LOCALAPPDATA%\AmericasLauncher\config.json`. Empty folder fields mean its defaults.
//! GTA VIsta never writes to Americas Launcher's files.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::paths::local_app_data;

/// The fields GTA VIsta uses. Unknown fields are ignored, so new launcher versions keep working.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct AlConfig {
    pub game_folder: String,
    pub game_exe: String,
    pub vodka_root: String,
    pub cnf_folder: String,
    pub cnf_community_folder: String,
    pub cnf_amd_folder: String,
    pub cnf_community_tag: String,
    pub cnf_tag: String,
    pub cnf_amd_tag: String,
    pub cnf_selected: String,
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
            out.push(AlCandidate {
                build_id: build.into(),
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
        let preferred = selected == key || (selected.is_empty() && key == "community");
        push(
            "larpcity",
            dir.join("bin").join("larp.exe"),
            label.to_string(),
            None,
            tag(t),
            preferred,
        );
    }

    // Runners built from source: <runners root>\sources\<id>\<exe>.
    let runners_root = non_empty(&c.custom_runners_dir).unwrap_or_else(|| home.to_path_buf());
    if let Ok(rd) = std::fs::read_dir(runners_root.join("sources")) {
        for e in rd.flatten() {
            let src = e.path();
            let id = e.file_name().to_string_lossy().to_string();
            let mut exes = vec![];
            if let Ok(marker) = std::fs::read_to_string(src.join(".al-exe.txt")) {
                exes.push(src.join(marker.trim()));
            }
            for name in [
                "vodka.exe",
                "larp.exe",
                "victory.exe",
                "clancy.exe",
                "darner.exe",
            ] {
                exes.push(src.join("target").join("release").join(name));
            }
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
                // Americas Launcher starts VODKA with LARP_MODS_DIR = <VodkaRoot>\mods.
                let mods = (build == "vodka").then(|| {
                    non_empty(&c.vodka_root)
                        .unwrap_or_else(|| lad.join("larp"))
                        .join("mods")
                });
                let label = if build == "vodka" {
                    "VODKA".to_string()
                } else {
                    pretty(&id)
                };
                push(build, exe, label, mods, None, false);
            }
        }
    }

    // Darner and VIctory live next to the game files.
    let game = non_empty(&c.game_folder);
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
        assert_eq!(
            imp.candidates[1].mods_dir.as_deref(),
            Some(lad.join("larp").join("mods").as_path())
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
