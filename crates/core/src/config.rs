//! GTA VIsta's own settings: the game installs it manages, mod sources and preferences.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::crypto::sha256_bytes;
use crate::error::{IoContext, Result};
use crate::model::BuildDef;
use crate::paths::{Roots, expand_build_template, normalize};

/// How an install was found.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Scan,
    AmericasLauncher,
    Manual,
}

/// One game build GTA VIsta manages.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Install {
    pub id: String,
    pub build_id: String,
    /// Full path of the build's exe.
    pub exe: PathBuf,
    /// Shown to the user, e.g. "LarpCeption (LarpCity)".
    pub label: String,
    pub origin: Origin,
    /// Where mods go, when it differs from the build's default (Americas Launcher starts VODKA with
    /// `LARP_MODS_DIR` pointing elsewhere).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mods_dir: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

impl Install {
    /// Stable id from the exe path (case-insensitive, as Windows paths are).
    pub fn id_for(exe: &Path) -> String {
        let norm = normalize(exe).to_string_lossy().to_lowercase();
        sha256_bytes(norm.as_bytes())[..12].to_string()
    }

    pub fn exe_dir(&self) -> PathBuf {
        self.exe.parent().map(Path::to_path_buf).unwrap_or_default()
    }

    /// The build root: the exe folder, or its parent when the exe lives in `bin`.
    pub fn root(&self) -> PathBuf {
        build_root(&self.exe_dir())
    }

    pub fn roots(&self, build: &BuildDef) -> Roots {
        let exe = self.exe_dir();
        let root = self.root();
        let mods = match &self.mods_dir {
            Some(m) => m.clone(),
            None => build
                .mods_dirs
                .first()
                .map(|t| expand_build_template(t, &exe, &root))
                .unwrap_or_else(|| exe.join("mods")),
        };
        Roots { exe, root, mods }
    }
}

/// The exe folder, or its parent when the exe lives in `bin`.
pub fn build_root(exe_dir: &Path) -> PathBuf {
    let is_bin = exe_dir
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("bin"));
    match (is_bin, exe_dir.parent()) {
        (true, Some(p)) => p.to_path_buf(),
        _ => exe_dir.to_path_buf(),
    }
}

/// A place mods come from besides the official list.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceKind {
    /// Another mod list in GTA VIsta's format. With a public key it is verified like the official one.
    Registry {
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        public_key: Option<String>,
    },
    /// A mod author's GitHub repo: GTA VIsta follows its releases. Not checked by GTA VIsta's curators.
    Github { owner: String, repo: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceConfig {
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub kind: SourceKind,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

/// What the user decided about importing Americas Launcher's settings.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ImportChoice {
    Imported,
    Declined,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppConfig {
    pub schema: u32,
    #[serde(default)]
    pub installs: Vec<Install>,
    #[serde(default)]
    pub active: Option<String>,
    /// `None` follows the Windows language.
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default = "dark")]
    pub theme: String,
    #[serde(default)]
    pub sources: Vec<SourceConfig>,
    #[serde(default)]
    pub first_run_done: bool,
    #[serde(default)]
    pub americas_import: Option<ImportChoice>,
    #[serde(default)]
    pub safety_notice_seen: bool,
    /// Overrides the official index URL (testing, mirrors).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub official_index_url: Option<String>,
}

fn dark() -> String {
    "dark".into()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema: 1,
            installs: vec![],
            active: None,
            language: None,
            theme: dark(),
            sources: vec![],
            first_run_done: false,
            americas_import: None,
            safety_notice_seen: false,
            official_index_url: None,
        }
    }
}

impl AppConfig {
    /// Loads the config; a missing file gives the defaults, a broken one is kept aside as `.corrupt`.
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(c) => Ok(c),
                Err(e) => {
                    tracing::warn!(
                        "config is unreadable ({e}); keeping it as .corrupt and starting fresh"
                    );
                    let _ = std::fs::rename(path, path.with_extension("json.corrupt"));
                    Ok(Self::default())
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).ctx(|| format!("reading {}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        write_json_atomic(path, self)
    }

    pub fn active_install(&self) -> Option<&Install> {
        let id = self.active.as_ref()?;
        self.installs.iter().find(|i| &i.id == id)
    }

    /// Adds an install, or updates the one with the same exe. Makes it active when none is.
    pub fn upsert_install(&mut self, install: Install) -> String {
        let id = install.id.clone();
        if let Some(existing) = self.installs.iter_mut().find(|i| i.id == id) {
            *existing = install;
        } else {
            self.installs.push(install);
        }
        if self.active.is_none() {
            self.active = Some(id.clone());
        }
        id
    }
}

/// Writes JSON through a temporary file and a rename, so a crash never leaves half a file.
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ctx(|| format!("creating {}", parent.display()))?;
    }
    let tmp = path.with_extension("tmp");
    let bytes = serde_json::to_vec_pretty(value).ctx(|| path.display().to_string())?;
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp).ctx(|| format!("writing {}", tmp.display()))?;
        f.write_all(&bytes)
            .ctx(|| format!("writing {}", tmp.display()))?;
        f.sync_all().ctx(|| format!("writing {}", tmp.display()))?;
    }
    std::fs::rename(&tmp, path).ctx(|| format!("saving {}", path.display()))
}
