//! Historical VODKA loader evidence. Never open a path supplied by a log.
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{Component, File, Roots, TokenPath, evidence, plain};

const LIMIT: u64 = 8 * 1024 * 1024;

pub(super) fn annotate(c: &mut Component, roots: &Roots, files: &[File], runner: &Path) {
    c.evidence.push("The native loader is built into VODKA and updates with the runner. LARP_NO_MODS=1 skips native loading.".into());
    if let Some((names, time)) = last_load(roots, files, runner) {
        c.status = "loaded".into();
        let count = names.len();
        c.loaded_files = names;
        c.evidence.push(format!(
            "Americas Launcher game.log ({time}) recorded successful loads for {count} current DLL paths."
        ));
    } else {
        c.evidence.push(
            "No matching VODKA launch could confirm loading of the current native DLLs.".into(),
        );
    }
}

pub(super) fn game_log(runner: &Path) -> Option<PathBuf> {
    use crate::{americas, paths::local_app_data};
    let equal = |a: &Path, b: &Path| {
        a.to_string_lossy()
            .replace('\\', "/")
            .eq_ignore_ascii_case(&b.to_string_lossy().replace('\\', "/"))
    };
    if equal(runner, &local_app_data().join("vodka").join("vodka.exe")) {
        let import = americas::detect()?;
        let mut candidates = import.candidates.iter().filter(|c| c.build_id == "vodka");
        let selected = candidates.next()?;
        if candidates.next().is_some() || !equal(&selected.exe, runner) {
            return None;
        }
        return Some(americas::launcher_home().join("logs/game.log"));
    }
    let mut path = runner;
    for part in [
        "vodka.exe",
        "release",
        "target",
        "vodka",
        "sources",
        "AmericasLauncher",
    ] {
        if !path.file_name()?.eq_ignore_ascii_case(part) {
            return None;
        }
        if part != "AmericasLauncher" {
            path = path.parent()?;
        }
    }
    Some(path.join("logs").join("game.log"))
}

// VODKA's tracing header uses ANSI colors even in redirected output.
pub(super) fn header(line: &str) -> Option<(SystemTime, String, String)> {
    if line.len() > 2048 {
        return None;
    }
    let mut clean = String::new();
    let mut parts = line.split("\x1b[");
    clean.push_str(parts.next()?);
    for part in parts {
        let (codes, rest) = part.split_once('m')?;
        if !codes.bytes().all(|b| b.is_ascii_digit() || b == b';') {
            return None;
        }
        clean.push_str(rest);
    }
    let (stamp, rest) = clean.split_once(' ')?;
    let time = chrono::DateTime::parse_from_rfc3339(stamp).ok()?;
    let version = rest
        .trim_start()
        .strip_prefix("INFO vodka: vodka build version=\"")?
        .split_once('"')?
        .0;
    semver::Version::parse(version).ok()?;
    Some((time.into(), stamp.to_string(), version.to_string()))
}

fn last_load(roots: &Roots, files: &[File], runner: &Path) -> Option<(Vec<String>, String)> {
    let path = game_log(runner)?;
    if !runner.is_absolute()
        || runner.parent()? != roots.exe
        || !plain(runner, false)
        || !plain(&path, false)
        || !plain(&roots.mods, true)
    {
        return None;
    }
    let log = fs::File::open(path).ok()?;
    let meta = log.metadata().ok()?;
    if meta.len() > LIMIT {
        return None;
    }
    let mut data = Vec::new();
    log.take(LIMIT + 1).read_to_end(&mut data).ok()?;
    if data.len() as u64 != meta.len() {
        return None;
    }
    let mut lines = data
        .split(|b| *b == b'\n')
        .filter_map(|line| std::str::from_utf8(line).ok());
    let (at, stamp, version) = header(lines.next()?)?;
    if at > SystemTime::now()
        || at > meta.modified().ok()?
        || at < fs::metadata(runner).ok()?.modified().ok()?
        || evidence::launcher_version(runner).is_some_and(|v| v.trim_start_matches('v') != version)
    {
        return None;
    }

    // Compare complete success records generated from the inventory. The
    // duplicate tracing records and similarly named files cannot add hits.
    let mut expected = BTreeMap::new();
    for file in files {
        if !file.enabled
            || !file.token.starts_with("{mods}/")
            || file.token.matches('/').count() != 1
            || !file.name.ends_with(".dll")
            || !file.modified.is_some_and(|t| t <= at)
        {
            continue;
        }
        let disk = TokenPath::parse(&file.token).ok()?.resolve(roots);
        if !plain(&disk, false) {
            continue;
        }
        let name = disk.file_stem()?.to_str()?;
        expected.insert(
            format!("Mod {name} loaded ({}).", disk.to_str()?).to_ascii_lowercase(),
            disk.file_name()?.to_str()?.to_owned(),
        );
    }
    let mut names = vec![];
    for line in lines {
        if line.contains("vodka build") || line.contains("mods: off (LARP_NO_MODS=1)") {
            return None;
        }
        if line.starts_with("Mod ")
            && let Some(name) = expected.remove(&line.trim_end_matches('\r').to_ascii_lowercase())
        {
            names.push(name);
        }
    }
    names.sort();
    (!names.is_empty()).then_some((names, stamp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_current_top_level_dll_paths_from_one_matching_launch_count() {
        let dir = tempfile::tempdir().unwrap();
        let host = dir.path().join("AmericasLauncher");
        let exe = host.join("sources/vodka/target/release");
        let runner = exe.join("vodka.exe");
        let roots = Roots {
            root: exe.clone(),
            exe,
            mods: dir.path().join("custom"),
        };
        let log = game_log(&runner).unwrap();
        for p in [&roots.exe, &roots.mods, log.parent().unwrap()] {
            fs::create_dir_all(p).unwrap();
        }
        let path = roots.mods.join("Sample.dll");
        for p in [&runner, &path] {
            fs::File::create(p)
                .unwrap()
                .set_modified(SystemTime::UNIX_EPOCH)
                .unwrap();
        }
        let mut files = [File {
            loader: "native",
            name: "sample.dll".into(),
            token: "{mods}/Sample.dll".into(),
            enabled: true,
            modified: Some(SystemTime::UNIX_EPOCH),
            signature: None,
            hash: None,
            version: None,
            project: None,
            owner: None,
            evidence: vec![],
        }];
        let header =
            "\x1b[2m2023-07-01T12:00:00Z\x1b[0m  INFO vodka: vodka build version=\"0.8.1\"\n";
        let loaded = format!("Mod Sample loaded ({}).\r\n", path.display());
        let check = |text: &str, files: &[File]| {
            fs::write(&log, text).unwrap();
            last_load(&roots, files, &runner).map(|m| m.0.len())
        };
        assert_eq!(check(&format!("{header}{loaded}{loaded}"), &files), Some(1));
        assert_eq!(check(&format!("{header}{loaded}{header}"), &files), None);
        assert_eq!(
            check(
                &format!(
                    "{header}Mod Sample loaded ({}).",
                    roots.exe.join("Sample.dll").display()
                ),
                &files
            ),
            None
        );
        assert_eq!(check(&loaded, &files), None);
        assert!(game_log(&host.join("sources/copy/target/release/vodka.exe")).is_none());
        files[0].enabled = false;
        assert_eq!(check(&format!("{header}{loaded}"), &files), None);
        files[0].enabled = true;
        files[0].modified = Some(SystemTime::now());
        assert_eq!(check(&format!("{header}{loaded}"), &files), None);
    }
}
