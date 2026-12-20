//! What GTA VIsta has put into one build: every file, who owns it and whether it is on.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::write_json_atomic;
use crate::error::{IoContext, Result};
use crate::model::ModKind;
use crate::paths::{DataDirs, RootToken, TokenPath};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileRecord {
    pub path: TokenPath,
    /// Path inside the mod's archive, to restore the file from the library.
    #[serde(default)]
    pub from: String,
    pub sha256: String,
    pub size: u64,
}

/// A file that was in the way and that GTA VIsta set aside, to be put back on uninstall.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupRecord {
    pub original: TokenPath,
    /// Path inside `backups\<install-id>\`.
    pub stored: String,
    pub sha256: String,
    /// The mod whose install moved it.
    pub for_mod: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstalledMod {
    /// Catalog key: the mod id for the official list, `<source>/<id>` otherwise.
    pub key: String,
    pub id: String,
    pub name: String,
    pub source: String,
    pub version: String,
    pub enabled: bool,
    #[serde(default)]
    pub kind: ModKind,
    pub files: Vec<FileRecord>,
    #[serde(default)]
    pub claims: Vec<TokenPath>,
    /// Keys of mods this one needs.
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub keep_on_update: Vec<TokenPath>,
    pub installed_at: String,
    #[serde(default)]
    pub how_to_use: BTreeMap<String, String>,
    /// Programs of the mod that GTA VIsta may start (each one of `files`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub programs: Vec<ProgramRecord>,
    /// Set for a mod that its own installer put in place; it has no `files`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installer: Option<InstallerRecord>,
    /// ini values this mod set while it is on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ini: Vec<IniRecord>,
    /// Optional parts set up for this mod (they live in GTA VIsta's data folder).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras: Vec<ExtraRecord>,
    /// Helpers this mod brings its own copy of (from its version's `provides`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provides: Vec<ProvideRecord>,
    /// Set while the mod runs on another mod's copy of a helper (a ViceHook mod on VISE): its files
    /// for `{mods}` are in that mod's plugins folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<HostRecord>,
    /// Set on a helper that GTA VIsta switched off because this mod brings its own copy of it; it comes
    /// back on once that copy is gone. Any other switch clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off_for: Option<String>,
    /// Fingerprint of the list entry's rules for this version when it was placed. When the list changes
    /// them for the same version, GTA VIsta places it again. Missing in records from before 0.1.7.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<String>,
}

/// A helper an installed mod brings its own copy of.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProvideRecord {
    /// Key of the helper it stands in for (as in `requires`).
    pub key: String,
    pub version: String,
    pub plugins: TokenPath,
    /// The helper's own files in the mods folder (`{mods}/ViceHook.dll`). A copy placed there by
    /// someone else, such as the one VIctory Bogdy ships, goes off while this mod is on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<TokenPath>,
}

/// The mod whose copy of a helper a mod runs on, and the folder its `{mods}` files moved to.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HostRecord {
    pub key: String,
    /// Key of the helper it stands in for.
    pub helper: String,
    pub plugins: TokenPath,
    /// The mod's files that moved there (they go back to the mods folder).
    #[serde(default)]
    pub files: Vec<TokenPath>,
}

/// An optional part GTA VIsta set up for a mod.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExtraRecord {
    pub id: String,
    /// The folder it lives in.
    pub dir: std::path::PathBuf,
    /// Hash of the entry it was set up from; a different one means the mod's new version wants it
    /// set up again.
    pub spec: String,
    pub installed_at: String,
    /// ini values it set (kept until the part or the mod is removed).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ini: Vec<IniRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProgramRecord {
    pub label: BTreeMap<String, String>,
    pub path: TokenPath,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstallerRecord {
    /// Path inside the library copy of this version.
    pub file: String,
    #[serde(default)]
    pub uninstall_args: Vec<String>,
    #[serde(default)]
    pub uninstall_help: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IniRecord {
    pub file: TokenPath,
    #[serde(default)]
    pub section: String,
    pub key: String,
    pub value: String,
    /// What was there before (`None`: the key was missing). Only meaningful while `applied`.
    #[serde(default)]
    pub previous: Option<String>,
    #[serde(default)]
    pub applied: bool,
}

/// Mods that "Play without mods" switched off, to switch back on later.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SafeMode {
    pub ours: Vec<String>,
    pub foreign: Vec<TokenPath>,
    pub since: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstallState {
    pub schema: u32,
    pub install_id: String,
    #[serde(default)]
    pub mods: BTreeMap<String, InstalledMod>,
    #[serde(default)]
    pub backups: Vec<BackupRecord>,
    /// Manually placed files GTA VIsta switched off (renamed to `.off`).
    #[serde(default)]
    pub foreign_disabled: Vec<TokenPath>,
    /// Of those, the ones switched off because a mod that is on brings its own copy (path -> that
    /// mod's key). They come back on when it goes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub foreign_off_for: BTreeMap<String, String>,
    #[serde(default)]
    pub safe_mode: Option<SafeMode>,
    /// Folders GTA VIsta created in the build (removed again once empty).
    #[serde(default)]
    pub created_dirs: Vec<TokenPath>,
    /// Saved mod lists (the active one is kept up to date from what is on when switching away).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lists: Vec<crate::lists::ModList>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_list: Option<String>,
    /// Mods kept at an older version on purpose: no update is offered for them.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub pinned: BTreeSet<String>,
}

impl InstallState {
    pub fn new(install_id: &str) -> Self {
        Self {
            schema: 1,
            install_id: install_id.into(),
            mods: BTreeMap::new(),
            backups: vec![],
            foreign_disabled: vec![],
            foreign_off_for: BTreeMap::new(),
            safe_mode: None,
            created_dirs: vec![],
            lists: vec![],
            active_list: None,
            pinned: BTreeSet::new(),
        }
    }

    pub fn path(dirs: &DataDirs, install_id: &str) -> std::path::PathBuf {
        dirs.state().join(format!("{install_id}.json"))
    }

    pub fn load(dirs: &DataDirs, install_id: &str) -> Result<Self> {
        let p = Self::path(dirs, install_id);
        match std::fs::read(&p) {
            Ok(b) => serde_json::from_slice(&b).ctx(|| p.display().to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::new(install_id)),
            Err(e) => Err(e).ctx(|| format!("reading {}", p.display())),
        }
    }

    pub fn save(&self, dirs: &DataDirs) -> Result<()> {
        write_json_atomic(&Self::path(dirs, &self.install_id), self)
    }

    /// The mod that owns a path (on or off), if any.
    pub fn owner_of(&self, path: &TokenPath) -> Option<&InstalledMod> {
        let key = path.to_string().to_lowercase();
        self.mods.values().find(|m| {
            m.files
                .iter()
                .any(|f| f.path.to_string().to_lowercase() == key)
        })
    }

    /// Installed mods that need `key`, and the mods that run on its copy of a helper.
    pub fn dependents(&self, key: &str) -> Vec<&InstalledMod> {
        self.mods
            .values()
            .filter(|m| {
                m.requires.iter().any(|r| r == key) || m.host.as_ref().is_some_and(|h| h.key == key)
            })
            .collect()
    }

    /// Whether `d` runs on `key`'s copy of a helper and can go back to the helper itself (it is
    /// installed) when `key` goes off or away, rather than going with it.
    pub fn goes_back_to_helper(&self, d: &InstalledMod, key: &str) -> bool {
        !d.requires.iter().any(|r| r == key)
            && d.host
                .as_ref()
                .is_some_and(|h| h.key == key && self.mods.contains_key(&h.helper))
    }

    /// The mod that is on and brings its own copy of helper `key`, with that copy.
    pub fn provider(&self, key: &str) -> Option<(&InstalledMod, &ProvideRecord)> {
        self.mods
            .values()
            .filter(|m| m.enabled)
            .find_map(|m| m.provides.iter().find(|p| p.key == key).map(|p| (m, p)))
    }
}

/// Removes the state file of an install (when the user removes the install from GTA VIsta).
pub fn forget(dirs: &DataDirs, install_id: &str) -> Result<()> {
    let p = InstallState::path(dirs, install_id);
    match std::fs::remove_file(&p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).ctx(|| p.display().to_string()),
    }
}

/// Where a switched-off file of mod `key` is kept when its `.off` name is taken by another mod's copy
/// of the same file (several mods ship their own `ViceHook.dll`): in GTA VIsta's data folder, one place
/// per mod, so every switched-off copy survives.
pub fn parked_path(
    dirs: &DataDirs,
    install_id: &str,
    key: &str,
    p: &TokenPath,
) -> std::path::PathBuf {
    let mut out = dirs
        .home
        .join("parked")
        .join(install_id)
        .join(key.replace(['/', '\\', ':'], "~"))
        .join(match p.root {
            RootToken::Exe => "exe",
            RootToken::Mods => "mods",
        });
    for seg in p.rel.split('/').filter(|s| !s.is_empty()) {
        out.push(seg);
    }
    out
}

/// `<path>.off`: the name of a switched-off file.
pub fn off_path(p: &Path) -> std::path::PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".off");
    std::path::PathBuf::from(s)
}
