//! On-demand checks for one registered VISE runner. The automatic inventory
//! only reads saved reports. A game directory is never a source of Python code.
use crate::config::write_json_atomic;
use crate::crypto::sha256_bytes;
use crate::error::{Error, IoContext, Result};
use crate::frameworks::{self, plain};
use crate::paths::{Roots, TokenPath, check_relative};
use crate::session::Session;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

mod inputs;
mod interpret;
mod process;
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Finding {
    pub id: String,
    pub category: String,
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub action: String,
    pub evidence: Vec<String>,
    pub path: Option<String>,
    pub component: Option<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
    #[serde(default)]
    pub excerpt: Option<String>,
    pub count: usize,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Doctor {
    pub checked_at: String,
    pub stale: bool,
    pub ok: usize,
    pub warnings: usize,
    pub errors: usize,
    pub findings: Vec<Finding>,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ScriptCheck {
    pub path: String,
    pub checked_at: String,
    pub stale: bool,
    pub status: String,
    pub findings: Vec<Finding>,
}
#[derive(Debug, Serialize)]
pub struct Diagnostics {
    pub install_id: String,
    pub build: Option<String>,
    pub vise: Option<String>,
    pub unavailable: Option<String>,
    pub eligible: Vec<String>,
    pub doctor: Option<Doctor>,
    pub scripts: Vec<ScriptCheck>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Record<T> {
    fingerprint: String,
    game_build: String,
    tool_version: String,
    report: T,
}

type Scripts = BTreeMap<String, Record<ScriptCheck>>;
const MAX_REPORT: u64 = 4 * 1024 * 1024;
pub enum Operation {
    Doctor,
    One(String),
    All,
}

/// This snapshot owns all state needed during subprocess work. No application
/// session lock is held while a child runs or a user cancels it.
pub struct Inspector {
    install_id: String,
    roots: Roots,
    store: PathBuf,
    resources: PathBuf,
    eligible: Vec<String>,
    build: Option<String>,
    vise: Option<String>,
}

fn cancelled(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Acquire) {
        return Err(Error::Other("Diagnostic check cancelled.".into()));
    }
    Ok(())
}

impl Inspector {
    fn record<T>(&self, fingerprint: String, report: T) -> Record<T> {
        Record {
            fingerprint,
            game_build: self.build.clone().unwrap_or_default(),
            tool_version: format!(
                "VISE {} / VIsta {} / Python 3.14.11",
                self.vise.as_deref().unwrap_or_default(),
                crate::VERSION
            ),
            report,
        }
    }

    pub fn open(session: &Session, install_id: &str, resources: PathBuf) -> Result<Self> {
        let builds = session.builds_offline();
        let target = frameworks::target(session, &builds, install_id)?;
        if install_id.is_empty() || install_id.contains('/') || check_relative(install_id).is_err()
        {
            return Err(Error::Invalid("Invalid game identifier.".into()));
        }
        let roots = target.roots();
        let (build, vise) = frameworks::diagnostic_versions(&roots);
        let eligible = inputs::eligible(session, target)?;
        Ok(Self {
            install_id: install_id.into(),
            roots,
            store: session.dirs.home.join("diagnostics").join(install_id),
            resources,
            eligible,
            build,
            vise,
        })
    }

    fn version(&self) -> Result<&str> {
        match (self.build.as_deref(), self.vise.as_deref()) {
            (Some("1.0.2.1"), Some(v @ ("0.9.0" | "0.9.1"))) => Ok(v),
            _ => Err(Error::Other(
                "Checks require a recognized VISE 0.9.0 or 0.9.1 bundle for game build 1.0.2.1."
                    .into(),
            )),
        }
    }

    fn read<T: for<'a> Deserialize<'a>>(&self, name: &str) -> Option<T> {
        let file = self.store.join(name);
        if !plain(&file, false) || file.metadata().ok()?.len() > MAX_REPORT {
            return None;
        }
        serde_json::from_slice(&fs::read(file).ok()?).ok()
    }

    fn save<T: Serialize>(&self, name: &str, data: &T) -> Result<()> {
        if self.store.starts_with(&self.roots.exe) || self.store.starts_with(&self.roots.mods) {
            return Err(Error::Invalid(
                "Cannot store reports inside the selected game.".into(),
            ));
        }
        // Never follow a replaced directory or a planted temporary-file link.
        for folder in [self.store.parent().unwrap(), &self.store] {
            if !folder.exists() && plain(folder.parent().unwrap(), true) {
                fs::create_dir(folder).ctx(|| "creating the diagnostic cache".into())?;
            }
            if !plain(folder, true) {
                return Err(Error::Invalid("Invalid diagnostic cache folder.".into()));
            }
        }
        let path = self.store.join(name);
        if path.with_extension("tmp").symlink_metadata().is_ok()
            || serde_json::to_vec_pretty(data)
                .ctx(|| "encoding findings".into())?
                .len() as u64
                > MAX_REPORT
        {
            return Err(Error::Invalid(
                "Cannot safely save this diagnostic report.".into(),
            ));
        }
        write_json_atomic(&path, data)
    }

    pub fn results(&self) -> Diagnostics {
        let unavailable = self
            .version()
            .and_then(|_| process::verify(&self.resources))
            .err()
            .map(|e| e.to_string());
        let mut doctor = None;
        if let Some(mut record) = self.read::<Record<Doctor>>("doctor.json") {
            record.report.stale = unavailable.is_some()
                || self.doctor_key().ok().as_ref() != Some(&record.fingerprint);
            doctor = Some(record.report);
        }
        let mut scripts = vec![];
        let mut stored: Scripts = self.read("scripts.json").unwrap_or_default();
        if !stored.is_empty() {
            let common = self.script_context().ok();
            for path in &self.eligible {
                let Some(record) = stored.remove(path) else {
                    continue;
                };
                let mut result = record.report;
                if result.path != *path {
                    continue;
                }
                let source = self.source(path).ok();
                result.stale = unavailable.is_some()
                    || common
                        .as_ref()
                        .zip(source.as_ref())
                        .is_none_or(|(ctx, s)| inputs::key(ctx, path, s) != record.fingerprint);
                for finding in &mut result.findings {
                    // Never display old positions against a new file. Excerpts
                    // are reconstructed only for this IPC response.
                    finding.excerpt = None;
                    if !result.stale
                        && let (Some(src), Some(line)) = (&source, finding.line)
                        && let Some(row) = line.checked_sub(1).and_then(|idx| src.lines().nth(idx))
                    {
                        finding.excerpt = Some(row.chars().take(480).collect());
                    }
                }
                scripts.push(result);
            }
        }
        Diagnostics {
            install_id: self.install_id.clone(),
            build: self.build.clone(),
            vise: self.vise.clone(),
            eligible: self.eligible.clone(),
            unavailable,
            doctor,
            scripts,
        }
    }

    pub fn run(
        &self,
        op: Operation,
        stop: &AtomicBool,
        progress: &dyn Fn(usize, usize),
    ) -> Result<Diagnostics> {
        cancelled(stop)?;
        let version = self.version()?;
        if frameworks::diagnostic_versions(&self.roots) != (self.build.clone(), self.vise.clone()) {
            return Err(changed());
        }
        process::verify(&self.resources)?;
        let now = chrono::Utc::now().to_rfc3339();
        match op {
            Operation::Doctor => {
                progress(0, 1);
                let fingerprint = self.doctor_key()?;
                let (data, exit) = process::doctor(&self.resources, &self.roots.exe, stop)?;
                let report = interpret::doctor(&data, exit, &self.roots.exe, &now)?;
                if self.doctor_key()? != fingerprint {
                    return Err(changed());
                }
                cancelled(stop)?;
                self.save("doctor.json", &self.record(fingerprint, report))?;
                progress(1, 1);
            }
            other => {
                let paths = match other {
                    Operation::One(token) if self.eligible.contains(&token) => vec![token],
                    Operation::All if !self.eligible.is_empty() => self.eligible.clone(),
                    _ => {
                        return Err(Error::Invalid(
                            "Choose an active installed Luau script.".into(),
                        ));
                    }
                };
                let common = self.script_context()?;
                let mut all: Scripts = self.read("scripts.json").unwrap_or_default();
                all.retain(|path, _| self.eligible.contains(path));
                progress(0, paths.len());
                let mut done = 0;
                // Small batches bound Windows command lines and make progress observable.
                for batch in paths.chunks(4) {
                    cancelled(stop)?;
                    let files = batch
                        .iter()
                        .map(|p| Ok((p.clone(), self.source(p)?)))
                        .collect::<Result<Vec<_>>>()?;
                    let paths_on_disk = batch
                        .iter()
                        .map(|p| TokenPath::parse(p).map(|t| t.resolve(&self.roots)))
                        .collect::<Result<Vec<_>>>()?;
                    let (data, exit) = process::validate(
                        &self.resources,
                        &self.roots.exe,
                        version,
                        &paths_on_disk,
                        stop,
                    )?;
                    let results = interpret::validate(&data, exit, &self.roots.exe, &files, &now)?;
                    for mut report in results {
                        let Some((path, source)) = files.iter().find(|(p, _)| *p == report.path)
                        else {
                            return Err(changed());
                        };
                        let fingerprint = inputs::key(&common, path, source);
                        for finding in &mut report.findings {
                            finding.excerpt = None;
                        }
                        all.insert(path.clone(), self.record(fingerprint, report));
                    }
                    done += batch.len();
                    progress(done, paths.len());
                }
                // Commit all selected files together only if the inputs stayed put.
                if self.script_context()? != common {
                    return Err(changed());
                }
                for path in &paths {
                    let current = inputs::key(&common, path, &self.source(path)?);
                    if !all
                        .get(path)
                        .is_some_and(|r| r.fingerprint == current && r.report.checked_at == now)
                    {
                        return Err(changed());
                    }
                }
                cancelled(stop)?;
                self.save("scripts.json", &all)?;
            }
        }
        Ok(self.results())
    }
}
fn changed() -> Error {
    Error::Other("Inputs changed during this check. Rescan and try again.".into())
}
