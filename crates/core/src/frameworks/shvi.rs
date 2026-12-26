//! ScriptHook VI's standalone session. Its reported ABI is independent of both
//! the DLL release tag and the compatibility layer provided by VISE.
use super::{Component, File, plain};
use crate::paths::Roots;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::SystemTime;

const LIMIT: u64 = 2 * 1024 * 1024;
const CORE: &str = "ScriptHook VI core, ABI ";

fn message(line: &str) -> Option<&str> {
    let (stamp, text) = line.strip_prefix('[')?.split_once("] ")?;
    if stamp.len() != 12 || text.len() > 2048 {
        return None;
    }
    chrono::NaiveTime::parse_from_str(stamp, "%H:%M:%S%.3f").ok()?;
    Some(text)
}

// A boot line alone only says that the DLL was waiting for the game image.
// Keep only the final startup, and require a matching host and successful init.
pub(super) fn session<'a>(text: &'a str, runner: &Path) -> Option<(&'a str, bool)> {
    let runner = runner.to_str()?;
    let mut boot = None;
    let mut host = false;
    let mut ready = false;
    for raw in text.lines() {
        let Some(line) = message(raw) else {
            if raw.contains(CORE) {
                return None;
            }
            continue;
        };
        if let Some(core) = line.strip_prefix(CORE) {
            let (abi, detail) = core.split_once(". ")?;
            if let Some(title) = detail.strip_prefix("Host ") {
                host = boot == Some(abi) && title.ends_with(" (mods-folder start)") && !host;
                if !host {
                    boot = None;
                }
            } else {
                boot = detail
                    .strip_prefix("Loaded from a mods folder by ")
                    .and_then(|s| s.strip_suffix("; waiting for the title image"))
                    .filter(|s| s.eq_ignore_ascii_case(runner))
                    .map(|_| abi);
                host = false;
            }
            ready = false;
        } else if host && let Some(detail) = line.strip_prefix("ready: ") {
            ready = detail
                .strip_suffix(" offline ticks")
                .and_then(|s| s.split_once(" plugin(s); scripts start after "))
                .is_some_and(|(count, ticks)| {
                    count.parse::<u32>().is_ok() && ticks.parse::<u32>().is_ok()
                });
        }
    }
    let abi = boot?;
    let (major, minor) = abi.split_once('.')?;
    if [major, minor]
        .iter()
        .any(|n| n.is_empty() || n.len() > 3 || !n.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    Some((abi, host && ready))
}

// Only compare messages against files enumerated under this standalone host.
fn plugin_names(roots: &Roots, text: &str, at: SystemTime) -> Vec<String> {
    let dir = roots.mods.join("shvi/plugins");
    if !plain(&dir, true) {
        return vec![];
    }
    let Ok(entries) = fs::read_dir(&dir) else {
        return vec![];
    };
    let names: std::collections::BTreeSet<_> = text
        .lines()
        .rev()
        .filter_map(message)
        .take_while(|line| !line.starts_with(CORE))
        .filter_map(|line| {
            line.strip_prefix("plugin ")?
                .strip_suffix(": load returned 0")
        })
        .map(str::to_ascii_lowercase)
        .collect();
    let mut hits = vec![];
    for entry in entries.take(1024).flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let key = name.to_ascii_lowercase();
        if key.ends_with(".asi")
            && names.contains(&key)
            && plain(&entry.path(), false)
            && entry
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t <= at)
        {
            hits.push(name);
        }
    }
    hits.sort();
    hits
}

fn read(path: &Path) -> Option<(String, SystemTime)> {
    if !plain(path, false) {
        return None;
    }
    let log = fs::File::open(path).ok()?;
    let at = log.metadata().ok()?.modified().ok()?;
    let mut text = String::new();
    log.take(LIMIT + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= LIMIT && at <= SystemTime::now()).then_some((text, at))
}

pub(super) fn annotate(c: &mut Component, roots: &Roots, file: &File, unique: bool, runner: &Path) {
    if !unique
        || !file.token.eq_ignore_ascii_case("{mods}/ScriptHookVI.dll")
        || file.status() != "detected"
        || c.status != "detected"
        || runner.parent() != Some(roots.exe.as_path())
        || !plain(runner, false)
    {
        return;
    }
    let dll = roots.mods.join(file.token.trim_start_matches("{mods}/"));
    if !plain(&dll, false) {
        return;
    }
    let Some((text, at)) = read(&roots.mods.join("shvi/shvi.log")) else {
        return;
    };
    let Some((abi, ready)) = session(&text, runner) else {
        return;
    };
    let when = chrono::DateTime::<chrono::Utc>::from(at)
        .format("%Y-%m-%d %H:%M UTC")
        .to_string();
    let modified = |p: &Path| fs::metadata(p).ok()?.modified().ok();
    if file.modified != modified(&dll)
        || file.modified.is_none_or(|m| m > at)
        || modified(runner).is_none_or(|m| m > at)
    {
        c.evidence.push(format!(
            "shvi/shvi.log ({when}) cannot confirm the current DLL and runner."
        ));
        return;
    }
    if !ready || file.signature.is_none() {
        c.evidence.push(format!("shvi/shvi.log ({when}) does not confirm successful standalone initialization for this file."));
        return;
    }
    c.status = "loaded".into();
    c.abi = Some(abi.into());
    c.loaded_files = plugin_names(roots, &text, at);
    c.evidence.push(format!("shvi/shvi.log ({when}) reported standalone ScriptHook VI ready on this runner with plugin ABI {abi}."));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log(runner: &Path) -> String {
        format!(
            "[15:51:55.134] ScriptHook VI core, ABI 1.12. Loaded from a mods folder by {}; waiting for the title image\r\n\
            [15:51:58.847] ScriptHook VI core, ABI 1.12. Host game.exe 0.0.0.0 (mods-folder start)\r\n\
            [15:52:01.582] ready: 1 plugin(s); scripts start after 30 offline ticks\r\n",
            runner.display()
        )
    }

    #[test]
    fn only_the_final_direct_startup_can_confirm_readiness() {
        let runner = Path::new("test path/vodka.exe");
        let full = log(runner);
        assert_eq!(session(&full, runner), Some(("1.12", true)));
        assert_eq!(session(&full, Path::new("elsewhere/vodka.exe")), None);
        assert_eq!(
            session(&full.replace("1.12. Host", "1.13. Host"), runner),
            None
        );
        assert_eq!(session(&full.replace("1.12", "unknown"), runner), None);
        assert_eq!(
            session(&full.replace("1 plugin", "failed plugin"), runner),
            Some(("1.12", false))
        );
        let next = full.clone() + full.lines().next().unwrap();
        assert_eq!(session(&next, runner), Some(("1.12", false)));
    }

    #[test]
    fn standalone_abi_does_not_overwrite_release_or_carry_over_to_a_new_dll() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_owned();
        let roots = Roots {
            exe: root.clone(),
            mods: root.join("mods"),
            root,
        };
        let runner = roots.exe.join("vodka.exe");
        let dll = roots.mods.join("ScriptHookVI.dll");
        let path = roots.mods.join("shvi/shvi.log");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&runner, "runner").unwrap();
        fs::write(&dll, "dll").unwrap();
        let plugins = roots.mods.join("shvi/plugins");
        fs::create_dir_all(&plugins).unwrap();
        fs::write(plugins.join("Track.asi"), b"one").unwrap();
        fs::write(plugins.join("Track.asi.bak"), b"two").unwrap();
        let text = log(&runner).replace("[15:52:01.582] ready", "[15:52:01.381] plugin track.asi: load returned 0\n[15:52:01.481] plugin missing.asi: load returned 0\n[15:52:01.582] ready");
        fs::write(&path, text).unwrap();
        let mut file = File {
            loader: "native",
            token: "{mods}/ScriptHookVI.dll".into(),
            name: "scripthookvi.dll".into(),
            enabled: true,
            modified: dll.metadata().unwrap().modified().ok(),
            version: None,
            project: None,
            owner: None,
            hash: Some("test".into()),
            signature: Some(Default::default()),
            evidence: vec![],
        };
        let inspect = |f: &File, unique| {
            let mut c = Component::from_rule(&Default::default());
            c.status = "detected".into();
            c.version = Some("v2.3.4".into());
            annotate(&mut c, &roots, f, unique, &runner);
            c
        };
        let c = inspect(&file, true);
        assert_eq!(c.status, "loaded");
        assert_eq!(c.abi.as_deref(), Some("1.12"));
        assert_eq!(c.loaded_files, ["Track.asi"]);
        assert_eq!(c.version.as_deref(), Some("v2.3.4"));
        assert!(!c.evidence.join(" ").contains(runner.to_str().unwrap()));
        assert!(inspect(&file, false).abi.is_none());
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86400))
            .unwrap();
        let stale = inspect(&file, true);
        assert_eq!(stale.status, "detected");
        assert!(stale.abi.is_none());
        assert!(stale.evidence[0].contains("1970-01-02"));
        file.token = "{exe}/ScriptHookVI.dll".into();
        assert!(inspect(&file, true).evidence.is_empty());
    }
}
