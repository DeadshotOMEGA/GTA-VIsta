//! Keep GTA VIsta's writes separate from aVIary. A second database cannot safely manage files
//! whose backups, disabled copies and recovery journals belong to the first manager.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::catalog::default_builds;
use crate::config::AppConfig;
use crate::engine::Target;
use crate::error::{Error, Result};
use crate::paths::{Roots, local_app_data, normalize};

fn aviary_home() -> PathBuf {
    local_app_data().join("aviary")
}

fn unreadable() -> Error {
    Error::ManagedElsewhere(
        "Cannot verify which folders aVIary manages. Check its config.json before continuing."
            .into(),
    )
}

/// Resolve junctions and aliases even for a mods directory that has not yet been created.
/// Comparing Path components keeps e.g. Games/Game2 distinct from Games/Game.
pub(crate) fn path_key(path: &Path) -> Result<PathBuf> {
    let absolute = normalize(&std::path::absolute(path).map_err(|_| unreadable())?);
    for parent in absolute.ancestors() {
        match fs::canonicalize(parent) {
            Ok(resolved) => {
                let full = resolved.join(absolute.strip_prefix(parent).unwrap());
                return Ok(PathBuf::from(full.to_string_lossy().to_lowercase()));
            }
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(_) => return Err(unreadable()),
        }
    }
    // The whole drive may be offline.
    Ok(PathBuf::from(absolute.to_string_lossy().to_lowercase()))
}

pub(crate) fn overlaps(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// Check before AppConfig::load, which can rename an unreadable config.
pub(crate) fn check_home(home: &Path) -> Result<()> {
    if overlaps(&path_key(home)?, &path_key(&aviary_home())?) {
        return Err(Error::ManagedElsewhere(
            "Choose a GTA VIsta data folder separate from aVIary.".into(),
        ));
    }
    Ok(())
}

pub(crate) struct Protected(Vec<PathBuf>);

impl Protected {
    /// Deliberately read the upstream config as bytes. Never open a session on it, rename it,
    /// recover its journals or copy any state. Recheck on each operation, even after onboarding.
    pub(crate) fn read() -> Result<Self> {
        let home = aviary_home();
        let mut protected = Self(vec![path_key(&home)?]);
        let bytes = match fs::read(home.join("config.json")) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(protected),
            Err(_) => return Err(unreadable()),
        };
        let config: AppConfig = serde_json::from_slice(&bytes).map_err(|_| unreadable())?;
        if config.schema != 1 {
            return Err(unreadable());
        }
        let builds = default_builds();
        for install in &config.installs {
            let build = builds
                .iter()
                .find(|b| b.id == install.build_id)
                .ok_or_else(unreadable)?;
            let roots = install.roots(build);
            for path in [&roots.root, &roots.exe, &roots.mods] {
                protected.0.push(path_key(path)?);
            }
        }
        Ok(protected)
    }

    pub(crate) fn check(&self, path: &Path) -> Result<()> {
        let key = path_key(path)?;
        if self.0.iter().any(|dir| overlaps(dir, &key)) {
            return Err(Error::ManagedElsewhere(
                "aVIary already manages this folder. Choose a separate game and mods folder."
                    .into(),
            ));
        }
        Ok(())
    }
}

pub(crate) fn check_target(t: Target) -> Result<()> {
    let protected = Protected::read()?;
    let Roots { root, exe, mods } = t.roots();
    protected.check(&root)?;
    if exe != root {
        protected.check(&exe)?;
    }
    protected.check(&mods)
}
