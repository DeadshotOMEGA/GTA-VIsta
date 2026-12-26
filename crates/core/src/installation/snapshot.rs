//! Observation for one installation session. Events are only a progress signal.
//! Both the before and after inventories come from independent filesystem reads.
use super::{InstallFile, Scope};
use crate::{Error, Result, frameworks::plain, guess::PROXY_NAMES, paths::check_relative};
use notify::{Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(crate) const MAX_ENTRIES: usize = 50_000;
const MAX_DEPTH: usize = 24;
const MAX_FILE: u64 = 1 << 30;
pub(crate) const MAX_TOTAL: u64 = 8 << 30;

/// Only these runner-root files belong to the tracking scope.
pub(super) fn loader(name: &str) -> bool {
    let name = name.strip_suffix(".off").unwrap_or(name);
    PROXY_NAMES.contains(&name)
        || matches!(
            name,
            "scripthookvi.dll"
                | "vicehook.ini"
                | "scripthookvi.ini"
                | "vise.ini"
                | "vise-bundle.json"
                | ".vise-install-manifest.json"
        )
}

fn wardrobe(name: &str) -> bool {
    name.strip_prefix("wardrobe")
        .is_some_and(|n| n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit()))
}

pub(crate) fn ignored(name: &str) -> bool {
    name.starts_with('~')
        || matches!(
            name,
            "tmp" | "temp" | "logs" | "backup" | "backups" | ".git" | "__pycache__"
        )
        || name.ends_with("-backup")
        || name.ends_with("-backups")
        || name.contains(".log.")
        || matches!(
            name.rsplit_once('.'),
            Some((_, "log" | "tmp" | "bak" | "backup" | "part" | "old"))
        )
}

/// Read each ancestor in root-to-leaf order. Missing optional directories can
/// appear during setup, but junctions and inaccessible paths are gaps.
pub(crate) fn directory(path: &Path) -> std::result::Result<bool, ()> {
    let parents: Vec<_> = path
        .ancestors()
        .filter(|p| !p.as_os_str().is_empty())
        .collect();
    for part in parents.into_iter().rev() {
        match part.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Ok(meta) if meta.is_dir() && !linked(&meta) => (),
            _ => return Err(()),
        }
    }
    Ok(true)
}

pub(crate) fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

#[derive(Clone, Copy, PartialEq)]
enum Area {
    Loader,
    Tree,
    Packs,
}

fn areas(scope: &Scope) -> Vec<(String, PathBuf, Area)> {
    let exe = &scope.roots.exe;
    let mut dirs = vec![
        ("{exe}".into(), exe.clone(), Area::Loader),
        ("{exe}/plugins".into(), exe.join("plugins"), Area::Tree),
        ("{exe}/scripts".into(), exe.join("scripts"), Area::Tree),
        ("{mods}".into(), scope.roots.mods.clone(), Area::Tree),
    ];
    if let Some(game) = &scope.game {
        dirs.push(("{game}/pack".into(), game.join("pack"), Area::Packs));
    }
    dirs.extend(
        scope
            .extra
            .iter()
            .map(|(token, dir)| (token.clone(), dir.clone(), Area::Tree)),
    );
    dirs
}

#[derive(Debug)]
pub struct Snapshot {
    pub files: BTreeMap<String, InstallFile>,
    pub warnings: Vec<String>,
    scope: Scope,
    gaps: BTreeSet<String>,
}

impl Snapshot {
    fn gap(&mut self, token: &str) {
        if self.gaps.insert(token.to_lowercase()) {
            match self.warnings.len() {
                0..8 => self.warnings.push(format!(
                    "Incomplete scan of {token}. Review this location manually."
                )),
                8 => self
                    .warnings
                    .push("Additional locations could not be compared.".into()),
                _ => (),
            }
        }
    }

    fn covers(&self, key: &str) -> bool {
        !self.gaps.contains(key)
            && !key
                .match_indices('/')
                .any(|(i, _)| self.gaps.contains(&key[..i]))
    }
}

struct Scan {
    entries: usize,
    bytes: u64,
    out: Snapshot,
}

impl Scan {
    fn visit(&mut self, dir: &Path, token: &str, area: Area, depth: usize) {
        if depth > MAX_DEPTH || directory(dir) != Ok(true) {
            self.out.gap(token);
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            self.out.gap(token);
            return;
        };
        let mut names = BTreeSet::new();
        for entry in entries {
            if self.entries == 0 {
                self.out.gap(token);
                return;
            }
            self.entries -= 1;
            let Ok(entry) = entry else {
                self.out.gap(token);
                continue;
            };
            let Ok(name) = entry.file_name().into_string() else {
                self.out.gap(token);
                continue;
            };
            let lower = name.to_lowercase();
            if ignored(&lower)
                || (area == Area::Loader && !loader(&lower))
                || (area == Area::Packs && !wardrobe(&lower))
            {
                continue;
            }
            if token.len() + name.len() > 2048 || check_relative(&name).is_err() {
                self.out.gap(token);
                continue;
            }
            let path = entry.path();
            let rel = format!("{token}/{name}");
            let Ok(meta) = path.symlink_metadata() else {
                self.out.gap(&rel);
                continue;
            };
            if !names.insert(lower) || linked(&meta) {
                self.out.gap(&rel);
            } else if meta.is_dir() && area != Area::Loader {
                self.visit(&path, &rel, Area::Tree, depth + 1);
            } else if meta.is_file()
                && area != Area::Packs
                && let Some(hash) = digest(&path, &meta, &mut self.bytes)
            {
                self.out.files.insert(
                    rel.to_lowercase(),
                    InstallFile {
                        path: rel,
                        sha256: Some(hash),
                        size: meta.len(),
                        ..Default::default()
                    },
                );
            } else {
                self.out.gap(&rel);
            }
        }
    }
}

/// A single bounded, no-follow digest shared by tracked installs and the live inventory.
pub(crate) fn digest(path: &Path, meta: &fs::Metadata, budget: &mut u64) -> Option<String> {
    let size = meta.len();
    if size > MAX_FILE || !plain(path, false) {
        return None;
    }
    *budget = budget.checked_sub(size)?;
    let mut opts = fs::OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = opts.open(path).ok()?;
    let opened = file.metadata().ok()?;
    if !opened.is_file() || linked(&opened) || opened.len() != size {
        return None;
    }
    let mut hash = Sha256::new();
    let mut reader = file.take(size + 1);
    let mut buf = [0; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    let after = path.symlink_metadata().ok()?;
    if linked(&after)
        || !after.is_file()
        || reader.limit() != 1
        || after.len() != size
        || after.modified().ok()? != meta.modified().ok()?
    {
        return None;
    }
    Some(hex::encode(hash.finalize()))
}

/// A broad mods override must not turn a recursive inventory into a scan of
/// the whole drive, game or runner, or duplicate plugin and script paths.
fn validate(scope: &Scope) -> Result<()> {
    use crate::ownership::{overlaps, path_key};
    let invalid =
        || Error::Invalid("Check the runner, game and mods folders before tracking.".into());
    let configured = [&scope.roots.exe, &scope.roots.mods]
        .into_iter()
        .chain(&scope.game)
        .chain(scope.extra.iter().map(|(_, dir)| dir));
    for dir in configured {
        if !dir.is_absolute()
            || dir.parent().is_none()
            || dir
                .components()
                .any(|c| c == std::path::Component::ParentDir)
            || directory(dir).is_err()
        {
            return Err(invalid());
        }
    }
    if directory(&scope.roots.exe) != Ok(true) {
        return Err(Error::Invalid(
            "The selected runner folder is unavailable.".into(),
        ));
    }
    let exe = path_key(&scope.roots.exe)?;
    let mods = path_key(&scope.roots.mods)?;
    if exe.starts_with(&mods)
        || overlaps(&exe.join("plugins"), &mods)
        || overlaps(&exe.join("scripts"), &mods)
        || (scope.roots.root.is_absolute() && path_key(&scope.roots.root)?.starts_with(&mods))
    {
        return Err(invalid());
    }
    if let Some(dir) = &scope.game {
        let game = path_key(dir)?;
        if game.starts_with(&mods) || overlaps(&game.join("pack"), &mods) {
            return Err(invalid());
        }
        for (_, dir) in &scope.extra {
            let key = path_key(dir)?;
            if game.starts_with(&key) || overlaps(&game.join("pack"), &key) {
                return Err(invalid());
            }
        }
    }
    Ok(())
}

pub fn capture(scope: &Scope) -> Result<Snapshot> {
    validate(scope)?;
    let mut scan = Scan {
        entries: MAX_ENTRIES,
        bytes: MAX_TOTAL,
        out: Snapshot {
            files: BTreeMap::new(),
            warnings: vec![],
            scope: scope.clone(),
            gaps: BTreeSet::new(),
        },
    };
    for (token, path, area) in areas(scope) {
        match directory(&path) {
            Ok(false) => (),
            Ok(true) => scan.visit(&path, &token, area, 0),
            Err(()) => scan.out.gap(&token),
        }
    }
    Ok(scan.out)
}

/// A move must have exactly one source and destination, counting unchanged
/// duplicates too. A copied dependency is not a relocation of the original.
pub fn diff(before: &Snapshot, after: &Snapshot) -> Vec<InstallFile> {
    let mut changes = Vec::new();
    if before.scope != after.scope {
        return changes;
    }
    let mut unique = BTreeMap::new();
    for (key, file) in &before.files {
        if let Some(hash) = file.sha256.as_deref() {
            unique
                .entry(hash)
                .and_modify(|value| *value = None)
                .or_insert(Some(key));
        }
    }
    let mut seen = BTreeSet::new();
    for file in after.files.values() {
        if let Some(hash) = file.sha256.as_deref()
            && !seen.insert(hash)
        {
            unique.remove(hash);
        }
    }
    let comparable = |key: &str| before.covers(key) && after.covers(key);
    let mut moved = BTreeSet::new();
    for (key, file) in &after.files {
        if !comparable(key) {
            continue;
        }
        let mut row = file.clone();
        if let Some(prior) = before.files.get(key) {
            if prior.sha256 == row.sha256 {
                continue;
            }
            row.change = "modified".into();
            row.previous_sha256.clone_from(&prior.sha256);
        } else if file.size != 0
            && let Some(Some(origin)) = file.sha256.as_deref().and_then(|s| unique.get(s))
            && !after.files.contains_key(*origin)
            && comparable(origin)
        {
            row.change = "moved".into();
            row.from = Some(before.files[*origin].path.clone());
            row.previous_sha256.clone_from(&row.sha256);
            moved.insert(*origin);
        } else {
            row.change = "added".into();
        }
        changes.push(row);
    }
    for (key, old) in &before.files {
        if comparable(key) && !after.files.contains_key(key) && !moved.contains(key) {
            changes.push(InstallFile {
                path: old.path.clone(),
                size: old.size,
                previous_sha256: old.sha256.clone(),
                change: "removed".into(),
                ..Default::default()
            });
        }
    }
    changes
}

/// Keep the native registrations alive only for the selected install session.
/// Never retain raw event paths or use a notification to read arbitrary files.
pub struct Watch {
    watcher: Option<RecommendedWatcher>,
    missed: Arc<AtomicBool>,
}

fn relevant(path: &Path, root: &Path, area: Area) -> bool {
    let Ok(rel) = path.strip_prefix(root) else {
        return false;
    };
    // A nonrecursive runner watch can announce creation of a previously
    // absent plugins, scripts or mods directory before the final scan.
    if rel.as_os_str().is_empty() {
        return area == Area::Tree;
    }
    let Some(first) = rel.iter().next().and_then(|n| n.to_str()) else {
        return false;
    };
    match area {
        Area::Loader => rel.components().count() == 1 && loader(&first.to_ascii_lowercase()),
        Area::Packs if !wardrobe(&first.to_ascii_lowercase()) => false,
        _ => !rel
            .iter()
            .any(|name| ignored(&name.to_string_lossy().to_ascii_lowercase())),
    }
}

impl Watch {
    pub fn start(scope: &Scope, progress: Arc<dyn Fn(u64) + Send + Sync>) -> Self {
        let dirs = areas(scope);
        let missed = Arc::new(AtomicBool::new(false));
        if validate(scope).is_err() {
            return Self {
                watcher: None,
                missed,
            };
        }
        let failed = missed.clone();
        let mut count = 0u64;
        let callback = move |result: notify::Result<notify::Event>| {
            let Ok(event) = result else {
                failed.store(true, Ordering::Relaxed);
                return;
            };
            if event.need_rescan() {
                failed.store(true, Ordering::Relaxed);
            }
            if !matches!(event.kind, EventKind::Access(_))
                && event.paths.iter().any(|path| {
                    dirs.iter()
                        .any(|(_, root, area)| relevant(path, root, *area))
                })
            {
                count = count.saturating_add(1);
                progress(count);
            }
        };
        let mut watcher =
            RecommendedWatcher::new(callback, Config::default().with_follow_symlinks(false)).ok();
        if let Some(w) = &mut watcher {
            for (_, dir, area) in areas(scope) {
                let watch = |w: &mut RecommendedWatcher, path: &Path, mode| match directory(path) {
                    Ok(false) => false,
                    Ok(true) if w.watch(path, mode).is_ok() => true,
                    _ => {
                        missed.store(true, Ordering::Relaxed);
                        false
                    }
                };
                let mode = if area == Area::Tree {
                    RecursiveMode::Recursive
                } else {
                    RecursiveMode::NonRecursive
                };
                if !watch(w, &dir, mode) || area != Area::Packs {
                    continue;
                }
                // Watch only documented pack directories recursively.
                let Ok(entries) = fs::read_dir(&dir) else {
                    missed.store(true, Ordering::Relaxed);
                    continue;
                };
                for item in entries.take(MAX_ENTRIES).flatten() {
                    if wardrobe(&item.file_name().to_string_lossy().to_ascii_lowercase()) {
                        watch(w, &item.path(), RecursiveMode::Recursive);
                    }
                }
            }
        }
        Self { watcher, missed }
    }

    pub fn warnings(&self) -> Vec<String> {
        if self.watcher.is_none() || self.missed.load(Ordering::Relaxed) {
            vec![
                "Live notifications may be incomplete. Finish and review compares the files again."
                    .into(),
            ]
        } else {
            vec![]
        }
    }
}

#[cfg(test)]
mod tests;
