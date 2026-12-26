//! Registry data model: `builds.json`, `mods/<id>.json` and the signed `index.json` built from them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Current schema version of every registry file.
pub const SCHEMA: u32 = 1;

/// `builds.json`: the game builds GTA VIsta knows how to put mods into.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BuildsFile {
    pub schema: u32,
    pub builds: Vec<BuildDef>,
    /// Optional advisory metadata, independent of mod listings and deployment rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framework_rules: Option<crate::framework_rules::FrameworkRules>,
}

/// One kind of build (LarpCity, VODKA, ...).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BuildDef {
    pub id: String,
    pub name: String,
    /// Executable names that identify this build, e.g. `larp.exe`.
    pub exe: Vec<String>,
    /// Folders the build loads mods from. Tokens: `{exe}`, `{root}`, `{localappdata}`.
    /// The first one is where GTA VIsta puts mods (`{mods}` in install rules).
    pub mods_dirs: Vec<String>,
    /// Builds of one family (forks of the same runner, e.g. `larp`) load mods the same way: a mod that
    /// works on one should work on the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    /// Process names to look for before changing anything ("close the game first").
    #[serde(default)]
    pub processes: Vec<String>,
    /// How to start the build, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play: Option<PlayDef>,
    /// Hints that tell forks sharing one exe name apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detect: Option<DetectHints>,
    /// `false` when the exe sits inside the game folder (Darner, VIctory): mods that need files beside
    /// the exe cannot be installed there, because GTA VIsta never writes into the game folder.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub exe_files: bool,
    /// Environment variable that turns the build's mod loader off, informational.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_mods_env: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayDef {
    /// `file`: open the file at `path` (a launcher or a script next to the build).
    pub kind: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DetectHints {
    /// Files that must exist, relative to the exe folder.
    #[serde(default)]
    pub files_near_exe: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// A text file that names the fork.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marker: Option<Marker>,
}

/// A text file of the build whose first lines contain `text` (case-insensitive).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Marker {
    /// Tokens: `{exe}`, `{root}`.
    pub path: String,
    pub text: String,
}

/// Localised text: `{ "en": "...", "nl": "..." }`. English is required.
pub type Text = BTreeMap<String, String>;

/// Returns the text in `lang`, falling back to English and then to any language.
pub fn localized<'a>(text: &'a Text, lang: &str) -> &'a str {
    text.get(lang)
        .or_else(|| text.get("en"))
        .or_else(|| text.values().next())
        .map(String::as_str)
        .unwrap_or("")
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ModKind {
    #[default]
    Mod,
    /// A helper program other mods need (VISE, ViceHook).
    Framework,
}

/// `mods/<id>.json`: one mod with all its versions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModEntry {
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub author: String,
    pub homepage: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub kind: ModKind,
    #[serde(default)]
    pub category: Vec<String>,
    pub summary: Text,
    #[serde(default)]
    pub description: Text,
    #[serde(default)]
    pub how_to_use: Text,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub claims: Claims,
    #[serde(default)]
    pub requires: Vec<Requirement>,
    #[serde(default)]
    pub conflicts: Vec<String>,
    pub versions: Vec<ModVersion>,
    /// Filled in by CI when building the index: total GitHub downloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloads: Option<u64>,
    /// Filled in by CI: when the mod's repo was created (trust panel).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_created: Option<String>,
    /// Filled in by CI: GitHub stars and forks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stars: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forks: Option<u64>,
    /// For mods not on GitHub: numbers from the site they live on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_stats: Option<ExternalStats>,
}

impl ModEntry {
    /// The newest version that is still downloadable, by semver where possible, else by release date.
    pub fn latest(&self) -> Option<&ModVersion> {
        let mods = self
            .versions
            .iter()
            .any(|v| v.available && !v.version.to_ascii_lowercase().starts_with("app-v"));
        let rows = || {
            self.versions.iter().filter(|v| {
                v.available && (!mods || !v.version.to_ascii_lowercase().starts_with("app-v"))
            })
        };
        let numeric = rows().all(|v| release_number(&v.version).is_some());
        rows()
            .enumerate()
            .max_by_key(|(i, v)| {
                (
                    numeric.then(|| release_number(&v.version)),
                    v.identity.as_ref().is_some_and(|a| a.designated),
                    v.identity
                        .as_ref()
                        .and_then(|a| a.published.as_deref())
                        .unwrap_or(&v.released),
                    std::cmp::Reverse(*i),
                )
            })
            .map(|(_, v)| v)
    }

    pub fn version(&self, version: &str) -> Option<&ModVersion> {
        self.versions.iter().find(|v| v.version == version)
    }
}

/// Compares two version strings: semver when both parse (a leading `v` is ignored), else plain text.
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |s: &str| semver::Version::parse(s.trim_start_matches('v')).ok();
    match (parse(a), parse(b)) {
        (Some(x), Some(y)) => x.cmp(&y),
        _ => natural_cmp(a.trim_start_matches('v'), b.trim_start_matches('v')),
    }
}

/// Text order with numbers compared as numbers: p11.99 < p11.187, 0.8 < 0.8.5.
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn runs(s: &str) -> Vec<(bool, &str)> {
        let mut out = vec![];
        let mut start = 0;
        let bytes = s.as_bytes();
        for i in 1..=bytes.len() {
            if i == bytes.len() || bytes[i].is_ascii_digit() != bytes[start].is_ascii_digit() {
                out.push((bytes[start].is_ascii_digit(), &s[start..i]));
                start = i;
            }
        }
        out
    }
    let (x, y) = (runs(a), runs(b));
    for (p, q) in x.iter().zip(y.iter()) {
        let o = match (p, q) {
            ((true, p), (true, q)) => {
                let (p, q) = (p.trim_start_matches('0'), q.trim_start_matches('0'));
                p.len().cmp(&q.len()).then_with(|| p.cmp(q))
            }
            ((_, p), (_, q)) => p.cmp(q),
        };
        if o != std::cmp::Ordering::Equal {
            return o;
        }
    }
    x.len().cmp(&y.len())
}

#[cfg(test)]
mod version_order {
    use super::compare_versions as c;
    use std::cmp::Ordering::*;

    #[test]
    fn numbers_inside_text_compare_as_numbers() {
        assert_eq!(c("p11.99", "p11.187"), Less);
        assert_eq!(c("0.8", "0.8.5"), Less);
        assert_eq!(c("alpha-2.2", "alpha-2.10"), Less);
        assert_eq!(c("v1.2.0", "1.10.0"), Less);
        assert_eq!(c("2.1", "2.0.91"), Greater);
        assert_eq!(c("1.0.0-alpha", "1.0.0"), Less);
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Claims {
    /// Files only one enabled mod may own, e.g. `{exe}/xinput1_4.dll`.
    #[serde(default)]
    pub files: Vec<String>,
    /// Keys the mod uses; overlap is only a warning.
    #[serde(default)]
    pub hotkeys: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Requirement {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BuildStatus {
    Works,
    Untested,
    Broken,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReleaseIdentity {
    pub asset_id: u64,
    pub uploaded: Option<String>,
    pub published: Option<String>,
    pub designated: bool,
}

impl ReleaseIdentity {
    pub fn same_asset(&self, other: &Self) -> bool {
        self.asset_id == other.asset_id && self.uploaded == other.uploaded
    }
}

/// Only comparable release numbers establish upgrade order. Sort labels separately.
pub fn release_number(raw: &str) -> Option<(Vec<u64>, u8, u64)> {
    static RX: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)^v?([0-9]+(?:[.][0-9]+)*)(?:[-.]?(alpha|beta|rc)[.-]?([0-9]*))?(?:[+][a-z0-9_.-]+)?$").unwrap()
    });
    let c = RX.captures(raw.trim())?;
    let mut nums = c[1]
        .split('.')
        .map(|s| s.parse::<u64>().ok())
        .collect::<Option<Vec<_>>>()?;
    while nums.last() == Some(&0) {
        nums.pop();
    }
    let rank = match c.get(2).map(|s| s.as_str().to_ascii_lowercase()).as_deref() {
        Some("alpha") => 0,
        Some("beta") => 1,
        Some("rc") => 2,
        _ => 3,
    };
    let rev = c
        .get(3)
        .map(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("0")
        .parse()
        .ok()?;
    if nums
        .iter()
        .chain([&rev])
        .any(|&v| v > 9_007_199_254_740_991)
    {
        return None;
    }
    Some((nums, rank, rev))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModVersion {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<ReleaseIdentity>,
    pub version: String,
    #[serde(default)]
    pub released: String,
    pub asset: Asset,
    #[serde(default)]
    pub builds: BTreeMap<String, BuildStatus>,
    pub install: Vec<InstallRule>,
    #[serde(default)]
    pub keep_on_update: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub launch: Vec<Launch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installer: Option<Installer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ini: Vec<IniSetting>,
    /// Optional parts the user can add once the mod is in (e.g. local voices).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras: Vec<Extra>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed: Option<Review>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changelog: Option<Text>,
    /// Helpers this version brings its own copy of (VISE brings a ViceHook of its own).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provides: Vec<Provide>,
    /// `false` once CI finds the download link dead. Versions are never removed.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub available: bool,
}

impl ModVersion {
    /// Status for a build; builds that are not listed count as untested.
    pub fn status_for(&self, build_id: &str) -> BuildStatus {
        self.builds
            .get(build_id)
            .copied()
            .unwrap_or(BuildStatus::Untested)
    }
}

fn yes() -> bool {
    true
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_true(b: &bool) -> bool {
    *b
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Asset {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

/// A helper a version brings its own copy of. While a mod with it is on, mods that need that helper
/// run on this copy: their files for `{mods}` go to `plugins` instead, and the helper itself stays off.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Provide {
    /// Id of the helper, e.g. `vicehook`.
    pub id: String,
    /// The helper's version this copy matches, checked against a mod's `min`.
    pub version: String,
    /// The folder this copy loads the helper's plugins from, e.g. `{exe}/plugins/`.
    pub plugins: String,
}

/// Where files from the zip go. `from` is a path or glob inside the zip, `to` starts with `{exe}` or `{mods}`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstallRule {
    pub from: String,
    pub to: String,
    /// The rule may place programs (`.exe` only; never scripts). Set by a curator, never guessed.
    #[serde(default, skip_serializing_if = "is_false")]
    pub program: bool,
}

/// A program of the mod that GTA VIsta can start with a button, once it is placed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Launch {
    /// Path inside the archive; a `program` rule must place it.
    pub from: String,
    /// Button text, e.g. `{ "en": "Open VI-MP" }`.
    pub label: Text,
}

/// A mod that only its own installer can put in place. GTA VIsta downloads and checks it, starts it,
/// and starts it again to take the mod out. Used only when the files cannot be placed directly.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Installer {
    /// The installer inside the download (for a single-file download: its file name).
    pub file: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub install_args: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uninstall_args: Vec<String>,
    /// What to press in the installer to take the mod out, when it has no uninstall switch.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub uninstall_help: Text,
}

/// One `key = value` a mod needs in an ini file of another mod (e.g. `vise.ini`). Set when the mod
/// is switched on, put back when it is switched off or removed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IniSetting {
    /// Token path of the ini file, e.g. `{exe}/vise.ini`.
    pub file: String,
    #[serde(default)]
    pub section: String,
    pub key: String,
    pub value: String,
}

/// An optional part of a mod that GTA VIsta sets up on request once the mod is in, such as a local voice
/// service: a Python runtime with packages, some downloaded files and a few ini values. GTA VIsta does
/// every step itself from what this entry lists (pinned packages with their hashes, files with their
/// hashes); it never runs a script from the mod. It lives in GTA VIsta's data folder, not in the build.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Extra {
    /// Short id, unique within the version, e.g. `local-voices`.
    pub id: String,
    pub label: Text,
    /// What it adds and what it needs (graphics card, disk space), shown before it starts.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub about: Text,
    /// Disk space it takes once set up, in MB. GTA VIsta does not start with less free space than this.
    pub disk_mb: u64,
    /// Files of the installed mod copied into the extra's folder (e.g. the service's script).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copy: Vec<ExtraCopy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub python: Option<PythonEnv>,
    /// Files downloaded into the extra's folder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<ExtraFile>,
    /// ini values set once it is set up; `{extra}` in a value is the extra's folder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ini: Vec<IniSetting>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExtraCopy {
    /// Token path of a file the mod placed, e.g. `{mods}/LeonidaVoices/service/server.py`.
    pub from: String,
    /// Path inside the extra's folder.
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExtraFile {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    /// Path inside the extra's folder.
    pub to: String,
}

/// A Python environment made with uv: a managed Python of `version` and pinned packages.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PythonEnv {
    /// e.g. `3.12`.
    pub version: String,
    /// Folder of the environment inside the extra's folder.
    #[serde(default = "default_venv")]
    pub venv: String,
    /// Installed in order; each from its own package index.
    pub groups: Vec<PackageGroup>,
}

fn default_venv() -> String {
    "venv".into()
}

/// Packages from one index. Every line is `name==version --hash=sha256:<hex>` (one or more hashes):
/// the full, resolved list, installed without resolving anything else and without building.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackageGroup {
    pub index: String,
    pub packages: Vec<String>,
}

/// Package indexes an extra may use.
pub const PACKAGE_INDEXES: &[&str] = &[
    "https://pypi.org/simple",
    "https://download.pytorch.org/whl/",
];

/// Popularity numbers from a site other than GitHub, filled in by a curator.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExternalStats {
    /// Site name as shown, e.g. "Nexus Mods".
    pub site: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloads: Option<u64>,
    /// Likes, endorsements or upvotes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub likes: Option<u64>,
    /// Date the numbers were read (YYYY-MM-DD).
    pub checked: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Review {
    pub by: String,
    pub on: String,
    #[serde(default)]
    pub notes: String,
}

/// `index.json`: everything the app needs in one signed file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Index {
    pub schema: u32,
    pub generated: String,
    pub builds: Vec<BuildDef>,
    pub mods: Vec<ModEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framework_rules: Option<crate::framework_rules::FrameworkRules>,
}
