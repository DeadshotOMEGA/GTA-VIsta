//! Everything a front end needs in one place: the config, the engine and the catalog. Shared by
//! `gtavista-cli` and the desktop app so both behave the same.

use std::path::PathBuf;
use std::sync::Arc;

use crate::catalog::{self, Catalog};
use crate::config::{AppConfig, Install, Origin};
use crate::detect::{self, Detected};
use crate::engine::{Engine, ProcessProbe, SystemProbe, Target};
use crate::error::{Error, Result};
use crate::model::BuildDef;
use crate::net::{Http, Net};
use crate::ownership;
use crate::paths::{DataDirs, data_home};
use crate::state::InstallState;

pub struct Session {
    pub dirs: DataDirs,
    pub config: AppConfig,
    pub engine: Engine,
}

impl Session {
    /// Opens GTA VIsta's data folder (`GTAVISTA_HOME` or `%LOCALAPPDATA%\GTAVista`).
    pub fn open() -> Result<Self> {
        Self::open_at(data_home(), Arc::new(Net::new()?), Arc::new(SystemProbe))
    }

    pub fn open_at(
        home: PathBuf,
        http: Arc<dyn Http>,
        probe: Arc<dyn ProcessProbe>,
    ) -> Result<Self> {
        ownership::check_home(&home)?;
        let dirs = DataDirs::new(home);
        let config = AppConfig::load(&dirs.config_file())?;
        http.configure(&dirs);
        let engine = Engine::new(dirs.clone(), http, probe);
        let mut s = Self {
            dirs,
            config,
            engine,
        };
        s.refine_builds();
        Ok(s)
    }

    /// Corrects installs saved under another fork with the same exe name, e.g. larp-more-better added
    /// as LarpCity before GTA VIsta could tell them apart. The install keeps its id, so its mods stay.
    fn refine_builds(&mut self) {
        let builds = self.builds_offline();
        for i in &mut self.config.installs {
            let Some(d) = detect::identify(&i.exe, &builds) else {
                continue;
            };
            let Some(old) = builds.iter().find(|b| b.id == i.build_id) else {
                continue;
            };
            if d.build_id == old.id {
                continue;
            }
            if i.label == detect::label_for(&i.exe, old) {
                i.label = d.label;
            }
            i.build_id = d.build_id;
        }
    }

    /// What "Play" opens: the build's own launcher, else Americas Launcher when that set the build up.
    pub fn play_target(&self, t: Target) -> Option<PathBuf> {
        self.engine.play_target(t).or_else(|| {
            let from_al = t.install.origin == Origin::AmericasLauncher
                || crate::americas::detect().is_some_and(|i| i.has_exe(&t.install.exe));
            from_al.then(crate::americas::launcher_exe).flatten()
        })
    }

    pub fn save(&self) -> Result<()> {
        self.config.save(&self.dirs.config_file())
    }

    /// Loads every source. Never fails: problems are listed in the catalog.
    pub fn catalog(&self) -> Catalog {
        let build = self.config.active_install().map(|i| i.build_id.clone());
        catalog::load(
            self.engine.http.as_ref(),
            &self.dirs,
            &self.config,
            build.as_deref(),
        )
    }

    /// Build definitions without going online (verified cached index, else built-in).
    pub fn builds_offline(&self) -> Vec<BuildDef> {
        catalog::verified_offline_builds(&self.dirs)
    }

    pub fn install(&self, id: Option<&str>) -> Result<&Install> {
        match id {
            Some(id) => self
                .config
                .installs
                .iter()
                .find(|i| i.id == id || i.label.eq_ignore_ascii_case(id)),
            None => self.config.active_install(),
        }
        .ok_or_else(|| Error::NotFound("no game chosen yet".into()))
    }

    /// Resolves an install and its build definition.
    pub fn target<'a>(&'a self, builds: &'a [BuildDef], id: Option<&str>) -> Result<Target<'a>> {
        let install = self.install(id)?;
        Self::checked_target(install, builds)
    }

    fn checked_target<'a>(install: &'a Install, builds: &'a [BuildDef]) -> Result<Target<'a>> {
        let build = builds
            .iter()
            .find(|b| b.id == install.build_id)
            .ok_or_else(|| Error::NotFound(format!("unknown build '{}'", install.build_id)))?;
        let target = Target { install, build };
        ownership::check_target(target)?;
        Ok(target)
    }

    /// Adds a detected build as an install and returns its id.
    pub fn add_detected(
        &mut self,
        d: &Detected,
        origin: Origin,
        mods_dir: Option<PathBuf>,
        version: Option<String>,
    ) -> Result<String> {
        let id = Install::id_for(&d.exe);
        // A folder scan knows the exe but cannot reconstruct launcher overrides.
        if origin != Origin::AmericasLauncher
            && let Some(existing) = self.config.installs.iter().find(|i| i.id == id)
            && existing.origin == Origin::AmericasLauncher
        {
            Self::checked_target(existing, &self.builds_offline())?;
            return Ok(id);
        }
        let mods_dir = self
            .config
            .locations
            .get(&id)
            .and_then(|p| p.mods.clone())
            .or(mods_dir);
        let install = Install {
            id,
            build_id: d.build_id.clone(),
            exe: d.exe.clone(),
            label: d.label.clone(),
            origin,
            mods_dir,
            version,
        };
        let builds = self.builds_offline();
        let target = Self::checked_target(&install, &builds)?;
        self.check_install_paths(target, &builds, &[])?;
        Ok(self.config.upsert_install(install))
    }

    /// State paths are relative to the saved roots. A reimport must never silently redirect
    /// uninstall, repair or rollback to a different folder, or share another install's mods.
    pub(crate) fn check_install_paths(
        &self,
        target: Target,
        builds: &[BuildDef],
        pending: &[Install],
    ) -> Result<()> {
        let new = target.roots().mods;
        let new_key = ownership::path_key(&new)?;
        if target.install.build_id == "vodka" {
            let bin = target.install.exe_dir();
            for path in [
                bin.join("scripts"),
                bin.join("plugins"),
                self.dirs.home.clone(),
            ] {
                if ownership::overlaps(&new_key, &ownership::path_key(&path)?) {
                    return Err(Error::ImportConflict(format!(
                        "Choose a separate mods folder. {} overlaps {}.",
                        new.display(),
                        path.display()
                    )));
                }
            }
        }
        for old in self.config.installs.iter().chain(pending) {
            let Some(build) = builds.iter().find(|b| b.id == old.build_id) else {
                continue;
            };
            let previous = old.roots(build).mods;
            let old_key = ownership::path_key(&previous)?;
            if old.id != target.install.id {
                if ownership::overlaps(&new_key, &old_key) {
                    return Err(Error::ImportConflict(format!(
                        "{} and {} would share mods folders ({} and {}). Choose separate folders.",
                        target.install.label,
                        old.label,
                        new.display(),
                        previous.display()
                    )));
                }
            } else if new_key != old_key {
                let state = InstallState::load(&self.dirs, &old.id)?;
                if !state.mods.is_empty()
                    || !state.backups.is_empty()
                    || !state.foreign_disabled.is_empty()
                    || state.safe_mode.is_some()
                    || !state.created_dirs.is_empty()
                    || crate::tx::journal_path(&self.dirs, &old.id).exists()
                    || crate::tx::steps_path(&self.dirs, &old.id).exists()
                {
                    return Err(Error::ImportConflict(format!(
                        "{} still uses {}. Finish recovery and remove managed mods before switching to {}.",
                        old.label,
                        previous.display(),
                        new.display()
                    )));
                }
            }
        }
        Ok(())
    }

    /// Imports the builds Americas Launcher set up. Returns the ids added; makes the launcher's preferred
    /// build active. Takes the launcher's language when GTA VIsta has none yet.
    pub fn import_americas(&mut self) -> Result<Vec<String>> {
        let imp = crate::americas::detect()
            .ok_or_else(|| Error::NotFound("Americas Launcher settings".into()))?;
        let builds = self.builds_offline();
        // Preflight all candidates before modifying even the in-memory config. An error must
        // not leave a partial import that a later settings change would persist.
        let mut pending = vec![];
        let mut preferred = None;
        for c in &imp.candidates {
            if !builds.iter().any(|b| b.id == c.build_id) {
                continue;
            }
            let id = Install::id_for(&c.exe);
            if crate::tx::journal_path(&self.dirs, &id).exists()
                || crate::tx::steps_path(&self.dirs, &id).exists()
            {
                return Err(Error::ImportConflict(
                    "Finish pending game recovery before importing launcher settings.".into(),
                ));
            }
            let install = Install {
                id: id.clone(),
                build_id: c.build_id.clone(),
                exe: c.exe.clone(),
                label: format!("{} (Americas Launcher)", c.label),
                origin: Origin::AmericasLauncher,
                mods_dir: self
                    .config
                    .locations
                    .get(&id)
                    .and_then(|p| p.mods.clone())
                    .or_else(|| {
                        self.config
                            .installs
                            .iter()
                            .find(|i| i.id == id && i.origin == Origin::Manual)
                            .and_then(|i| i.mods_dir.clone())
                    })
                    .or_else(|| c.mods_dir.clone()),
                version: c.version.clone(),
            };
            let target = Self::checked_target(&install, &builds)?;
            self.check_install_paths(target, &builds, &pending)?;
            if c.preferred && preferred.is_none() {
                preferred = Some(install.id.clone());
            }
            pending.push(install);
        }
        if pending.is_empty() {
            return Err(Error::NotFound(
                "No supported launcher build with a resolved mods folder".into(),
            ));
        }
        let ids: Vec<_> = pending
            .into_iter()
            .map(|i| self.config.upsert_install(i))
            .collect();
        if let Some(p) = preferred.or_else(|| ids.first().cloned()) {
            self.config.active = Some(p);
        }
        if self.config.language.is_none()
            && let Some(l) = imp.language.filter(|l| l == "nl" || l == "en")
        {
            self.config.language = Some(l);
        }
        self.config.americas_import = Some(crate::config::ImportChoice::Imported);
        self.refine_builds();
        Ok(ids)
    }

    /// Finds builds in a folder the user picked.
    pub fn resolve_folder(&self, folder: &std::path::Path) -> Vec<Detected> {
        detect::resolve_folder(folder, &self.builds_offline())
    }

    /// Removes an install from GTA VIsta (its mods stay in the game unless removed first).
    pub fn remove_install(&mut self, id: &str) -> Result<()> {
        self.config.installs.retain(|i| i.id != id);
        self.config.locations.remove(id);
        if self.config.active.as_deref() == Some(id) {
            self.config.active = self.config.installs.first().map(|i| i.id.clone());
        }
        crate::state::forget(&self.dirs, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn corrects_a_fork_saved_as_larpcity() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("my-larp");
        let exe = root.join("bin").join("larp.exe");
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::write(&exe, b"x").unwrap();
        fs::write(root.join("larp-launcher.exe"), b"x").unwrap();
        let home = t.path().join("home");
        let mut config = AppConfig::default();
        let id = config.upsert_install(Install {
            id: Install::id_for(&exe),
            build_id: "larpcity".into(),
            exe: exe.clone(),
            label: "my-larp (LarpCity)".into(),
            origin: Origin::Manual,
            mods_dir: None,
            version: None,
        });
        config
            .save(&DataDirs::new(home.clone()).config_file())
            .unwrap();

        let s =
            Session::open_at(home, Arc::new(Net::new().unwrap()), Arc::new(SystemProbe)).unwrap();
        let i = s.install(None).unwrap();
        assert_eq!(
            (i.id.as_str(), i.build_id.as_str()),
            (id.as_str(), "larp-more-better")
        );
        assert_eq!(i.label, "my-larp (larp-more-better)");
        let builds = s.builds_offline();
        assert_eq!(
            s.play_target(s.target(&builds, None).unwrap()),
            Some(root.join("larp-launcher.exe"))
        );
    }

    #[test]
    fn play_opens_americas_launcher_only_for_its_own_builds() {
        let t = tempfile::tempdir().unwrap();
        let exe = t.path().join("darner.exe");
        fs::write(&exe, b"x").unwrap();
        let mut s = Session::open_at(
            t.path().join("home"),
            Arc::new(Net::new().unwrap()),
            Arc::new(SystemProbe),
        )
        .unwrap();
        let builds = s.builds_offline();
        let d = detect::identify(&exe, &builds).unwrap();
        s.add_detected(&d, Origin::Manual, None, None).unwrap();
        assert_eq!(s.play_target(s.target(&builds, None).unwrap()), None);
        s.add_detected(&d, Origin::AmericasLauncher, None, None)
            .unwrap();
        assert_eq!(
            s.play_target(s.target(&builds, None).unwrap()),
            crate::americas::launcher_exe()
        );
    }
}
