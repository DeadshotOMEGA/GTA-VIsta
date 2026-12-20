//! Optional parts of a mod (`model::Extra`), set up on request once the mod is in: a Python
//! environment made with uv, downloaded files and a few ini values.
//!
//! GTA VIsta does every step itself from what the signed index lists. uv is a pinned release checked by
//! its SHA-256; every package is pinned with its hash and installed without resolving or building
//! anything; every file is checked by its SHA-256. No script from the mod ever runs. The part lives in
//! GTA VIsta's data folder (`extras\<install>\<mod>\<id>`), never in the game's folders.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::archive;
use crate::catalog::Catalog;
use crate::crypto::sha256_file;
use crate::engine::{Engine, Target};
use crate::error::{Error, IoContext, Result};
use crate::model::{Extra, PythonEnv};
use crate::paths::{DataDirs, TokenPath};
use crate::state::{ExtraRecord, IniRecord};
use crate::tx::Tx;

/// The uv release GTA VIsta uses, checked by its hash before it is unpacked.
pub const UV_VERSION: &str = "0.13.15";
const UV_URL: &str =
    "https://github.com/astral-sh/uv/releases/download/0.13.15/uv-x86_64-pc-windows-msvc.zip";
const UV_SHA256: &str = "acd56d3aa1f34368c52f7f5d3230abdf3e17f43247c396c0096821f5219b5c6c";
const UV_SIZE: u64 = 16_060_919;

/// Space kept free on top of what an extra says it needs.
const MARGIN_BYTES: u64 = 1024 * 1024 * 1024;

/// Where an extra of mod `key` lives.
pub fn extra_dir(dirs: &DataDirs, install_id: &str, key: &str, id: &str) -> PathBuf {
    dirs.home
        .join("extras")
        .join(install_id)
        .join(key.replace(['/', '\\', ':'], "~"))
        .join(id)
}

/// A hash of the entry, to see when a new version of the mod wants the part set up again.
pub fn spec_hash(x: &Extra) -> String {
    let json = serde_json::to_vec(x).unwrap_or_default();
    hex::encode(Sha256::digest(&json))
}

/// Free bytes on the drive that holds `path` (or its nearest existing parent).
pub fn free_space(path: &Path) -> Option<u64> {
    let mut p = path.to_path_buf();
    while !p.exists() {
        p = p.parent()?.to_path_buf();
    }
    let p = p.canonicalize().ok()?;
    let p = PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\").to_string());
    let disks = sysinfo::Disks::new_with_refreshed_list();
    disks
        .list()
        .iter()
        .filter(|d| p.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
}

/// What an extra will take, shown before it starts.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ExtraPlan {
    pub need_bytes: u64,
    pub free_bytes: Option<u64>,
    pub enough_space: bool,
}

/// One line for the user: paths inside the data folder and the user folder are shortened, so no user
/// name ends up on screen or in a shared log.
fn tidy(line: &str, dirs: &DataDirs) -> String {
    let mut s = line.trim_end().to_string();
    let home = dirs.home.to_string_lossy().to_string();
    if !home.is_empty() {
        s = s.replace(&home, "<GTA VIsta>");
    }
    if let Some(up) = std::env::var_os("USERPROFILE") {
        let up = up.to_string_lossy().to_string();
        if !up.is_empty() {
            s = s.replace(&up, "~");
        }
    }
    s
}

/// Runs one uv command, passing its output on line by line; stops it when `cancel` is set.
fn run(
    dirs: &DataDirs,
    uv: &Path,
    args: &[&str],
    log: &(dyn Fn(&str) + Sync),
    cancel: &AtomicBool,
) -> Result<()> {
    let mut cmd = Command::new(uv);
    cmd.args(args);
    // Only what GTA VIsta sets: no uv or pip settings from the user's environment or config files.
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy().to_ascii_uppercase();
        if k.starts_with("UV_")
            || k.starts_with("PIP_")
            || k.starts_with("PYTHON")
            || k == "VIRTUAL_ENV"
            || k == "CONDA_PREFIX"
            || k == "SSL_CERT_FILE"
            || k == "SSL_CERT_DIR"
            || k == "REQUESTS_CA_BUNDLE"
        {
            cmd.env_remove(&k);
        }
    }
    cmd.env("UV_NO_CONFIG", "1")
        .env("UV_CACHE_DIR", dirs.cache().join("uv"))
        .env(
            "UV_PYTHON_INSTALL_DIR",
            dirs.home.join("tools").join("python"),
        )
        .env("UV_PYTHON_PREFERENCE", "only-managed")
        .env("UV_NO_PROGRESS", "1")
        .env("UV_COLOR", "never")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .ctx(|| format!("starting uv {}", args.first().unwrap_or(&"")))?;
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let mut readers = vec![];
    if let Some(out) = child.stdout.take() {
        let tx = tx.clone();
        readers.push(std::thread::spawn(move || {
            for l in BufReader::new(out).lines().map_while(|l| l.ok()) {
                let _ = tx.send(l);
            }
        }));
    }
    if let Some(err) = child.stderr.take() {
        let tx = tx.clone();
        readers.push(std::thread::spawn(move || {
            for l in BufReader::new(err).lines().map_while(|l| l.ok()) {
                let _ = tx.send(l);
            }
        }));
    }
    drop(tx);
    let mut last = vec![];
    let status = loop {
        while let Ok(l) = rx.try_recv() {
            let l = tidy(&l, dirs);
            if !l.trim().is_empty() {
                log(&l);
                last.push(l);
                if last.len() > 8 {
                    last.remove(0);
                }
            }
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Other("stopped".into()));
        }
        if let Some(s) = child.try_wait().ctx(|| "uv".to_string())? {
            break s;
        }
        std::thread::sleep(Duration::from_millis(150));
    };
    for r in readers {
        let _ = r.join();
    }
    for l in rx.try_iter() {
        let l = tidy(&l, dirs);
        if !l.trim().is_empty() {
            log(&l);
            last.push(l);
        }
    }
    if !status.success() {
        let tail = last.iter().rev().take(3).rev().cloned().collect::<Vec<_>>();
        return Err(Error::Other(format!(
            "uv {} failed: {}",
            args.first().unwrap_or(&""),
            tail.join(" / ")
        )));
    }
    Ok(())
}

/// Downloads `url` to `dest`, checking size and SHA-256 (a wrong file is deleted).
fn fetch_checked(
    engine: &Engine,
    url: &str,
    sha256: &str,
    size: u64,
    dest: &Path,
    cancel: &AtomicBool,
) -> Result<()> {
    if let Some(p) = dest.parent() {
        std::fs::create_dir_all(p).ctx(|| p.display().to_string())?;
    }
    let part = dest.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let stop = |_: u64, _: Option<u64>| {
        // The download itself cannot be interrupted from here; the next step checks `cancel`.
    };
    engine.http.download(url, &[], &part, size, &stop)?;
    if cancel.load(Ordering::Relaxed) {
        let _ = std::fs::remove_file(&part);
        return Err(Error::Other("stopped".into()));
    }
    let actual_size = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if actual_size != size {
        let _ = std::fs::remove_file(&part);
        return Err(Error::SizeMismatch {
            expected: size,
            actual: actual_size,
        });
    }
    let actual = sha256_file(&part)?;
    if actual != sha256 {
        let _ = std::fs::remove_file(&part);
        return Err(Error::HashMismatch {
            expected: sha256.into(),
            actual,
        });
    }
    std::fs::rename(&part, dest).ctx(|| dest.display().to_string())
}

/// uv, from GTA VIsta's tools folder; downloaded and checked the first time.
fn ensure_uv(engine: &Engine, log: &(dyn Fn(&str) + Sync), cancel: &AtomicBool) -> Result<PathBuf> {
    let dir = engine
        .dirs
        .home
        .join("tools")
        .join(format!("uv-{UV_VERSION}"));
    let exe = dir.join("uv.exe");
    let mark = dir.join("uv.exe.sha256");
    if exe.is_file()
        && let Ok(want) = std::fs::read_to_string(&mark)
        && sha256_file(&exe)? == want.trim()
    {
        return Ok(exe);
    }
    log(&format!(
        "Getting uv {UV_VERSION} (Python package manager by Astral)…"
    ));
    let zip = engine.dirs.downloads().join(format!("uv-{UV_VERSION}.zip"));
    fetch_checked(engine, UV_URL, UV_SHA256, UV_SIZE, &zip, cancel)?;
    let tmp = engine
        .dirs
        .home
        .join("tools")
        .join(format!("uv-{UV_VERSION}.partial"));
    archive::remove_tree(&tmp)?;
    archive::extract(&zip, &tmp)?;
    let found = walkdir::WalkDir::new(&tmp)
        .into_iter()
        .filter_map(|e| e.ok())
        .find(|e| e.file_type().is_file() && e.file_name().eq_ignore_ascii_case("uv.exe"))
        .map(|e| e.path().to_path_buf())
        .ok_or_else(|| Error::Other("uv.exe is not in the uv download".into()))?;
    archive::remove_tree(&dir)?;
    std::fs::create_dir_all(&dir).ctx(|| dir.display().to_string())?;
    std::fs::copy(&found, &exe).ctx(|| exe.display().to_string())?;
    std::fs::write(&mark, sha256_file(&exe)?).ctx(|| mark.display().to_string())?;
    archive::remove_tree(&tmp)?;
    let _ = std::fs::remove_file(&zip);
    Ok(exe)
}

fn python_env(
    engine: &Engine,
    uv: &Path,
    py: &PythonEnv,
    staging: &Path,
    log: &(dyn Fn(&str) + Sync),
    cancel: &AtomicBool,
) -> Result<()> {
    let venv = staging.join(&py.venv);
    let venv_s = venv.to_string_lossy().to_string();
    log(&format!("Making a Python {} environment…", py.version));
    run(
        &engine.dirs,
        uv,
        &["venv", "--no-config", "--python", &py.version, &venv_s],
        log,
        cancel,
    )?;
    let python = venv.join("Scripts").join("python.exe");
    let python_s = python.to_string_lossy().to_string();
    for (n, g) in py.groups.iter().enumerate() {
        let req = engine.dirs.cache().join(format!("extra-req-{n}.txt"));
        std::fs::create_dir_all(engine.dirs.cache()).ctx(|| "cache".to_string())?;
        std::fs::write(&req, g.packages.join("\n") + "\n").ctx(|| req.display().to_string())?;
        log(&format!(
            "Installing {} package(s) from {}…",
            g.packages.len(),
            g.index
        ));
        let req_s = req.to_string_lossy().to_string();
        let r = run(
            &engine.dirs,
            uv,
            &[
                "pip",
                "install",
                "--no-config",
                "--python",
                &python_s,
                "--require-hashes",
                "--no-deps",
                "--no-build",
                "--index-url",
                &g.index,
                "-r",
                &req_s,
            ],
            log,
            cancel,
        );
        let _ = std::fs::remove_file(&req);
        r?;
    }
    Ok(())
}

/// Sets the extra's ini values (creating the ini file when the mod has not made it yet).
fn apply_ini(tx: &mut Tx, roots: &crate::paths::Roots, records: &mut [IniRecord]) -> Result<()> {
    for (n, r) in records.iter().enumerate() {
        let path = r.file.resolve(roots);
        if !path.exists() && path.parent().is_some_and(|p| p.is_dir()) {
            let staged = tx.trash_dir().join(format!("extra-ini-{n}"));
            if let Some(p) = staged.parent() {
                std::fs::create_dir_all(p).ctx(|| p.display().to_string())?;
            }
            std::fs::write(&staged, "").ctx(|| staged.display().to_string())?;
            tx.copy(&staged, &path)?;
        }
    }
    crate::ini::apply(tx, roots, records, true)
}

impl Engine {
    /// What setting up extra `id` of mod `key` needs, and whether the drive has room for it.
    pub fn extra_plan(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
        id: &str,
    ) -> Result<ExtraPlan> {
        let (x, _) = self.extra_entry(t, catalog, key, id)?;
        let dir = extra_dir(&self.dirs, &t.install.id, key, id);
        let need = x.disk_mb * 1024 * 1024;
        let free = free_space(&dir);
        Ok(ExtraPlan {
            need_bytes: need,
            free_bytes: free,
            enough_space: free.is_none_or(|f| f >= need + MARGIN_BYTES),
        })
    }

    fn extra_entry(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
        id: &str,
    ) -> Result<(Extra, String)> {
        let state = self.state(t)?;
        let m = state
            .mods
            .get(key)
            .ok_or_else(|| Error::NotFound(key.into()))?;
        let v = catalog
            .get(key)
            .and_then(|cm| cm.entry.version(&m.version))
            .ok_or_else(|| Error::NotFound(format!("{key} {}", m.version)))?;
        let x = v
            .extras
            .iter()
            .find(|x| x.id == id)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("extra {id} of {}", m.name)))?;
        Ok((x, m.name.clone()))
    }

    /// Sets up extra `id` of mod `key` (again, when it is there already). Long: minutes, gigabytes.
    pub fn install_extra(
        &self,
        t: Target,
        catalog: &Catalog,
        key: &str,
        id: &str,
        log: &(dyn Fn(&str) + Sync),
        cancel: &AtomicBool,
    ) -> Result<()> {
        self.guard(t)?;
        let roots = t.roots();
        if !t.install.exe.is_file() {
            return Err(Error::FolderMissing(t.install.exe_dir()));
        }
        let (x, name) = self.extra_entry(t, catalog, key, id)?;
        let plan = self.extra_plan(t, catalog, key, id)?;
        if !plan.enough_space {
            return Err(Error::DiskFull);
        }
        let state = self.state(t)?;
        let m = state.mods[key].clone();
        if !m.enabled {
            return Err(Error::Invalid(format!("{name} is switched off")));
        }
        // Made where it stays: a Python environment cannot be moved once made. Setting up again
        // starts from an empty folder.
        let dir = extra_dir(&self.dirs, &t.install.id, key, id);
        let staging = dir.clone();
        if let Some(rec) = m.extras.iter().find(|r| r.id == id) {
            remove_extra_dir(&self.dirs, &rec.dir)?;
        }
        archive::remove_tree(&staging)?;
        std::fs::create_dir_all(&staging).ctx(|| staging.display().to_string())?;
        let result = (|| -> Result<()> {
            for c in &x.copy {
                let tp = TokenPath::parse(&c.from)?;
                let f = m
                    .files
                    .iter()
                    .find(|f| f.path.to_string().eq_ignore_ascii_case(&tp.to_string()))
                    .ok_or_else(|| Error::NotFound(format!("{} in {name}", c.from)))?;
                let src = tp.resolve(&roots);
                if sha256_file(&src)? != f.sha256 {
                    return Err(Error::Invalid(format!(
                        "{} changed since GTA VIsta placed it; repair {name} first",
                        c.from
                    )));
                }
                let dst = staging.join(&c.to);
                if let Some(p) = dst.parent() {
                    std::fs::create_dir_all(p).ctx(|| p.display().to_string())?;
                }
                std::fs::copy(&src, &dst).ctx(|| dst.display().to_string())?;
            }
            if let Some(py) = &x.python {
                let uv = ensure_uv(self, log, cancel)?;
                python_env(self, &uv, py, &staging, log, cancel)?;
            }
            for (n, f) in x.files.iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    return Err(Error::Other("stopped".into()));
                }
                log(&format!(
                    "Downloading file {} of {}: {}",
                    n + 1,
                    x.files.len(),
                    f.to
                ));
                fetch_checked(
                    self,
                    &f.url,
                    &f.sha256,
                    f.size,
                    &staging.join(&f.to),
                    cancel,
                )?;
            }
            Ok(())
        })();
        let _ = archive::remove_tree(&self.dirs.cache().join("uv"));
        if let Err(e) = result {
            let _ = archive::remove_tree(&staging);
            return Err(e);
        }
        self.guard(t)?;
        let (roots, mut state) = (t.roots(), self.state(t)?);
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "extra")?;
        let dir_s = dir.to_string_lossy().to_string();
        let mut ini: Vec<IniRecord> = x
            .ini
            .iter()
            .filter_map(|s| {
                Some(IniRecord {
                    file: TokenPath::parse(&s.file).ok()?,
                    section: s.section.clone(),
                    key: s.key.clone(),
                    value: if s.value == "{extra}" {
                        dir_s.clone()
                    } else {
                        s.value.clone()
                    },
                    previous: None,
                    applied: false,
                })
            })
            .collect();
        let mm = state
            .mods
            .get_mut(key)
            .ok_or_else(|| Error::NotFound(key.into()))?;
        // Set up again: put the old values back first.
        if let Some(i) = mm.extras.iter().position(|r| r.id == id) {
            let mut old = mm.extras.remove(i);
            crate::ini::apply(&mut tx, &roots, &mut old.ini, false)?;
        }
        apply_ini(&mut tx, &roots, &mut ini)?;
        mm.extras.push(ExtraRecord {
            id: id.into(),
            dir: dir.clone(),
            spec: spec_hash(&x),
            installed_at: chrono::Utc::now().to_rfc3339(),
            ini,
        });
        tx.commit(&state)?;
        log("Done.");
        Ok(())
    }

    /// Copies the files extras take from the mod again (after an update). Best effort.
    pub(crate) fn refresh_extra_copies(&self, t: Target, catalog: &Catalog, key: &str) {
        let Ok(state) = self.state(t) else { return };
        let Some(m) = state.mods.get(key) else { return };
        let Some(v) = catalog.get(key).and_then(|cm| cm.entry.version(&m.version)) else {
            return;
        };
        let roots = t.roots();
        for rec in &m.extras {
            let Some(x) = v.extras.iter().find(|x| x.id == rec.id) else {
                continue;
            };
            for c in &x.copy {
                let Ok(tp) = TokenPath::parse(&c.from) else {
                    continue;
                };
                let src = tp.resolve(&roots);
                if src.is_file() && rec.dir.is_dir() {
                    let _ = std::fs::copy(&src, rec.dir.join(&c.to));
                }
            }
        }
    }

    /// Removes extra `id` of mod `key`: its ini values go back, its folder goes.
    pub fn remove_extra(&self, t: Target, key: &str, id: &str) -> Result<()> {
        self.guard(t)?;
        let roots = t.roots();
        let mut state = self.state(t)?;
        let mm = state
            .mods
            .get_mut(key)
            .ok_or_else(|| Error::NotFound(key.into()))?;
        let Some(i) = mm.extras.iter().position(|r| r.id == id) else {
            return Ok(());
        };
        let mut rec = mm.extras.remove(i);
        let mut tx = Tx::begin(&self.dirs, &t.install.id, "remove-extra")?;
        crate::ini::apply(&mut tx, &roots, &mut rec.ini, false)?;
        tx.commit(&state)?;
        remove_extra_dir(&self.dirs, &rec.dir)
    }
}

/// Deletes an extra's folder, but only inside GTA VIsta's extras folder.
pub fn remove_extra_dir(dirs: &DataDirs, dir: &Path) -> Result<()> {
    let base = dirs.home.join("extras");
    if !dir.starts_with(&base) || dir == base {
        return Err(Error::Invalid(format!(
            "{} is not an extra's folder",
            dir.display()
        )));
    }
    archive::remove_tree(dir)
}
