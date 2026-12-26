//! Only a fresh startup observed during one runner lifetime can join two undated logs.
use super::{FrameworkReport, native, plain, shvi};
use crate::{
    config::write_json_atomic, crypto::sha256_bytes, inventory::Inventory, session::Session,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Default, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub loader: String,
    pub source: String,
    pub path: String,
    pub kind: String,
    pub time: Option<String>,
    pub verified: bool,
    #[serde(default)]
    pub sha256: Option<String>,
}
#[derive(Default, Serialize, Deserialize, Clone, Debug)]
pub struct Run {
    key: String,
    inventory: String,
    logs: BTreeMap<String, String>,
    pub events: Vec<Event>,
    pub doubled: Vec<String>,
    pub at: String,
    pub complete: bool,
}
#[derive(Default, Serialize, Debug)]
pub struct Report {
    pub state: &'static str,
    pub events: Vec<Event>,
    pub last: Option<Run>,
    pub previous: Option<Run>,
}
#[derive(Default)]
pub struct Watch {
    pub runner: PathBuf,
    game: String,
    before: BTreeMap<String, Vec<String>>,
    inventory: String,
    since: u64,
    pub process: Option<(u32, u64)>,
    pub ended: bool,
}
struct Source {
    loader: &'static str,
    dir: PathBuf,
    file: &'static str,
    text: String,
    when: Option<String>,
    valid: bool,
}
fn fingerprint(i: &Inventory) -> String {
    let mut files: Vec<_> = i
        .files
        .iter()
        .map(|f| {
            (
                &f.location,
                f.enabled,
                f.eligible,
                f.loader,
                &f.sha256,
                &f.stamp,
            )
        })
        .collect();
    files.sort();
    sha256_bytes(format!("{:?}/{files:?}", i.roots).as_bytes())
}
fn read(path: &Path, limit: u64) -> Option<String> {
    if !plain(path, false) {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let m = file.metadata().ok()?;
    if m.len() > limit || m.modified().ok()? > SystemTime::now() {
        return None;
    }
    let mut text = String::new();
    file.take(limit + 1).read_to_string(&mut text).ok()?;
    if text.len() as u64 != m.len()
        || path.metadata().ok()?.modified().ok()? != m.modified().ok()?
    {
        return None;
    }
    if !text.ends_with('\n') {
        text.truncate(text.rfind('\n')? + 1)
    }
    Some(text)
}
fn sources(runner: &Path, inventory: &Inventory) -> Vec<Source> {
    let roots = &inventory.roots;
    let mut all = vec![];
    if roots.vise
        && let Some(text) = runner
            .parent()
            .and_then(|d| read(&d.join("vise.log"), 8 << 20))
        && let Some((_, tail)) = text.rsplit_once("vise_core bootstrap started")
    {
        all.push(Source {
            loader: "vise",
            dir: roots.plugins.clone(),
            file: "vise.log",
            text: format!("vise_core bootstrap started{tail}"),
            when: None,
            valid: text.matches("vise_core bootstrap started").count() == 1,
        });
    }
    for base in roots
        .native
        .iter()
        .filter(|_| roots.shvi)
        .chain(std::iter::once(&roots.plugins).filter(|_| roots.bridge))
    {
        if let Some(text) = read(&base.join("shvi/shvi.log"), 2 << 20) {
            let valid = shvi::session(&text, runner).is_some_and(|(_, ready)| ready)
                && text.matches("waiting for the title image").count() == 1;
            let start = text
                .lines()
                .rev()
                .find(|l| l.contains("waiting for the title image"));
            if let Some(line) = start {
                all.push(Source {
                    loader: "shvi",
                    dir: base.join("shvi/plugins"),
                    file: "shvi.log",
                    text: text[text.rfind(line).unwrap()..].into(),
                    when: None,
                    valid,
                })
            }
        }
    }
    if let Some(path) = native::game_log(runner)
        && let Some(text) = read(&path, 8 << 20)
        && let Some((at, stamp, build)) = text.lines().next().and_then(native::header)
        && at <= SystemTime::now()
        && runner
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|mtime| mtime <= at)
        && super::evidence::launcher_version(runner)
            .is_none_or(|v| v.trim_start_matches('v') == build)
    {
        all.push(Source {
            loader: "native",
            dir: roots.mods.clone(),
            file: "game.log",
            valid: text.matches("vodka build").count() == 1 && !text.contains("LARP_NO_MODS=1"),
            text,
            when: Some(stamp),
        });
    }
    all
}
fn key(src: &Source) -> String {
    sha256_bytes(format!("{}:{}", src.loader, src.dir.display()).as_bytes())
}
// Digest each complete line in the bounded pre-launch window. Neither an
// append nor a truncated prefix proves a fresh startup.
fn segments(src: &Source) -> Vec<String> {
    src.text
        .lines()
        .take(50000)
        .map(|line| sha256_bytes(line.as_bytes()))
        .collect()
}
fn fresh(src: &Source, before: &BTreeMap<String, Vec<String>>) -> bool {
    let Some(old) = before.get(&key(src)) else {
        return true;
    };
    let now = segments(src);
    !old.starts_with(&now) && !now.starts_with(old)
}
fn unchanged(src: &Source, logs: &BTreeMap<String, String>) -> bool {
    let Some((size, hash)) = logs.get(&key(src)).and_then(|m| m.split_once(':')) else {
        return false;
    };
    let Ok(size) = size.parse::<usize>() else {
        return false;
    };
    src.text
        .as_bytes()
        .get(..size)
        .is_some_and(|prefix| sha256_bytes(prefix) == hash)
}
fn markers(sources: &[Source]) -> BTreeMap<String, String> {
    sources
        .iter()
        .map(|s| {
            (
                key(s),
                format!("{}:{}", s.text.len(), sha256_bytes(s.text.as_bytes())),
            )
        })
        .collect()
}
impl Watch {
    pub fn begin(s: &Session, id: &str) -> Option<Self> {
        let builds = s.builds_offline();
        let t = super::target(s, &builds, id).ok()?;
        let inventory = crate::inventory::observe(s, t, &s.engine.state(t).ok()?).ok()?;
        if !inventory.warnings.is_empty() {
            return None;
        }
        let runner = t.install.exe.clone();
        Some(Self {
            game: id.into(),
            before: sources(&runner, &inventory)
                .iter()
                .map(|s| (key(s), segments(s)))
                .collect(),
            inventory: fingerprint(&inventory),
            runner,
            since: chrono::Utc::now().timestamp() as u64,
            ..Default::default()
        })
    }
    // Ignore unrelated launchers, an old process and ambiguous or recycled PIDs.
    pub fn check(&mut self) -> bool {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
        let mut sys = System::new();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
        );
        let mut matches = sys.processes().values().filter(|p| {
            p.exe().is_some_and(|x| {
                x.to_string_lossy()
                    .trim_start_matches(r"\\?\")
                    .replace('\\', "/")
                    .eq_ignore_ascii_case(
                        &self
                            .runner
                            .to_string_lossy()
                            .trim_start_matches(r"\\?\")
                            .replace('\\', "/"),
                    )
            })
        });
        if let Some(p) = matches.next() {
            let current = (p.pid().as_u32(), p.start_time());
            if matches.next().is_some()
                || current.1 < self.since
                || self.process.is_some_and(|v| v != current)
            {
                self.ended = true;
                return false;
            }
            self.process = Some(current);
            true
        } else {
            self.ended = self.process.is_some();
            false
        }
    }
}

fn events(src: &Source, i: &Inventory, verified: bool) -> Vec<Event> {
    let mut out: Vec<Event> = vec![];
    let mut names = BTreeMap::new();
    for f in &i.files {
        if f.eligible
            && f.location.parent() == Some(src.dir.as_path())
            && (src.loader == f.loader || src.loader == "vise" && f.loader == "vicehook")
        {
            names.insert(f.name.to_ascii_lowercase(), f);
        }
    }
    for line in src
        .text
        .lines()
        .filter(|line| line.len() <= 4096)
        .take(50000)
    {
        let lower = line.trim().to_ascii_lowercase();
        let msg = lower
            .strip_prefix("[info] ")
            .or_else(|| {
                lower
                    .split_once("] ")
                    .filter(|(prefix, _)| !prefix.contains(".asi"))
                    .map(|x| x.1)
            })
            .unwrap_or(&lower);
        let item = if src.loader == "native" {
            msg.strip_prefix("mod ")
                .and_then(|m| m.split_once(" loaded ("))
                .and_then(|(n, p)| {
                    let f = *names.get(&format!("{n}.dll"))?;
                    (p == format!("{}).", f.location.to_string_lossy().to_lowercase()))
                        .then_some((f, "started"))
                })
        } else {
            let quoted = msg
                .split_once('\'')
                .and_then(|(_, r)| r.split_once('\''))
                .and_then(|(n, _)| names.get(n))
                .copied();
            let plugin = msg
                .strip_prefix("plugin ")
                .and_then(|p| p.split_once(": "))
                .and_then(|(n, _)| names.get(n))
                .copied();
            let tracker = !msg.contains("auto_tracker.luau")
                && (msg.contains("auto_tracker")
                    || msg.contains("autotracker")
                    || msg.contains("lootgoblin"));
            let f = quoted.or(plugin).or_else(|| {
                if tracker {
                    names.get("auto_tracker.asi").copied()
                } else if msg.contains("stash bag") {
                    names.get("stashbag.asi").copied()
                } else {
                    None
                }
            });
            let Some(f) = f else { continue };
            let kind = if msg.contains("gameinput ready") {
                "input_ready"
            } else if msg.contains("gameinput unavailable") {
                "input_missing"
            } else if (msg.contains("bind") || msg.contains("socket"))
                && (msg.contains("fail") || msg.contains("in use") || msg.contains("cannot"))
            {
                "port"
            } else if msg.contains("nearby")
                && (msg.contains("missing")
                    || msg.contains("unavailable")
                    || msg.contains("disabled")
                    || msg.contains("unsupported"))
            {
                "capability"
            } else if msg.contains("missing module") || msg.contains("module could not be found") {
                "module"
            } else if msg.contains("failed to load")
                || msg.contains("initialization failed")
                || msg.contains("failed to initialize")
            {
                "failure"
            } else if msg.contains("crashed") && (quoted.is_some() || plugin.is_some()) {
                "crash"
            } else if src.loader == "vise"
                && msg.starts_with("loaded plain asi '")
                && quoted.is_some()
            {
                "mapped"
            } else if (src.loader == "vise"
                && msg.starts_with("loaded plugin '")
                && quoted.is_some())
                || (src.loader == "shvi" && plugin.is_some() && msg.ends_with(": load returned 0"))
                || msg.starts_with("auto_tracker.asi: initialized")
                || msg.starts_with("[auto_tracker.asi] started")
            {
                "started"
            } else {
                continue;
            };
            Some((f, kind))
        };
        let Some((f, kind)) = item else { continue };
        if kind.starts_with("input_") {
            out.retain(|e| !e.kind.starts_with("input_") || e.path != f.path)
        }
        let time = src.when.clone().or_else(|| {
            line.get(1..13)
                .filter(|s| chrono::NaiveTime::parse_from_str(s, "%H:%M:%S%.3f").is_ok())
                .map(str::to_string)
        });
        if !out.iter().any(|e| e.path == f.path && e.kind == kind) {
            out.push(Event {
                loader: src.loader.into(),
                source: src.file.into(),
                path: f.path.clone(),
                kind: kind.into(),
                time,
                verified,
                sha256: f.sha256.clone(),
            });
        }
        if out.len() >= 256 {
            break;
        }
    }
    out
}
fn aggregate(run: &mut Run, i: &Inventory) {
    let mut hashes = BTreeMap::new();
    for e in run
        .events
        .iter()
        .filter(|e| e.verified && e.kind == "started")
    {
        if let Some(f) = i
            .files
            .iter()
            .find(|f| f.eligible && f.path == e.path && f.role == "plugin")
            && let Some(hash) = &f.sha256
            && let Some((loader, path)) = hashes.insert(hash, (&e.loader, &e.path))
            && loader != &e.loader
            && path != &e.path
        {
            run.doubled.extend([path.clone(), e.path.clone()]);
        }
    }
    // Preserve adjacent pairs so each project sees both loaders.
}
// Called by the serialized desktop scan only. Library scans leave the game and profile untouched.
pub fn reconcile(s: &Session, r: &mut FrameworkReport, watch: Option<&Watch>) {
    let Ok(install) = s.install(None) else { return };
    if install.id != r.install_id || install.id != crate::config::Install::id_for(&install.exe) {
        return;
    }
    let file = s.dirs.home.join(format!("launch-{}.json", install.id));
    let mut history: Vec<Run> =
        if plain(&file, false) && file.metadata().is_ok_and(|m| m.len() < 2 << 20) {
            let Some(h) = fs::read(&file)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
            else {
                return;
            };
            h
        } else if file.symlink_metadata().is_ok() {
            return;
        } else {
            vec![]
        };
    let i = &r.inventory;
    let sources = sources(&install.exe, i);
    let logs = markers(&sources);
    let inventory = fingerprint(i);
    let observed = watch.filter(|w| {
        w.game == r.install_id
            && w.runner == install.exe
            && w.process.is_some()
            && !w.ended
            && w.inventory == inventory
            && i.warnings.is_empty()
    });
    let mut all = vec![];
    for src in &sources {
        let fresh = observed.is_some_and(|w| fresh(src, &w.before));
        let timestamp_ok = src.when.as_ref().is_none_or(|v| {
            chrono::DateTime::parse_from_rfc3339(v).is_ok_and(|at| {
                observed
                    .and_then(|w| w.process)
                    .is_some_and(|p| at.timestamp() >= p.1 as i64)
            })
        });
        all.extend(events(src, i, src.valid && fresh && timestamp_ok));
    }
    // A new observed process supersedes the last launch even when both logs are stale.
    // Keep an empty boundary until fresh plugin evidence arrives for this process.
    if let Some(w) = observed
        && (!history.is_empty() || all.iter().any(|e| e.verified))
    {
        let id = format!("{:?}", w.process);
        let mut run = Run {
            key: id.clone(),
            inventory: inventory.clone(),
            logs: logs.clone(),
            at: chrono::DateTime::from_timestamp(w.process.unwrap().1 as i64, 0)
                .map(|d| d.to_rfc3339())
                .unwrap_or_default(),
            events: all.iter().filter(|e| e.verified).cloned().collect(),
            ..Default::default()
        };
        let seen = |loader: &str| {
            sources
                .iter()
                .any(|src| src.loader == loader && src.valid && fresh(src, &w.before))
        };
        run.complete =
            (!i.roots.vise || seen("vise")) && (!(i.roots.shvi || i.roots.bridge) || seen("shvi"));
        aggregate(&mut run, i);
        history.retain(|h| h.key != id && !h.events.is_empty());
        for e in &mut run.events {
            if e.kind == "crash"
                && history.iter().any(|h| {
                    h.events.iter().any(|old| {
                        old.path == e.path
                            && old.loader == e.loader
                            && old.kind.starts_with("crash")
                    })
                })
            {
                e.kind = "crash_repeated".into()
            }
        }
        history.insert(0, run);
        history.truncate(5);
        // Large histories remain readable on the next boot even with long paths.
        while history.len() > 1
            && serde_json::to_vec_pretty(&history).is_ok_and(|b| b.len() >= 2 << 20)
        {
            history.pop();
        }
        if matches!(file.with_extension("tmp").symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
            && serde_json::to_vec_pretty(&history).is_ok_and(|b| b.len() < 2 << 20)
        {
            let _ = write_json_atomic(&file, &history);
        }
    }
    let current = history.first().is_some_and(|h| {
        !h.events.is_empty()
            && h.inventory == inventory
            && h.logs.len() == logs.len()
            && sources.iter().all(|src| unchanged(src, &h.logs))
            && i.warnings.is_empty()
    });
    r.launch = Report {
        state: if current { "observed" } else { "awaiting" },
        events: if current { vec![] } else { all },
        last: if current {
            history.first().cloned()
        } else {
            None
        },
        previous: history
            .iter()
            .skip(usize::from(current))
            .find(|h| !h.events.is_empty())
            .cloned(),
    };
}
