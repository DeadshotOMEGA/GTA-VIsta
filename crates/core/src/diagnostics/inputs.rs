use super::*;
use crate::engine::Target;
use sha2::{Digest, Sha256};

/// Use the same ownership and enabled state as My Mods, including legacy
/// VIsta deployments. Never pass a caller-provided glob or folder to Python.
pub(super) fn eligible(session: &Session, target: Target<'_>) -> Result<Vec<String>> {
    let roots = target.roots();
    if !plain(&roots.exe.join("scripts"), true) {
        return Ok(vec![]);
    }
    let mut paths: Vec<_> = session
        .engine
        .foreign(target)?
        .into_iter()
        .filter(|f| f.enabled)
        .map(|f| f.path)
        .collect();
    let state = session.engine.state(target)?;
    for owner in state.mods.values().filter(|m| m.enabled) {
        paths.extend(owner.files.iter().map(|f| f.path.to_string()));
    }
    paths.retain(|p| is_script(p, &roots));
    paths.sort_by_cached_key(|p| p.to_ascii_lowercase());
    paths.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    Ok(paths)
}

pub(super) fn is_script(path: &str, roots: &Roots) -> bool {
    let lower = path.to_ascii_lowercase();
    let Some(name) = lower.strip_prefix("{exe}/scripts/") else {
        return false;
    };
    name.ends_with(".luau")
        && !name.contains('/')
        && TokenPath::parse(path).is_ok_and(|p| plain(&p.resolve(roots), false))
}

pub(super) fn key(common: &str, path: &str, source: &str) -> String {
    sha256_bytes(format!("{common}\0{path}\0{source}").as_bytes())
}

fn invalid() -> Error {
    Error::Other("Cannot inspect a linked, oversized or unreadable diagnostic input.".into())
}

fn feed(hasher: &mut Sha256, path: &Path, content: bool) -> Result<()> {
    hasher.update(path.to_string_lossy().as_bytes());
    let Ok(meta) = path.symlink_metadata() else {
        hasher.update([0]);
        return Ok(());
    };
    if !plain(path, false) {
        return Err(invalid());
    }
    hasher.update(meta.len().to_le_bytes());
    if let Ok(t) = meta.modified().and_then(|t| {
        t.duration_since(std::time::UNIX_EPOCH)
            .map_err(std::io::Error::other)
    }) {
        hasher.update(t.as_nanos().to_le_bytes());
    }
    if content {
        if meta.len() > 16 * 1024 * 1024 {
            return Err(invalid());
        }
        hasher.update(fs::read(path).map_err(|_| invalid())?);
    }
    Ok(())
}

fn tree(hasher: &mut Sha256, dir: &Path, depth: usize, content: bool) -> Result<()> {
    if dir.symlink_metadata().is_err() {
        hasher.update([0]);
        return Ok(());
    }
    if !plain(dir, true) {
        return Err(invalid());
    }
    let walk = walkdir::WalkDir::new(dir)
        .max_depth(depth)
        .follow_links(false)
        .sort_by_file_name();
    let mut bytes = 0u64;
    for (i, item) in walk.into_iter().enumerate() {
        let e = item.map_err(|_| invalid())?;
        if i > 10000 || e.file_type().is_symlink() {
            return Err(invalid());
        }
        if e.file_type().is_dir() {
            if !plain(e.path(), true) {
                return Err(invalid());
            }
            hasher.update(e.path().to_string_lossy().as_bytes());
        } else {
            if content {
                bytes = bytes.saturating_add(e.metadata().map_err(|_| invalid())?.len());
                if bytes > 64 * 1024 * 1024 {
                    return Err(invalid());
                }
            }
            feed(hasher, e.path(), content)?;
        }
    }
    Ok(())
}

impl Inspector {
    pub(super) fn source(&self, path: &str) -> Result<String> {
        if !self.eligible.iter().any(|p| p == path) || !is_script(path, &self.roots) {
            return Err(invalid());
        }
        let disk = TokenPath::parse(path)?.resolve(&self.roots);
        if disk.metadata().map_err(|_| invalid())?.len() > 1024 * 1024 {
            return Err(invalid());
        }
        fs::read_to_string(disk).map_err(|_| invalid())
    }

    pub(super) fn script_context(&self) -> Result<String> {
        let root = &self.roots.exe;
        let mut h = Sha256::new();
        h.update(crate::VERSION);
        h.update(process::PINS);
        h.update(self.version()?);
        h.update(self.install_id.as_bytes());
        h.update(self.build.as_deref().unwrap_or_default());
        for rel in [
            "vise-bundle.json",
            "profiles/1.0.2.1.json",
            "profiles/natives.1.0.2.1.json",
            "vise.ini",
        ] {
            feed(&mut h, &root.join(rel), true)?;
        }
        for rel in ["vise_core.dll", "plugins/vise-luau.asi"] {
            feed(&mut h, &root.join(rel), false)?;
        }
        tree(&mut h, &root.join("scripts/lib"), 12, true)?;
        Ok(hex::encode(h.finalize()))
    }

    pub(super) fn doctor_key(&self) -> Result<String> {
        let root = &self.roots.exe;
        let mut h = Sha256::new();
        h.update(self.script_context()?);
        h.update(self.roots.mods.to_string_lossy().as_bytes());
        for rel in [
            ".vise-install-manifest.json",
            ".vise-manage-manifest.json",
            "ViceHook.ini",
        ] {
            feed(&mut h, &root.join(rel), true)?;
        }
        for rel in [
            "xinput1_4.dll",
            "xinput1_4.dll.off",
            "ViceHook.dll",
            "vise.log",
            "bin/ViceHook.dll",
            "bin/ViceMenu.asi",
        ] {
            feed(&mut h, &root.join(rel), false)?;
        }
        tree(&mut h, &root.join("plugins"), 1, false)?;
        tree(&mut h, &root.join("plugins/.disabled"), 1, false)?;
        tree(&mut h, &root.join("scripts/.disabled"), 1, false)?;
        // Bundle assets may be nested among tens of thousands of streamed
        // textures. Track the installer's explicit inventory, not whole trees.
        let manifest = root.join(".vise-install-manifest.json");
        if let Ok(bytes) = fs::read(manifest)
            && let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes)
            && let Some(files) = value.get("file_hashes").and_then(|v| v.as_object())
        {
            for rel in files.keys().take(4096) {
                if !rel.is_empty() && check_relative(rel).is_ok() {
                    feed(&mut h, &root.join(rel), false)?;
                }
            }
        }
        tree(&mut h, &root.join("profiles"), 1, false)?;
        tree(&mut h, &root.join("scripts"), 1, false)?;
        for path in &self.eligible {
            h.update(self.source(path)?.as_bytes());
        }
        // Large streamed asset trees aren't executable inventories. Bound this
        // walk to the same top-level mod files checked by Doctor.
        tree(&mut h, &root.join("mods"), 1, false)?;
        Ok(hex::encode(h.finalize()))
    }
}
