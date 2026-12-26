//! Pins for the complete upstream Windows x64 release, independent of editable
//! receipts or SHA256SUMS.txt. This module only reads files.
use crate::{Error, Result, crypto::sha256_bytes, frameworks::plain, paths::check_relative};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Component, Path};

// GitHub letilav0/VISE releases v{version}, VISE-Runner-Bundle-{version}-windows-x64.zip.
// To update, first verify the GitHub release asset's SHA-256, then compute the
// sorted manifest below over ALL regular files relative to the wrapper directory.
fn pin(version: &str) -> Option<&'static str> {
    match version.strip_prefix('v').unwrap_or(version) {
        // Official Windows runner ZIP SHA-256 d4295e512904354bd1932d01a71ea2cd91a9fd6718635e68794f2c75e584622e
        "0.9.5" => Some("bdfa892537136890dea196b313ba63f5fd934de9a77947103524e6324661e5e6"),
        // ZIP SHA-256 22237d6acde43eb4e04fc2fcad8d23ce2191569620d764fead37f52ffe84a0b9
        "0.9.1" => Some("f21f0dd7197f4e1074476a8a700305b7e3cde4d9cad918a5d556673c3e7b9c14"),
        // ZIP SHA-256 267dc614118ade7307a99246eaee01c975920d6eba5134f08eb2efddff7bce6d
        "0.9.0" => Some("45f4ef0388a30ff260cd1c4b1f009869d6b064d0ccf143d4d3cdbfa3fc52dd76"),
        _ => None,
    }
}

pub fn supported(version: &str) -> bool {
    pin(version).is_some()
}

fn invalid() -> Error {
    Error::Other("VISE installer verification failed. In Frameworks, open Show details and stage a fresh copy from ZIP, or extract a clean official Windows bundle in Staging.".into())
}

pub fn verify(folder: &Path, version: &str) -> Result<()> {
    let expected = pin(version)
        .ok_or_else(|| Error::Other("This VISE installer version has not been verified.".into()))?;
    if tree_hash_for(folder, version)? != expected {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(test)]
fn tree_hash(folder: &Path) -> Result<String> {
    tree_hash_for(folder, "0.9.1")
}

fn tree_hash_for(folder: &Path, version: &str) -> Result<String> {
    if !folder.is_absolute()
        || folder.components().any(|c| c == Component::ParentDir)
        || !plain(folder, true)
    {
        return Err(invalid());
    }
    let newer = matches!(version, "0.9.5" | "v0.9.5");
    let (max_entries, mut remaining) = if newer {
        (190, 28_699_696_u64)
    } else {
        (178, 28_000_000_u64)
    };
    let mut entries = 0;
    let mut dirs = vec![folder.to_owned()];
    let mut files = BTreeMap::new();
    let mut bytes = Vec::new();
    while let Some(dir) = dirs.pop() {
        let before = entries;
        for entry in fs::read_dir(dir).map_err(|_| invalid())? {
            entries += 1;
            if entries > max_entries {
                return Err(invalid());
            }
            let entry = entry.map_err(|_| invalid())?;
            let path = entry.path();
            let rel = path
                .strip_prefix(folder)
                .map_err(|_| invalid())?
                .to_str()
                .ok_or_else(invalid)?
                .replace(std::path::MAIN_SEPARATOR, "/");
            let is_dir = entry.file_type().map_err(|_| invalid())?.is_dir();
            if !rel.is_ascii()
                || rel.split('/').count() > 4
                || check_relative(&rel).is_err()
                || !plain(&path, is_dir)
            {
                return Err(invalid());
            }
            if is_dir {
                dirs.push(path);
                continue;
            }
            let limit = remaining.min(8_000_000);
            let mut options = fs::File::options();
            options.read(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
            }
            let file = options.open(&path).map_err(|_| invalid())?;
            bytes.clear();
            file.take(limit + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| invalid())?;
            if bytes.len() as u64 > limit || files.insert(rel, sha256_bytes(&bytes)).is_some() {
                return Err(invalid());
            }
            remaining -= bytes.len() as u64;
        }
        if entries == before {
            return Err(invalid()); // No empty directories in either official bundle.
        }
    }
    if !files.contains_key("Install-VISE.cmd")
        || (newer && (entries != 190 || remaining != 0 || files.len() != 171))
    {
        return Err(invalid());
    }
    // Sort by case-sensitive portable path. One line per file in sha256sum format.
    let mut manifest = String::new();
    for (path, digest) in files {
        manifest.push_str(&format!("{digest}  {path}\n"));
    }
    Ok(sha256_bytes(manifest.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_exact_reviewed_releases() {
        assert!(supported("v0.9.0"));
        assert!(supported("0.9.1"));
        assert!(supported("v0.9.5"));
        for tag in ["", "vv0.9.1", "v0.9.1-beta", "0.9.2", "../0.9.1"] {
            assert!(!supported(tag));
        }
    }

    #[test]
    fn canonical_tree_binds_names_contents_and_extras() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let payload = root.join("tools/check.py");
        fs::create_dir(root.join("tools")).unwrap();
        fs::write(&payload, b"data").unwrap();
        assert!(tree_hash(root).is_err());
        fs::write(root.join("Install-VISE.cmd"), b"test").unwrap();
        let expected = sha256_bytes(
            format!(
                "{}  Install-VISE.cmd\n{}  tools/check.py\n",
                sha256_bytes(b"test"),
                sha256_bytes(b"data")
            )
            .as_bytes(),
        );
        assert_eq!(tree_hash(root).unwrap(), expected);
        assert!(verify(root, "v0.9.1").is_err());
        fs::write(&payload, b"edit").unwrap();
        assert_ne!(tree_hash(root).unwrap(), expected);
        fs::write(&payload, b"data").unwrap();
        fs::write(root.join("extra.dll"), b"").unwrap();
        assert_ne!(tree_hash(root).unwrap(), expected);
        fs::create_dir(root.join("empty")).unwrap();
        assert!(tree_hash(root).is_err());
    }

    #[test]
    fn oversized_files_rejected() {
        let dir = tempfile::tempdir().unwrap();
        fs::File::create(dir.path().join("Install-VISE.cmd"))
            .unwrap()
            .set_len(8_000_001)
            .unwrap();
        assert!(tree_hash(dir.path()).is_err());
    }

    #[test]
    #[ignore = "Set VISTA_TEST_VISE_FOLDER to an already staged official bundle, no execution"]
    fn staged_bundle() {
        let folder = std::env::var_os("VISTA_TEST_VISE_FOLDER").unwrap();
        let version = std::env::var("VISTA_TEST_VISE_VERSION").unwrap_or_else(|_| "v0.9.1".into());
        verify(Path::new(&folder), &version).unwrap();
    }
}
