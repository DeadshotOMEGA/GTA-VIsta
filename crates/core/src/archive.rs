//! Safe zip handling: listing with checks and extraction that cannot escape its folder.

use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

use crate::error::{Error, IoContext, Result};
use crate::paths::check_relative;

/// Largest archive GTA VIsta accepts (compressed).
pub const MAX_ARCHIVE_BYTES: u64 = 300 * 1024 * 1024;
/// Largest total size after extraction.
pub const MAX_EXTRACTED_BYTES: u64 = 1024 * 1024 * 1024;
/// Largest single file in an archive (an app runtime such as a bundled Python DLL can pass 100 MB).
pub const MAX_FILE_BYTES: u64 = 250 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 20_000;
/// Compression ratio above which an entry is treated as a zip bomb.
const MAX_RATIO: u64 = 200;

/// One file in an archive.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    /// Forward-slash path inside the zip.
    pub path: String,
    pub size: u64,
}

/// File names that are game files and must never be in a mod.
pub fn is_game_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    name.ends_with(".rpf")
        || name.starts_with("game_scarlett_master")
        || name.ends_with(".xvc")
        || name == "appxmanifest.xml"
        || name == "microsoftgame.config"
}

/// Files GTA VIsta never places into a game folder: programs and scripts.
pub fn is_executable(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [
        ".exe", ".bat", ".cmd", ".ps1", ".vbs", ".js", ".scr", ".msi", ".lnk", ".com", ".hta",
        ".reg",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

/// Programs a curator may let GTA VIsta place (`program` rules) and start: `.exe` only, never scripts.
pub fn is_program(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".exe")
}

/// Whether a download is a zip (by its first bytes), as opposed to a single file such as a .dll.
pub fn is_zip(path: &Path) -> Result<bool> {
    let mut f = fs::File::open(path).ctx(|| format!("opening {}", path.display()))?;
    let mut magic = [0u8; 4];
    let n = f
        .read(&mut magic)
        .ctx(|| format!("reading {}", path.display()))?;
    Ok(n == 4 && (magic == *b"PK\x03\x04" || magic == *b"PK\x05\x06"))
}

/// The file name a single-file download is stored under: the last part of its URL.
pub fn single_name(url: &str) -> Result<String> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let name = path.rsplit('/').next().unwrap_or("").replace("%20", " ");
    check_relative(&name)
        .map_err(|why| Error::UnsafeArchive(format!("download name '{name}': {why}")))?;
    if name.contains('/') || name.is_empty() {
        return Err(Error::UnsafeArchive(format!("no file name in {url}")));
    }
    Ok(name)
}

fn single_entry(file: &Path, url: &str) -> Result<Entry> {
    let name = single_name(url)?;
    if is_game_file(&name) {
        return Err(Error::UnsafeArchive(format!("'{name}' is a game file")));
    }
    let size = fs::metadata(file).ctx(|| file.display().to_string())?.len();
    if size > MAX_FILE_BYTES {
        return Err(Error::UnsafeArchive(format!(
            "'{name}' is larger than {} MB",
            MAX_FILE_BYTES >> 20
        )));
    }
    Ok(Entry { path: name, size })
}

/// Like [`list`], but a download that is not a zip counts as one file named after its URL.
pub fn list_any(file: &Path, url: &str) -> Result<Vec<Entry>> {
    if is_zip(file)? {
        list(file)
    } else {
        Ok(vec![single_entry(file, url)?])
    }
}

/// Like [`extract`], but a download that is not a zip is copied in as one file named after its URL.
pub fn extract_any(file: &Path, dest: &Path, url: &str) -> Result<Vec<Entry>> {
    if is_zip(file)? {
        return extract(file, dest);
    }
    let e = single_entry(file, url)?;
    fs::create_dir_all(dest).ctx(|| format!("creating {}", dest.display()))?;
    fs::copy(file, dest.join(&e.path)).ctx(|| format!("writing {}", e.path))?;
    Ok(vec![e])
}

/// Lists the files in a zip and checks it: no path escapes, no links, no game files, size limits,
/// no zip bombs, no duplicate names (Windows is case-insensitive), no encrypted entries.
pub fn list(zip_path: &Path) -> Result<Vec<Entry>> {
    let meta = fs::metadata(zip_path).ctx(|| format!("reading {}", zip_path.display()))?;
    if meta.len() > MAX_ARCHIVE_BYTES {
        return Err(Error::UnsafeArchive(format!(
            "archive is larger than {} MB",
            MAX_ARCHIVE_BYTES >> 20
        )));
    }
    let file = fs::File::open(zip_path).ctx(|| format!("opening {}", zip_path.display()))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|e| Error::UnsafeArchive(format!("not a valid zip: {e}")))?;
    if zip.len() > MAX_ENTRIES {
        return Err(Error::UnsafeArchive(format!(
            "more than {MAX_ENTRIES} entries"
        )));
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let e = zip
            .by_index_raw(i)
            .map_err(|e| Error::UnsafeArchive(format!("unreadable entry: {e}")))?;
        let raw = e
            .name()
            .map_err(|err| Error::UnsafeArchive(format!("bad entry name: {err}")))?
            .replace('\\', "/");
        if e.encrypted() {
            return Err(Error::UnsafeArchive(format!(
                "'{raw}' is password-protected"
            )));
        }
        if e.is_symlink() {
            return Err(Error::UnsafeArchive(format!("'{raw}' is a link")));
        }
        if e.is_dir() {
            let d = raw.trim_end_matches('/');
            if !d.is_empty() {
                check_relative(d).map_err(|why| Error::UnsafeArchive(format!("'{raw}': {why}")))?;
            }
            continue;
        }
        check_relative(&raw).map_err(|why| Error::UnsafeArchive(format!("'{raw}': {why}")))?;
        if !seen.insert(raw.to_lowercase()) {
            return Err(Error::UnsafeArchive(format!("'{raw}' appears twice")));
        }
        if is_game_file(&raw) {
            return Err(Error::UnsafeArchive(format!(
                "'{raw}' looks like a game file"
            )));
        }
        let size = e.size();
        if size > MAX_FILE_BYTES {
            return Err(Error::UnsafeArchive(format!(
                "'{raw}' is larger than {} MB",
                MAX_FILE_BYTES >> 20
            )));
        }
        let packed = e.compressed_size().max(1);
        if size > 1024 * 1024 && size / packed > MAX_RATIO {
            return Err(Error::UnsafeArchive(format!(
                "'{raw}' unpacks to an unreasonable size"
            )));
        }
        total += size;
        if total > MAX_EXTRACTED_BYTES {
            return Err(Error::UnsafeArchive(
                "archive unpacks to more than 1 GB".into(),
            ));
        }
        out.push(Entry { path: raw, size });
    }
    if out.is_empty() {
        return Err(Error::UnsafeArchive("archive is empty".into()));
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// Extracts a checked zip into `dest` (which must not exist yet). Every entry is re-checked while
/// writing, and the bytes written are capped at the declared size.
pub fn extract(zip_path: &Path, dest: &Path) -> Result<Vec<Entry>> {
    let entries = list(zip_path)?;
    let file = fs::File::open(zip_path).ctx(|| format!("opening {}", zip_path.display()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| Error::UnsafeArchive(e.to_string()))?;
    fs::create_dir_all(dest).ctx(|| format!("creating {}", dest.display()))?;
    let wanted: HashSet<&str> = entries.iter().map(|e| e.path.as_str()).collect();
    for i in 0..zip.len() {
        let mut e = zip
            .by_index(i)
            .map_err(|e| Error::UnsafeArchive(e.to_string()))?;
        if e.is_dir() {
            continue;
        }
        let name = e
            .name()
            .map_err(|err| Error::UnsafeArchive(format!("bad entry name: {err}")))?
            .replace('\\', "/");
        if !wanted.contains(name.as_str()) {
            return Err(Error::UnsafeArchive(format!("unexpected entry '{name}'")));
        }
        let mut target = dest.to_path_buf();
        for seg in name.split('/') {
            target.push(seg);
        }
        if !target.starts_with(dest) {
            return Err(Error::UnsafeArchive(format!("'{name}' escapes the folder")));
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).ctx(|| format!("creating {}", parent.display()))?;
        }
        let declared = e.size();
        let mut out =
            fs::File::create_new(&target).ctx(|| format!("writing {}", target.display()))?;
        let mut limited = (&mut e).take(declared + 1);
        let mut buf = vec![0u8; 1 << 16];
        let mut written = 0u64;
        loop {
            let n = limited
                .read(&mut buf)
                .map_err(|err| Error::UnsafeArchive(format!("'{name}': {err}")))?;
            if n == 0 {
                break;
            }
            written += n as u64;
            if written > declared {
                return Err(Error::UnsafeArchive(format!(
                    "'{name}' is larger than it claims"
                )));
            }
            out.write_all(&buf[..n])
                .ctx(|| format!("writing {}", target.display()))?;
        }
    }
    Ok(entries)
}

/// Marks every file under `dir` read-only, so the library copy cannot be changed by accident.
pub fn make_read_only(dir: &Path) -> Result<()> {
    for e in walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if e.file_type().is_file() {
            let mut perm = fs::metadata(e.path())
                .ctx(|| e.path().display().to_string())?
                .permissions();
            perm.set_readonly(true);
            fs::set_permissions(e.path(), perm).ctx(|| e.path().display().to_string())?;
        }
    }
    Ok(())
}

/// Removes a folder tree even when files in it are read-only.
pub fn remove_tree(dir: &Path) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for e in walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if e.file_type().is_file()
            && let Ok(meta) = fs::metadata(e.path())
        {
            let mut perm = meta.permissions();
            if perm.readonly() {
                #[allow(clippy::permissions_set_readonly_false)]
                perm.set_readonly(false);
                let _ = fs::set_permissions(e.path(), perm);
            }
        }
    }
    fs::remove_dir_all(dir).ctx(|| format!("removing {}", dir.display()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    /// Writes a zip with the given (name, content) pairs.
    pub fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        let f = fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in files {
            z.start_file(*name, opts).unwrap();
            z.write_all(data).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn lists_and_extracts() {
        let t = tempfile::tempdir().unwrap();
        let zp = t.path().join("a.zip");
        make_zip(&zp, &[("bin/x.dll", b"x"), ("mods/K/k.asi", b"kk")]);
        let entries = list(&zp).unwrap();
        assert_eq!(entries.len(), 2);
        let dest = t.path().join("out");
        extract(&zp, &dest).unwrap();
        assert_eq!(fs::read(dest.join("mods/K/k.asi")).unwrap(), b"kk");
    }

    #[test]
    fn rejects_zip_slip() {
        let t = tempfile::tempdir().unwrap();
        for bad in ["../evil.dll", "a/../../evil.dll", "C:/evil.dll", "/abs.dll"] {
            let zp = t.path().join("bad.zip");
            make_zip(&zp, &[(bad, b"x")]);
            let err = list(&zp).unwrap_err();
            assert!(matches!(err, Error::UnsafeArchive(_)), "{bad}: {err}");
        }
    }

    #[test]
    fn rejects_game_files_and_duplicates() {
        let t = tempfile::tempdir().unwrap();
        let zp = t.path().join("g.zip");
        make_zip(&zp, &[("x/update.rpf", b"x")]);
        assert!(list(&zp).is_err());
        make_zip(&zp, &[("A.dll", b"x"), ("a.DLL", b"y")]);
        assert!(list(&zp).is_err());
    }
}
