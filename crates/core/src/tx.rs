//! A journaled set of file changes in a build folder.
//!
//! Every step is written to the journal *before* it is carried out, and each step can be undone. Steps are
//! appended one line at a time to `<install>.journal.steps` (the header in `.journal.json` is only rewritten
//! at the start and at the commit), so a change of thousands of files costs one short write per file. If GTA VIsta
//! is closed, crashes or loses power halfway, the next start finds the journal and either finishes the
//! change (when it had reached the commit) or undoes every step (when it had not). Files are never deleted
//! during a change: they are moved to `trash\<tx>` and only purged after the commit.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::archive::remove_tree;
use crate::config::write_json_atomic;
use crate::error::{Error, IoContext, Result};
use crate::ownership::Protected;
use crate::paths::DataDirs;
use crate::state::InstallState;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Step {
    /// Copied a file to `dst`, which did not exist before.
    Copy { src: PathBuf, dst: PathBuf },
    /// Moved or renamed `from` to `to` (`to` did not exist before).
    Move { from: PathBuf, to: PathBuf },
    /// Created an empty folder.
    MkDir { path: PathBuf },
    /// Removed an empty folder.
    RmDir { path: PathBuf },
}

impl Step {
    /// A subfolder can be a junction to the other manager's tree even when the selected
    /// game and mods directories themselves are separate.
    fn check_paths(&self, protected: &Protected) -> Result<()> {
        match self {
            Self::Copy { dst, .. } => protected.check(dst),
            Self::Move { from, to } => {
                protected.check(from)?;
                protected.check(to)
            }
            Self::MkDir { path } | Self::RmDir { path } => protected.check(path),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Running,
    Committing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Journal {
    pub id: String,
    pub install_id: String,
    pub op: String,
    pub started: String,
    pub phase: Phase,
    pub steps: Vec<Step>,
    /// The state to write when the change is committed.
    #[serde(default)]
    pub target: Option<InstallState>,
}

pub fn journal_path(dirs: &DataDirs, install_id: &str) -> PathBuf {
    dirs.state().join(format!("{install_id}.journal.json"))
}

/// The append-only list of steps that goes with a journal, one JSON object per line.
pub fn steps_path(dirs: &DataDirs, install_id: &str) -> PathBuf {
    dirs.state().join(format!("{install_id}.journal.steps"))
}

/// Reads the steps of a journal: those in the header (journals written by aVIary 0.1.4 and older) and
/// those in the steps file. A last line cut off by a crash is ignored: that step had not started yet.
fn load_steps(dirs: &DataDirs, j: &mut Journal) -> Result<()> {
    let p = steps_path(dirs, &j.install_id);
    let text = match fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).ctx(|| p.display().to_string()),
    };
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match serde_json::from_str::<Step>(line) {
            Ok(step) => j.steps.push(step),
            Err(_) => break,
        }
    }
    Ok(())
}

fn remove_journal(dirs: &DataDirs, install_id: &str) -> Result<()> {
    let _ = fs::remove_file(steps_path(dirs, install_id));
    let p = journal_path(dirs, install_id);
    fs::remove_file(&p).ctx(|| p.display().to_string())
}

/// What `recover` did with an unfinished change.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Recovery {
    Finished,
    RolledBack,
}

pub struct Tx<'a> {
    dirs: &'a DataDirs,
    protected: Protected,
    j: Journal,
    path: PathBuf,
    steps: fs::File,
    done: bool,
}

/// Debug builds only: `GTAVISTA_FAILPOINT=<n>` ends the process after step n, to test crash recovery.
fn failpoint(step: usize) {
    if cfg!(debug_assertions)
        && let Ok(v) = std::env::var("GTAVISTA_FAILPOINT")
        && v.parse::<usize>().ok() == Some(step)
    {
        eprintln!("GTAVISTA_FAILPOINT reached after step {step}");
        std::process::exit(99);
    }
}

impl<'a> Tx<'a> {
    /// Starts a change. Fails if an earlier change was never finished: call `recover` first.
    pub fn begin(dirs: &'a DataDirs, install_id: &str, op: &str) -> Result<Self> {
        let protected = Protected::read()?;
        protected.check(&dirs.home)?;
        let path = journal_path(dirs, install_id);
        if path.exists() {
            return Err(Error::Other(
                "an earlier change was not finished; run repair first".into(),
            ));
        }
        let id = format!(
            "{}-{:08x}",
            chrono::Utc::now().format("%Y%m%d%H%M%S"),
            rand::random::<u32>()
        );
        let j = Journal {
            id,
            install_id: install_id.into(),
            op: op.into(),
            started: chrono::Utc::now().to_rfc3339(),
            phase: Phase::Running,
            steps: vec![],
            target: None,
        };
        let sp = steps_path(dirs, install_id);
        if let Some(parent) = sp.parent() {
            fs::create_dir_all(parent).ctx(|| parent.display().to_string())?;
        }
        // A steps file without a header is left over from a change that never got going: start clean.
        let steps = fs::File::create(&sp).ctx(|| sp.display().to_string())?;
        let tx = Self {
            dirs,
            protected,
            j,
            path,
            steps,
            done: false,
        };
        tx.persist()?;
        Ok(tx)
    }

    pub fn id(&self) -> &str {
        &self.j.id
    }

    /// Where mod `key` keeps a switched-off copy of `p` when the `.off` name is taken.
    pub fn parked(&self, key: &str, p: &crate::paths::TokenPath) -> PathBuf {
        crate::state::parked_path(self.dirs, &self.j.install_id, key, p)
    }

    /// Writes the header. Its `steps` stay empty: they live in the steps file.
    fn persist(&self) -> Result<()> {
        let header = Journal {
            steps: vec![],
            ..self.j.clone()
        };
        write_json_atomic(&self.path, &header)
    }

    /// Appends a step to the steps file and makes sure it is on disk before the step is carried out.
    fn record(&mut self, step: Step) -> Result<()> {
        use std::io::Write;
        step.check_paths(&self.protected)?;
        let mut line = serde_json::to_vec(&step).ctx(|| "journal step".to_string())?;
        line.push(b'\n');
        let sp = || {
            steps_path(self.dirs, &self.j.install_id)
                .display()
                .to_string()
        };
        self.steps.write_all(&line).ctx(sp)?;
        self.steps.sync_data().ctx(sp)?;
        self.j.steps.push(step);
        Ok(())
    }

    fn after_step(&self) {
        failpoint(self.j.steps.len());
    }

    /// The trash folder for this change.
    pub fn trash_dir(&self) -> PathBuf {
        self.dirs.trash().join(&self.j.id)
    }

    /// Creates `dir` and any missing parents; returns the folders it created, top-down.
    pub fn mkdirs(&mut self, dir: &Path) -> Result<Vec<PathBuf>> {
        let mut missing = vec![];
        let mut cur = Some(dir);
        while let Some(d) = cur {
            if d.exists() {
                break;
            }
            missing.push(d.to_path_buf());
            cur = d.parent();
        }
        missing.reverse();
        for d in &missing {
            self.record(Step::MkDir { path: d.clone() })?;
            fs::create_dir(d).ctx(|| format!("creating {}", d.display()))?;
            self.after_step();
        }
        Ok(missing)
    }

    /// Copies a file to a place that must be free, and makes the copy writable.
    pub fn copy(&mut self, src: &Path, dst: &Path) -> Result<()> {
        if dst.exists() {
            return Err(Error::Other(format!("{} already exists", dst.display())));
        }
        if let Some(parent) = dst.parent() {
            self.mkdirs(parent)?;
        }
        self.record(Step::Copy {
            src: src.into(),
            dst: dst.into(),
        })?;
        fs::copy(src, dst).ctx(|| format!("copying to {}", dst.display()))?;
        let mut perm = fs::metadata(dst)
            .ctx(|| dst.display().to_string())?
            .permissions();
        if perm.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            fs::set_permissions(dst, perm).ctx(|| dst.display().to_string())?;
        }
        self.after_step();
        Ok(())
    }

    /// Moves or renames a file to a place that must be free (works across drives).
    pub fn mv(&mut self, from: &Path, to: &Path) -> Result<()> {
        if to.exists() {
            return Err(Error::Other(format!("{} already exists", to.display())));
        }
        if let Some(parent) = to.parent() {
            // Folders made for backups and trash live in GTA VIsta's data folder; record them anyway so a
            // rollback leaves nothing behind.
            self.mkdirs(parent)?;
        }
        self.record(Step::Move {
            from: from.into(),
            to: to.into(),
        })?;
        move_file(from, to)?;
        self.after_step();
        Ok(())
    }

    /// Moves a file into this change's trash (purged on commit, put back on rollback).
    pub fn trash(&mut self, file: &Path, rel: &str) -> Result<()> {
        let to = self
            .trash_dir()
            .join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        self.mv(file, &to)
    }

    /// Removes a folder if it is empty; returns whether it did.
    pub fn rmdir_if_empty(&mut self, dir: &Path) -> Result<bool> {
        let empty = fs::read_dir(dir)
            .map(|mut r| r.next().is_none())
            .unwrap_or(false);
        if !empty {
            return Ok(false);
        }
        self.record(Step::RmDir { path: dir.into() })?;
        fs::remove_dir(dir).ctx(|| format!("removing {}", dir.display()))?;
        self.after_step();
        Ok(true)
    }

    /// Finishes the change: writes the new state, purges the trash and removes the journal.
    pub fn commit(mut self, state: &InstallState) -> Result<()> {
        self.j.phase = Phase::Committing;
        self.j.target = Some(state.clone());
        self.persist()?;
        failpoint(10_000);
        finish(self.dirs, &self.j)?;
        self.done = true;
        Ok(())
    }

    /// Undoes every step.
    pub fn rollback(mut self) -> Result<()> {
        undo(&self.j)?;
        let _ = remove_tree(&self.trash_dir());
        remove_journal(self.dirs, &self.j.install_id)?;
        self.done = true;
        Ok(())
    }
}

impl Drop for Tx<'_> {
    fn drop(&mut self) {
        if !self.done {
            // An error path returned early: undo now rather than leaving it for the next start.
            if let Err(e) = undo(&self.j) {
                tracing::error!(
                    "rollback of {} failed: {e}; the next start will retry",
                    self.j.id
                );
                return;
            }
            let _ = remove_tree(&self.trash_dir());
            let _ = remove_journal(self.dirs, &self.j.install_id);
        }
    }
}

fn finish(dirs: &DataDirs, j: &Journal) -> Result<()> {
    if let Some(state) = &j.target {
        state.save(dirs)?;
    }
    let _ = remove_tree(&dirs.trash().join(&j.id));
    remove_journal(dirs, &j.install_id)
}

fn undo(j: &Journal) -> Result<()> {
    for step in j.steps.iter().rev() {
        match step {
            Step::Copy { dst, .. } => {
                if dst.exists() {
                    fs::remove_file(dst).ctx(|| format!("undo: removing {}", dst.display()))?;
                }
            }
            Step::Move { from, to } => {
                if to.exists() {
                    if from.exists() {
                        // A cross-drive move copied but had not deleted yet: the original is intact.
                        fs::remove_file(to).ctx(|| format!("undo: removing {}", to.display()))?;
                    } else {
                        move_file(to, from)?;
                    }
                }
            }
            Step::MkDir { path } => {
                let _ = fs::remove_dir(path);
            }
            Step::RmDir { path } => {
                if !path.exists() {
                    fs::create_dir_all(path)
                        .ctx(|| format!("undo: creating {}", path.display()))?;
                }
            }
        }
    }
    Ok(())
}

/// Finishes or undoes an unfinished change for one install. `None` when there was nothing to do.
pub fn recover(dirs: &DataDirs, install_id: &str) -> Result<Option<Recovery>> {
    let p = journal_path(dirs, install_id);
    let bytes = match fs::read(&p) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).ctx(|| p.display().to_string()),
    };
    let mut j: Journal = match serde_json::from_slice(&bytes) {
        Ok(j) => j,
        Err(_) => {
            // The journal itself was cut off while being written: its last step never started.
            tracing::warn!("journal {} is unreadable; keeping it aside", p.display());
            fs::rename(&p, p.with_extension("json.corrupt")).ctx(|| p.display().to_string())?;
            return Ok(None);
        }
    };
    load_steps(dirs, &mut j)?;
    // The game's folders can change after a crash. A pending rollback still holds the old
    // absolute paths, so checking the currently selected install alone is insufficient.
    let protected = Protected::read()?;
    for step in &j.steps {
        step.check_paths(&protected)?;
    }
    if j.phase == Phase::Committing {
        finish(dirs, &j)?;
        Ok(Some(Recovery::Finished))
    } else {
        undo(&j)?;
        let _ = remove_tree(&dirs.trash().join(&j.id));
        remove_journal(dirs, install_id)?;
        Ok(Some(Recovery::RolledBack))
    }
}

/// Renames, or copies and deletes when the target is on another drive.
pub fn move_file(from: &Path, to: &Path) -> Result<()> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(e)
            if e.raw_os_error() == Some(17) || e.kind() == std::io::ErrorKind::CrossesDevices =>
        {
            fs::copy(from, to).ctx(|| format!("copying to {}", to.display()))?;
            fs::remove_file(from).ctx(|| format!("removing {}", from.display()))
        }
        Err(e) => Err(e).ctx(|| format!("moving {} to {}", from.display(), to.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rollback_restores_everything() {
        let t = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(t.path().join("home"));
        let game = t.path().join("game");
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("foreign.dll"), b"theirs").unwrap();
        let src = t.path().join("src.dll");
        fs::write(&src, b"ours").unwrap();

        let mut tx = Tx::begin(&dirs, "i1", "test").unwrap();
        let bak = dirs.backups().join("i1/x/foreign.dll");
        tx.mv(&game.join("foreign.dll"), &bak).unwrap();
        tx.copy(&src, &game.join("mods/foreign.dll")).unwrap();
        tx.rollback().unwrap();

        assert_eq!(fs::read(game.join("foreign.dll")).unwrap(), b"theirs");
        assert!(!game.join("mods").exists());
        assert!(!journal_path(&dirs, "i1").exists());
    }

    #[test]
    fn drop_without_commit_rolls_back() {
        let t = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(t.path().join("home"));
        let src = t.path().join("a");
        fs::write(&src, b"a").unwrap();
        {
            let mut tx = Tx::begin(&dirs, "i1", "test").unwrap();
            tx.copy(&src, &t.path().join("b")).unwrap();
        }
        assert!(!t.path().join("b").exists());
    }

    #[test]
    fn recover_rolls_back_from_steps_file_and_ignores_a_torn_line() {
        let t = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(t.path().join("home"));
        let game = t.path().join("game");
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("theirs.dll"), b"theirs").unwrap();
        let src = t.path().join("src.dll");
        fs::write(&src, b"ours").unwrap();
        {
            let mut tx = Tx::begin(&dirs, "i1", "test").unwrap();
            tx.trash(&game.join("theirs.dll"), "theirs.dll").unwrap();
            for i in 0..50 {
                tx.copy(&src, &game.join(format!("mods/m{i}.dll"))).unwrap();
            }
            // Simulate a crash: the transaction is never dropped normally.
            std::mem::forget(tx);
        }
        // The header holds no steps; they are all in the steps file.
        let header: Journal =
            serde_json::from_slice(&fs::read(journal_path(&dirs, "i1")).unwrap()).unwrap();
        assert!(header.steps.is_empty());
        {
            use std::io::Write;
            let mut f = fs::OpenOptions::new()
                .append(true)
                .open(steps_path(&dirs, "i1"))
                .unwrap();
            f.write_all(b"{\"op\":\"copy\",\"src\":").unwrap();
        }
        assert_eq!(recover(&dirs, "i1").unwrap(), Some(Recovery::RolledBack));
        assert_eq!(fs::read(game.join("theirs.dll")).unwrap(), b"theirs");
        assert!(!game.join("mods").exists());
        assert!(!journal_path(&dirs, "i1").exists());
        assert!(!steps_path(&dirs, "i1").exists());
    }

    #[test]
    fn recover_reads_old_journals_with_inline_steps() {
        let t = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(t.path().join("home"));
        let made = t.path().join("made.dll");
        fs::write(&made, b"x").unwrap();
        let j = Journal {
            id: "old".into(),
            install_id: "i1".into(),
            op: "test".into(),
            started: String::new(),
            phase: Phase::Running,
            steps: vec![Step::Copy {
                src: made.clone(),
                dst: made.clone(),
            }],
            target: None,
        };
        write_json_atomic(&journal_path(&dirs, "i1"), &j).unwrap();
        assert_eq!(recover(&dirs, "i1").unwrap(), Some(Recovery::RolledBack));
        assert!(!made.exists());
    }

    #[test]
    fn recover_finishes_committing_journal() {
        let t = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(t.path().join("home"));
        let j = Journal {
            id: "x".into(),
            install_id: "i1".into(),
            op: "test".into(),
            started: String::new(),
            phase: Phase::Committing,
            steps: vec![],
            target: Some(InstallState::new("i1")),
        };
        write_json_atomic(&journal_path(&dirs, "i1"), &j).unwrap();
        assert_eq!(recover(&dirs, "i1").unwrap(), Some(Recovery::Finished));
        assert!(InstallState::path(&dirs, "i1").exists());
    }
}
