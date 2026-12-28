use super::*;

pub(super) struct Observation {
    pub exe: String,
    pub version: Option<String>,
    pub bundle: Tree,
    pub stamp: String,
}
fn literal(text: &str) -> Option<String> {
    let mut values = text.lines().filter_map(|line| {
        let line = line.trim().strip_prefix("export ").unwrap_or(line.trim());
        let rest = ["const ", "let ", "var "]
            .iter()
            .find_map(|start| line.strip_prefix(start))?
            .trim_start()
            .strip_prefix("APP_VERSION")?
            .trim_start()
            .strip_prefix('=')?
            .trim();
        let q = rest
            .chars()
            .next()
            .filter(|c| matches!(c, '\'' | '"' | '\x60'))?;
        let (v, end) = rest[1..].split_once(q)?;
        let end = end.trim().trim_start_matches(';').trim();
        (v.len() <= 80
            && !v.is_empty()
            && (end.is_empty() || end.starts_with("//"))
            && v.chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c)))
        .then(|| v.to_owned())
    });
    let first = values.next()?;
    values.next().is_none().then_some(first)
}
pub(super) fn version_source(exe: &Path) -> Result<String> {
    let mut js = String::new();
    let server = exe.parent().unwrap().join("server/index.js");
    if plain(&server, false) && server.metadata().is_ok_and(|m| m.len() < 2 << 20) {
        fs::File::open(server)
            .ctx(|| "Reading app version".into())?
            .take(2 << 20)
            .read_to_string(&mut js)
            .ctx(|| "Checking app version".into())?;
    }
    Ok(js)
}
pub(super) fn inspect_version(exe: &Path) -> Option<String> {
    literal(&version_source(exe).ok()?)
}
pub(super) fn read(c: &CopyInfo) -> Result<Observation> {
    let program = c.root.join(&c.exe);
    let exe = sha256_file(&program)?;
    let mut bundle = Tree::new();
    let js = version_source(&program)?;
    let version = literal(&js);
    let mut total = 0u64;
    for (name, size) in entries(&c.root)? {
        let lower = name.to_ascii_lowercase();
        if lower.split('/').any(|part| {
            matches!(
                part,
                "node_modules"
                    | "examples"
                    | "backups"
                    | ".disabled"
                    | "lib"
                    | "vendor"
                    | "runtime"
                    | "sdk"
                    | "python"
                    | "site-packages"
            )
        }) {
            continue;
        }
        if lower.ends_with(".asi") || lower.ends_with(".luau") || lower.ends_with(".dll") {
            total = total.saturating_add(size);
            if total > 1 << 30 || bundle.len() >= 512 {
                return Err(invalid("Bundle check incomplete."));
            }
            bundle.insert(name.clone(), sha256_file(&c.root.join(name))?);
        }
    }
    let stamp = digest(&(&exe, sha256_bytes(js.as_bytes()), &bundle));
    Ok(Observation {
        exe,
        version,
        bundle,
        stamp,
    })
}

pub(super) fn shortcut(c: &CopyInfo) -> Result<Observation> {
    let exe = sha256_file(&c.root.join(&c.exe))?;
    Ok(Observation {
        stamp: exe.clone(),
        exe,
        version: None,
        bundle: Tree::new(),
    })
}

pub trait Processes {
    fn status(&self, root: &Path, exe: &str) -> &'static str;
}
pub struct SystemProcesses(Vec<(String, Option<PathBuf>)>);
impl SystemProcesses {
    pub fn snapshot() -> Self {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
        let mut sys = System::new();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
        );
        Self(
            sys.processes()
                .values()
                .map(|p| {
                    (
                        p.name().to_string_lossy().to_lowercase(),
                        p.exe().map(Path::to_owned),
                    )
                })
                .collect(),
        )
    }
}
impl Processes for SystemProcesses {
    fn status(&self, root: &Path, exe: &str) -> &'static str {
        let name = Path::new(exe)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let Ok(key) = path_key(root) else {
            return "incomplete";
        };
        let mut result = "stopped";
        if self.0.is_empty() {
            return "incomplete";
        }
        let prefix = root.to_string_lossy().replace('/', "\\").to_lowercase();
        for (n, path) in &self.0 {
            if let Some(path) = path {
                if path
                    .to_string_lossy()
                    .replace('/', "\\")
                    .to_lowercase()
                    .trim_start_matches(r"\\?\")
                    .starts_with(prefix.trim_start_matches(r"\\?\"))
                    && path_key(path).is_ok_and(|p| p.starts_with(&key))
                {
                    return "running";
                }
            } else if n == &name {
                result = "incomplete"
            }
        }
        result
    }
}
#[derive(Default)]
pub struct Runtime {
    recent: BTreeMap<String, Instant>,
}
impl Runtime {
    pub fn command(
        &self,
        s: &Session,
        id: &str,
        revision: &str,
        probe: &dyn Processes,
    ) -> Result<Command> {
        let db = load(s)?;
        let a = db
            .apps
            .get(id)
            .ok_or_else(|| invalid("Unknown application."))?;
        let c = a
            .active
            .as_ref()
            .ok_or_else(|| invalid("Select an active application."))?;
        validate_launch_copy(s, a, c)?;
        if digest(a) != revision
            || a.pending.is_some()
            || sha256_file(&c.root.join(&c.exe))? != c.sha256
        {
            return Err(invalid("Review the changed application before launching."));
        }
        if self
            .recent
            .get(id)
            .is_some_and(|at| at.elapsed() < Duration::from_secs(10))
            || probe.status(&c.root, &c.exe) != "stopped"
        {
            return Err(invalid(
                "Check the running application or tray process first.",
            ));
        }
        let mut cmd = Command::new(c.root.join(&c.exe));
        cmd.current_dir(c.root.join(&c.working));
        Ok(cmd)
    }
    pub fn launch(&mut self, s: &Session, id: &str, revision: &str) -> Result<()> {
        let mut child = self
            .command(s, id, revision, &SystemProcesses::snapshot())?
            .spawn()
            .ctx(|| "Starting companion application".into())?;
        self.recent.insert(id.into(), Instant::now());
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
    pub fn alongside(&mut self, s: &Session, game: &str) -> Result<Vec<String>> {
        if s.config.active.as_deref() != Some(game) {
            return Err(invalid("Game changed."));
        }
        let mut failures = vec![];
        for (id, a) in load(s)?.apps {
            if a.games.get(game) == Some(&true)
                && let Some(c) = &a.active
                && SystemProcesses::snapshot().status(&c.root, &c.exe) != "running"
                && self.launch(s, &id, &digest(&a)).is_err()
            {
                failures.push(a.project);
            }
        }
        Ok(failures)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_are_literals_only() {
        assert_eq!(
            literal("const APP_VERSION = '1.6.3'; // build").as_deref(),
            Some("1.6.3")
        );
        assert_eq!(literal("const APP_VERSION = run()"), None);
        assert_eq!(
            literal("const APP_VERSION = '1'\nconst APP_VERSION = '2'"),
            None
        );
    }
    #[test]
    fn tray_process_identity() {
        let dir = tempfile::tempdir().unwrap();
        let status =
            |p| SystemProcesses(vec![("tracker.exe".into(), p)]).status(dir.path(), "Tracker.exe");
        assert_eq!(status(None), "incomplete");
        assert_eq!(
            status(Some(dir.path().parent().unwrap().join("Tracker.exe"))),
            "stopped"
        );
        assert_eq!(status(Some(dir.path().join("tray/node.exe"))), "running");
    }
}
