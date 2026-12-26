//! Compare top-level ASI files around a user-run installer. This module only reads files.
use crate::error::IoContext;
use crate::frameworks::{plain, target};
use crate::paths::{Roots, check_relative};
use crate::session::Session;
use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::Path;

const MAX_FILE: u64 = 128 << 20;
const MAX_TOTAL: u64 = 512 << 20;

#[derive(Clone, Debug)]
struct Asi {
    name: String,
    hash: [u8; 32],
}

type Folder = BTreeMap<String, Asi>;

#[derive(Clone, Debug)]
pub struct Snapshot {
    install_id: String,
    roots: Roots,
    mods: Option<Folder>,
    plugins: Folder,
}

fn incomplete() -> Error {
    Error::Invalid("Could not reliably compare installed ASI files.".into())
}

fn inspect(dir: &Path, budget: &mut u64) -> Result<Option<Folder>> {
    if dir
        .symlink_metadata()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        return Ok(None);
    }
    if !plain(dir, true) {
        return Err(incomplete());
    }
    let mut found = Folder::new();
    let mut buf = [0; 32 * 1024];
    for (index, entry) in fs::read_dir(dir)
        .ctx(|| "listing ASI files".into())?
        .enumerate()
    {
        if index >= 10_000 {
            return Err(incomplete());
        }
        let path = entry.ctx(|| "reading ASI directory entry".into())?.path();
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("asi"))
        {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(incomplete)?;
        if !plain(&path, false) || check_relative(name).is_err() {
            return Err(incomplete());
        }
        let file = fs::File::open(&path).ctx(|| "opening ASI file".into())?;
        let size = file.metadata().ctx(|| "checking ASI size".into())?.len();
        if size > MAX_FILE || size == 0 {
            return Err(incomplete());
        }
        *budget = budget.checked_sub(size).ok_or_else(incomplete)?;
        let mut reader = file.take(size + 1);
        let mut digest = Sha256::new();
        loop {
            let n = reader.read(&mut buf).ctx(|| "hashing ASI file".into())?;
            if n == 0 {
                break;
            }
            digest.update(&buf[..n]);
        }
        let item = Asi {
            name: name.into(),
            hash: digest.finalize().into(),
        };
        // Reject size changes and case-ambiguous names rather than treating them as removals.
        if reader.limit() != 1 || found.insert(name.to_lowercase(), item).is_some() {
            return Err(incomplete());
        }
    }
    Ok(Some(found))
}

pub fn snapshot(session: &Session, install_id: &str) -> Result<Snapshot> {
    let builds = session.builds_offline();
    let roots = target(session, &builds, install_id)?.roots();
    capture(roots, install_id)
}

fn capture(roots: Roots, install_id: &str) -> Result<Snapshot> {
    let mut budget = MAX_TOTAL;
    Ok(Snapshot {
        mods: inspect(&roots.mods, &mut budget)?,
        plugins: inspect(&roots.exe.join("plugins"), &mut budget)?.unwrap_or_default(),
        install_id: install_id.into(),
        roots,
    })
}

/// Require a new destination, matching filename and digest, and a confirmed source removal.
pub fn moved(before: &Snapshot, after: &Snapshot) -> Vec<String> {
    let (Some(old), Some(current)) = (&before.mods, &after.mods) else {
        return vec![];
    };
    if before.install_id != after.install_id || before.roots != after.roots {
        return vec![];
    }
    let duplicates = current
        .values()
        .chain(before.plugins.values())
        .map(|f| f.hash)
        .collect::<BTreeSet<_>>();
    after
        .plugins
        .iter()
        .filter(|(key, file)| {
            old.get(*key).is_some_and(|src| src.hash == file.hash)
                && !current.contains_key(*key)
                && !before.plugins.contains_key(*key)
                && !duplicates.contains(&file.hash)
        })
        .map(|(_, file)| file.name.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, Roots) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_path_buf();
        let roots = Roots {
            mods: root.join("custom-mods"),
            exe: root.join("binary"),
            root,
        };
        fs::create_dir(&roots.mods).unwrap();
        fs::create_dir(&roots.exe).unwrap();
        (temp, roots)
    }

    #[test]
    fn only_a_new_unchanged_plugin_removed_from_the_custom_mods_root_counts() {
        let (_temp, roots) = fixture();
        let plugins = roots.exe.join("plugins");
        for name in [
            "Moved.ASI",
            "Copied.asi",
            "Changed.asi",
            "Ignored.dll",
            "Off.asi.off",
        ] {
            fs::write(roots.mods.join(name), name).unwrap();
        }
        let before = capture(roots.clone(), "A").unwrap();
        fs::create_dir(&plugins).unwrap();
        fs::rename(roots.mods.join("Moved.ASI"), plugins.join("Moved.asi")).unwrap();
        fs::copy(roots.mods.join("Copied.asi"), plugins.join("Copied.asi")).unwrap();
        fs::remove_file(roots.mods.join("Changed.asi")).unwrap();
        fs::write(plugins.join("Changed.asi"), "different").unwrap();
        let after = capture(roots.clone(), "A").unwrap();
        assert_eq!(moved(&before, &after), ["Moved.asi"]);
        assert!(moved(&before, &capture(roots.clone(), "B").unwrap()).is_empty());
        fs::rename(&roots.mods, roots.root.join("offline")).unwrap();
        assert!(moved(&before, &capture(roots, "A").unwrap()).is_empty());
    }

    #[test]
    fn a_preexisting_destination_is_not_a_move_and_scans_are_bounded() {
        let (_temp, roots) = fixture();
        let plugins = roots.exe.join("plugins");
        fs::create_dir(&plugins).unwrap();
        let src = roots.mods.join("Both.asi");
        fs::write(&src, "already installed").unwrap();
        fs::copy(&src, plugins.join("Both.asi")).unwrap();
        let before = capture(roots.clone(), "A").unwrap();
        fs::remove_file(src).unwrap();
        let after = capture(roots, "A").unwrap();
        assert!(moved(&before, &after).is_empty());
        assert!(inspect(&plugins, &mut 2).is_err());
    }
}
