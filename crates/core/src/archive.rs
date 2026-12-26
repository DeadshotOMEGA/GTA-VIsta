//! Checked archive handling for library downloads and manual staging.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;

use crate::error::{Error, IoContext, Result};
use crate::paths::check_relative;

/// Compressed limit for the automatic library and default for manual packages.
pub const MAX_ARCHIVE_BYTES: u64 = 300 * 1024 * 1024;
/// Manual ZIPs can contain stored asset packs with little compression.
const MAX_STAGING_ZIP_BYTES: u64 = 512 * 1024 * 1024;
/// Largest total size after extraction.
pub const MAX_EXTRACTED_BYTES: u64 = 1024 * 1024 * 1024;
/// Hard limit for library imports and approval threshold for staging.
pub const MAX_FILE_BYTES: u64 = 250 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 20_000;
/// Compression ratio above which an entry is treated as a zip bomb.
const MAX_RATIO: u64 = 200;

/// One file in an archive.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    /// Forward-slash path inside the package.
    pub path: String,
    pub size: u64,
}

/// A summary of this extraction attempt, computed after all metadata checks.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct StageReview {
    pub largest_path: String,
    pub largest_bytes: u64,
    pub total_bytes: u64,
    pub large_count: usize,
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackageFormat {
    Zip,
    SevenZip,
    Rar,
    Tar,
    TarGz,
    Mod,
    Installer,
}

impl PackageFormat {
    /// The manual transfer, receipt and extraction must agree on this limit.
    pub(crate) fn download_limit(self) -> u64 {
        match self {
            Self::Zip => MAX_STAGING_ZIP_BYTES,
            _ => MAX_ARCHIVE_BYTES,
        }
    }
}

/// Keep the set of downloadable release assets in sync with the staging readers.
pub(crate) fn package_format(filename: &str) -> Option<PackageFormat> {
    if filename.contains('/') || check_relative(filename).is_err() || is_game_file(filename) {
        return None;
    }
    let name = filename.to_ascii_lowercase();
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    Some(match ext {
        "zip" => PackageFormat::Zip,
        "7z" => PackageFormat::SevenZip,
        "rar" => PackageFormat::Rar,
        "tar" => PackageFormat::Tar,
        "tgz" => PackageFormat::TarGz,
        "gz" if stem.ends_with(".tar") => PackageFormat::TarGz,
        "dll" | "asi" | "luau" => PackageFormat::Mod,
        "exe" | "bat" | "cmd" | "msi" => PackageFormat::Installer,
        _ => return None,
    })
}

fn invalid(err: impl std::fmt::Display) -> Error {
    Error::UnsafeArchive(err.to_string())
}

#[derive(Default, PartialEq, Eq)]
enum Policy {
    #[default]
    Library,
    Review,
    Approved,
}

/// Shared checks for every decoder. Directories and implied parent paths count
/// as occupied names so that file/directory conflicts also fail on Linux.
#[derive(Default)]
struct Contents {
    policy: Policy,
    files: Vec<Entry>,
    names: BTreeMap<String, bool>,
    total: u64,
}

impl Contents {
    fn staging(approved: bool) -> Self {
        Self {
            policy: if approved {
                Policy::Approved
            } else {
                Policy::Review
            },
            ..Self::default()
        }
    }

    fn add(&mut self, name: &str, directory: bool, size: u64, packed: u64) -> Result<()> {
        if self.names.len() >= MAX_ENTRIES {
            return Err(invalid(format!("more than {MAX_ENTRIES} entries")));
        }
        if name.is_empty() || name.len() > 4096 {
            return Err(invalid("empty or overlong entry name"));
        }
        check_relative(name).map_err(|why| invalid(format!("'{name}': {why}")))?;
        let key = name.to_lowercase();
        for (i, _) in key.match_indices('/') {
            if self.names.get(&key[..i]) == Some(&false) {
                return Err(invalid(format!("a parent of '{name}' is a file")));
            }
        }
        let prefix = format!("{key}/");
        if self.names.contains_key(&key)
            || (!directory
                && self
                    .names
                    .range(prefix.clone()..)
                    .next()
                    .is_some_and(|(k, _)| k.starts_with(&prefix)))
        {
            return Err(invalid(format!("'{name}' appears twice")));
        }
        let limit = if self.policy == Policy::Library {
            MAX_FILE_BYTES
        } else {
            MAX_EXTRACTED_BYTES
        };
        self.names.insert(key, directory);
        if directory {
            if size != 0 {
                return Err(invalid(format!("directory '{name}' contains file data")));
            }
            return Ok(());
        }
        if is_game_file(name) {
            return Err(invalid(format!("'{name}' looks like a game file")));
        }
        if size > limit {
            return Err(invalid(format!(
                "'{name}' exceeds the {} MiB file limit ({} MiB unpacked)",
                limit >> 20,
                size.div_ceil(1 << 20)
            )));
        }
        if size > 1024 * 1024 && size / packed.max(1) > MAX_RATIO {
            return Err(invalid(format!("'{name}' unpacks to an unreasonable size")));
        }
        self.total += size;
        if self.total > MAX_EXTRACTED_BYTES {
            return Err(invalid("archive unpacks to more than 1 GiB"));
        }
        self.files.push(Entry {
            path: name.to_owned(),
            size,
        });
        Ok(())
    }

    fn finish(mut self) -> Result<Vec<Entry>> {
        if self.files.is_empty() {
            return Err(invalid("archive is empty"));
        }
        if self.policy == Policy::Review {
            let large = self.files.iter().filter(|e| e.size > MAX_FILE_BYTES);
            if let Some(largest) = large.clone().max_by_key(|e| e.size) {
                return Err(Error::LargeStage(StageReview {
                    largest_path: largest.path.clone(),
                    largest_bytes: largest.size,
                    total_bytes: self.total,
                    large_count: large.count(),
                }));
            }
        }
        self.files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(self.files)
    }
}

fn check_expansion(total: u64, packed: u64) -> Result<()> {
    if total > MAX_EXTRACTED_BYTES || (total > 1024 * 1024 && total / packed.max(1) > MAX_RATIO) {
        return Err(invalid("archive unpacks to an unreasonable size"));
    }
    Ok(())
}

fn create_folder(dest: &Path, name: &str) -> Result<()> {
    fs::create_dir_all(dest.join(name)).ctx(|| format!("creating {name}"))
}

/// Unpack a release into a fresh temporary directory for inspection. The caller
/// discards the directory on failure. File contents (including installer files)
/// are preserved, but no archive permissions, links, commands or paths are applied.
pub fn extract_package(file: &Path, dest: &Path, filename: &str) -> Result<Vec<Entry>> {
    extract_package_checked(file, dest, filename, false)
}

/// Approval is scoped to this call. All hard limits and path checks still apply.
pub(crate) fn extract_package_checked(
    file: &Path,
    dest: &Path,
    filename: &str,
    approved: bool,
) -> Result<Vec<Entry>> {
    let kind = package_format(filename)
        .ok_or_else(|| invalid(format!("unsupported or unsafe package name '{filename}'")))?;
    let mut input = fs::File::open(file).ctx(|| format!("opening {}", file.display()))?;
    let packed = input.metadata().ctx(|| file.display().to_string())?.len();
    if packed == 0 {
        return Err(invalid("empty package"));
    }
    if packed > kind.download_limit() {
        return Err(invalid(format!(
            "package exceeds the {} MiB limit",
            kind.download_limit() >> 20
        )));
    }
    fs::create_dir_all(dest).ctx(|| format!("creating {}", dest.display()))?;
    let meta = dest.symlink_metadata().ctx(|| dest.display().to_string())?;
    #[cfg(windows)]
    if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
        return Err(invalid("cannot stage into a reparse point"));
    }
    if !meta.is_dir()
        || dest
            .read_dir()
            .ctx(|| dest.display().to_string())?
            .next()
            .is_some()
    {
        return Err(invalid("staging needs a new, empty directory"));
    }
    let mut contents = Contents::staging(approved);
    match kind {
        PackageFormat::Zip => extract_zip(file, dest, contents),
        PackageFormat::SevenZip => seven_zip(input, dest, packed, contents),
        PackageFormat::Rar => rar(input, dest, contents),
        PackageFormat::Tar => tar_entries(input, dest, packed, contents),
        PackageFormat::TarGz => tar_entries(
            flate2::read::MultiGzDecoder::new(input),
            dest,
            packed,
            contents,
        ),
        PackageFormat::Mod | PackageFormat::Installer => {
            contents.add(filename, false, packed, packed)?;
            let entries = contents.finish()?;
            copy_entry(dest, filename, packed, &mut input)?;
            Ok(entries)
        }
    }
}

fn seven_zip(
    input: fs::File,
    dest: &Path,
    packed: u64,
    mut contents: Contents,
) -> Result<Vec<Entry>> {
    use sevenz_rust2::{ArchiveReader, Password};
    // Limit both the archive header and each decoder's dictionary to 128 MiB.
    let mut reader = ArchiveReader::new_with_memory_limit(input, Password::empty(), 128 * 1024)
        .map_err(invalid)?;
    reader.set_thread_count(1);
    let archive = reader.archive();
    for (i, file) in archive.files.iter().enumerate() {
        let attrs = file.windows_attributes;
        let unix_type = (attrs >> 16) & 0xf000;
        if file.is_anti_item
            || archive.is_file_encrypted(i)
            || attrs & 0x400 != 0
            || !matches!(unix_type, 0 | 0x4000 | 0x8000)
        {
            return Err(invalid(format!("unsupported 7z entry '{}'", file.name)));
        }
        let name = file.name.replace('\\', "/");
        let name = if file.is_directory {
            name.trim_end_matches('/')
        } else {
            &name
        };
        contents.add(name, file.is_directory, file.size, packed)?;
    }
    // Solid streams share a compressed size. Check their full output before decoding.
    let mut streams = archive.pack_sizes().iter().copied();
    let mut unpacked = 0u64;
    for block in &archive.blocks {
        let block_bytes = streams
            .by_ref()
            .take(block.packed_streams().len())
            .fold(0u64, u64::saturating_add);
        check_expansion(block.get_unpack_size(), block_bytes)?;
        unpacked = unpacked.saturating_add(block.get_unpack_size());
    }
    check_expansion(unpacked, packed)?;
    if unpacked != contents.total {
        return Err(invalid("inconsistent 7z file sizes"));
    }
    let entries = contents.finish()?;
    reader
        .for_each_entries(|file, data| {
            let name = file.name.replace('\\', "/");
            if file.is_directory {
                create_folder(dest, name.trim_end_matches('/'))
            } else {
                copy_entry(dest, &name, file.size, data)
            }
            .map_err(|err| sevenz_rust2::Error::Other(err.to_string().into()))?;
            Ok(true)
        })
        .map_err(invalid)?;
    Ok(entries)
}

fn rar(input: fs::File, dest: &Path, mut contents: Contents) -> Result<Vec<Entry>> {
    let mut limits = rar_reader::Limits::default();
    limits.max_memory = 128 << 20;
    limits.max_entries = MAX_ENTRIES as u32;
    // Check all RAR headers and any required approval before extracting.
    limits.max_entry_size = MAX_EXTRACTED_BYTES;
    limits.max_total_size = MAX_EXTRACTED_BYTES;
    limits.max_ratio = MAX_RATIO;
    limits.ratio_floor = 1024 * 1024;
    limits.max_volumes = 1;
    // A single input handle, never a resolver that can open adjacent volumes.
    let mut archive = rar_reader::Archive::with_limits(input, limits).map_err(invalid)?;
    for entry in archive.entries() {
        if entry.encrypted || entry.is_link() {
            return Err(invalid(format!("unsupported RAR entry '{}'", entry.name)));
        }
        let name = entry.sanitized_path().map_err(invalid)?;
        contents.add(&name, entry.is_dir(), entry.size, entry.packed_size)?;
    }
    let entries = contents.finish()?;
    for i in 0..archive.entries().len() {
        let entry = &archive.entries()[i];
        let name = entry.sanitized_path().map_err(invalid)?;
        if entry.is_dir() {
            create_folder(dest, &name)?;
        } else {
            let size = entry.size;
            let mut output = new_file(dest, &name)?;
            let written = archive.extract(i, &mut output).map_err(invalid)?;
            if written != size {
                return Err(invalid(format!("wrong RAR size for '{name}'")));
            }
        }
    }
    Ok(entries)
}

fn tar_entries(
    input: impl Read,
    dest: &Path,
    packed: u64,
    mut contents: Contents,
) -> Result<Vec<Entry>> {
    let mut archive = tar::Archive::new(input);
    let mut pending_review = false;
    let mut next_name = None;
    let mut metadata_bytes = 0;
    // Raw mode keeps GNU/PAX extended headers subject to our own allocation
    // limits and avoids the tar library's automatic handling of sparse files.
    for (index, entry) in archive.entries().map_err(invalid)?.raw(true).enumerate() {
        if index >= MAX_ENTRIES {
            return Err(invalid("too many tar entries"));
        }
        let mut entry = entry.map_err(invalid)?;
        let kind = entry.header().entry_type();
        let size = entry.size();
        if kind.is_gnu_longname()
            || kind.is_pax_local_extensions()
            || kind.is_pax_global_extensions()
        {
            if size > 1024 * 1024 || metadata_bytes + size > 16 * 1024 * 1024 {
                return Err(invalid("oversized tar metadata"));
            }
            metadata_bytes += size;
            let mut data = Vec::new();
            entry.read_to_end(&mut data).map_err(invalid)?;
            if kind.is_gnu_longname() {
                next_name = Some(
                    String::from_utf8(data)
                        .map_err(invalid)?
                        .trim_end_matches('\0')
                        .to_owned(),
                );
            } else {
                for field in tar::PaxExtensions::new(&data) {
                    let field = field.map_err(invalid)?;
                    match field.key().map_err(invalid)? {
                        "path" if kind.is_pax_local_extensions() => {
                            next_name = Some(field.value().map_err(invalid)?.to_owned());
                        }
                        "path" | "linkpath" | "size" => {
                            return Err(invalid("unsupported tar metadata"));
                        }
                        k if k.starts_with("GNU.sparse.") => {
                            return Err(invalid("sparse tar file"));
                        }
                        _ => {}
                    }
                }
            }
            continue;
        }
        if !kind.is_dir() && !kind.is_file() {
            return Err(invalid("links and special files are not supported in tar"));
        }
        let raw = match next_name.take() {
            Some(name) => name,
            None => std::str::from_utf8(&entry.path_bytes())
                .map_err(invalid)?
                .to_owned(),
        }
        .replace('\\', "/");
        if kind.is_dir() && matches!(raw.as_str(), "." | "./") && size == 0 {
            continue;
        }
        let name = raw.trim_start_matches("./");
        let name = if kind.is_dir() {
            name.trim_end_matches('/')
        } else {
            name
        };
        contents.add(name, kind.is_dir(), size, packed)?;
        check_expansion(contents.total, packed)?;
        // TAR headers are interleaved with file data. Once review is needed,
        // validate the rest of the stream without writing any more files.
        pending_review |= contents.policy == Policy::Review && size > MAX_FILE_BYTES;
        if pending_review {
            copy_checked(name, size, &mut entry, &mut std::io::sink())?;
        } else if kind.is_dir() {
            create_folder(dest, name)?;
        } else {
            copy_entry(dest, name, size, &mut entry)?;
        }
    }
    // Read through the gzip trailer to verify its checksum. Only zero padding
    // may appear after the final tar entry.
    let mut tail = Vec::new();
    archive
        .into_inner()
        .take(1024 * 1024 + 1)
        .read_to_end(&mut tail)
        .map_err(invalid)?;
    if next_name.is_some() || tail.len() > 1024 * 1024 || tail.iter().any(|&b| b != 0) {
        return Err(invalid("invalid trailing data in tar"));
    }
    contents.finish()
}

fn new_file(dest: &Path, name: &str) -> Result<fs::File> {
    let path = dest.join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).ctx(|| format!("creating {}", parent.display()))?;
    }
    fs::File::create_new(&path).ctx(|| format!("writing {}", path.display()))
}

fn copy_entry(dest: &Path, name: &str, size: u64, reader: &mut dyn Read) -> Result<()> {
    let mut out = new_file(dest, name)?;
    copy_checked(name, size, reader, &mut out)
}

fn copy_checked(
    name: &str,
    size: u64,
    reader: &mut dyn Read,
    out: &mut impl std::io::Write,
) -> Result<()> {
    let written = std::io::copy(&mut reader.take(size), out).ctx(|| format!("writing {name}"))?;
    if written != size || reader.read(&mut [0]).map_err(invalid)? != 0 {
        return Err(invalid(format!("'{name}' differs from its declared size")));
    }
    Ok(())
}

/// Lists the files in a zip and checks it: no path escapes, no links, no game files, size limits,
/// no zip bombs, no duplicate names (Windows is case-insensitive), no encrypted entries.
pub fn list(zip_path: &Path) -> Result<Vec<Entry>> {
    list_zip(zip_path, Contents::default())
}

/// Validate a browser ZIP before accepting it into Downloads, without extracting it.
/// The interactive large-file decision still belongs to each staging attempt.
pub(crate) fn check_download_zip(path: &Path) -> Result<()> {
    match list_zip(path, Contents::staging(false)) {
        Ok(_) | Err(Error::LargeStage(_)) => Ok(()),
        Err(e) => Err(e),
    }
}

fn list_zip(zip_path: &Path, mut contents: Contents) -> Result<Vec<Entry>> {
    let meta = fs::metadata(zip_path).ctx(|| format!("reading {}", zip_path.display()))?;
    let limit = match contents.policy {
        Policy::Library => MAX_ARCHIVE_BYTES,
        Policy::Review | Policy::Approved => PackageFormat::Zip.download_limit(),
    };
    if meta.len() > limit {
        return Err(invalid(format!(
            "archive exceeds the {} MiB limit",
            limit >> 20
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
        let name = if e.is_dir() {
            raw.trim_end_matches('/')
        } else {
            &raw
        };
        contents.add(name, e.is_dir(), e.size(), e.compressed_size())?;
    }
    contents.finish()
}

/// Extracts a checked zip into `dest` (which must not exist yet). Every entry is re-checked while
/// writing, and the bytes written are capped at the declared size.
pub fn extract(zip_path: &Path, dest: &Path) -> Result<Vec<Entry>> {
    extract_zip(zip_path, dest, Contents::default())
}

fn extract_zip(zip_path: &Path, dest: &Path, contents: Contents) -> Result<Vec<Entry>> {
    let entries = list_zip(zip_path, contents)?;
    let file = fs::File::open(zip_path).ctx(|| format!("opening {}", zip_path.display()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| Error::UnsafeArchive(e.to_string()))?;
    fs::create_dir_all(dest).ctx(|| format!("creating {}", dest.display()))?;
    let wanted: std::collections::HashMap<_, _> =
        entries.iter().map(|e| (e.path.as_str(), e.size)).collect();
    for i in 0..zip.len() {
        let mut e = zip.by_index(i).map_err(invalid)?;
        let raw = e.name().map_err(invalid)?.replace('\\', "/");
        if e.is_dir() {
            let name = raw.trim_end_matches('/');
            check_relative(name).map_err(invalid)?;
            fs::create_dir_all(dest.join(name)).ctx(|| format!("creating {name}"))?;
            continue;
        }
        let Some(&size) = wanted.get(raw.as_str()) else {
            return Err(invalid(format!("unexpected entry '{raw}'")));
        };
        copy_entry(dest, &raw, size, &mut e)?;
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
        make_zip(&zp, &[("A/data", b"x"), ("a", b"y")]);
        assert!(list(&zp).is_err());
    }

    #[test]
    fn stage_only_accepts_known_single_files_and_empty_destinations() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("download");
        fs::write(&file, b"fixture").unwrap();
        for ext in ["dll", "asi", "luau", "EXE", "bat", "cmd", "msi"] {
            let name = format!("My Mod.{ext}");
            let out = t.path().join(ext);
            let entries = extract_package(&file, &out, &name).unwrap();
            assert_eq!(
                entries,
                [Entry {
                    path: name.clone(),
                    size: 7
                }]
            );
            assert_eq!(fs::read(out.join(&name)).unwrap(), b"fixture");
            assert!(extract_package(&file, &out, "other.dll").is_err());
        }
        for name in [
            "../x.dll",
            "x/y.dll",
            r"..\bad.bat",
            "NUL.exe",
            "game_scarlett_master.exe",
            "installer.ps1",
            "bad.tar.xz",
            "invalid.rar",
            "invalid.7z",
            "invalid.zip",
        ] {
            assert!(
                extract_package(&file, &t.path().join("bad"), name).is_err(),
                "{name}"
            );
        }
    }

    #[test]
    fn stage_zip_preserves_unmodified_manual_install_contents() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("download");
        make_zip(
            &file,
            &[
                ("setup.cmd", b"fixture"),
                ("pkg/mod.dll", b"mod"),
                ("pkg/readme.txt", b"readme"),
            ],
        );
        let dest = t.path().join("stage");
        let entries = extract_package(&file, &dest, "My Mod.ZIP").unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(fs::read(dest.join("setup.cmd")).unwrap(), b"fixture");
        assert_eq!(fs::read(dest.join("pkg/readme.txt")).unwrap(), b"readme");
    }

    #[test]
    fn seven_zip_checks_windows_and_unix_links_and_preserves_nested_files() {
        use sevenz_rust2::{ArchiveEntry, ArchiveWriter};
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("input");
        let create = |name: &str, attrs| {
            let mut writer = ArchiveWriter::create(&file).unwrap();
            let mut entry = ArchiveEntry::new_file(name);
            entry.has_windows_attributes = true;
            entry.windows_attributes = attrs;
            writer
                .push_archive_entry(entry, Some(&b"fixture"[..]))
                .unwrap();
            writer.finish().unwrap();
        };
        for (name, attrs) in [
            ("../outside", 0),
            ("windows", 0x400),
            ("posix", 0xa1ff0000),
            ("bad.rpf", 0),
        ] {
            create(name, attrs);
            assert!(
                extract_package(&file, &t.path().join("bad"), "test.7z").is_err(),
                "{name}"
            );
        }
        assert!(!t.path().join("outside").exists());
        create("Pack/file.dll", 0);
        let dest = t.path().join("ok");
        let entries = extract_package(&file, &dest, "test.7z").unwrap();
        assert_eq!(entries[0].path, "Pack/file.dll");
        assert_eq!(fs::read(dest.join("Pack/file.dll")).unwrap(), b"fixture");
    }

    #[test]
    fn rar_rejects_parent_paths_and_links_and_checks_payload_crc() {
        // Minimal RAR 4 stored records with a valid CRC, generated from test strings:
        // Pack\mod.asi = "fixture", ../mod.asi = "fixture", symlink bad -> other.
        let make = |record: &str| {
            hex::decode(format!(
                "526172211a0700cf907300000d00000000000000{record}04b07b00000700"
            ))
            .unwrap()
        };
        let mut good = make(
            "1e627400802c00070000000700000002ee40e5050000000014300c00200000005061636b5c6d6f642e61736966697874757265",
        );
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("input");
        fs::write(&file, &good).unwrap();
        let dest = t.path().join("stage");
        let entries = extract_package(&file, &dest, "test.rar").unwrap();
        assert_eq!(entries[0].path, "Pack/mod.asi");
        assert_eq!(fs::read(dest.join("Pack/mod.asi")).unwrap(), b"fixture");
        let end = good.len();
        good[end - 8] ^= 1;
        for bad in [
            make(
                "470c7400802a00070000000700000002ee40e5050000000014300a00200000002e2e2f6d6f642e61736966697874757265",
            ),
            make(
                "7be07400802300050000000500000003203558d90000000014300300ffa100006261646f7468657204b07b00000700",
            ),
            good,
        ] {
            fs::write(&file, bad).unwrap();
            let out = tempfile::tempdir_in(t.path()).unwrap();
            assert!(extract_package(&file, out.path(), "test.rar").is_err());
            assert!(!t.path().join("mod.asi").exists());
        }
    }

    fn tar_fixture(name: &str, kind: tar::EntryType, data: &[u8]) -> Vec<u8> {
        let mut writer = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(kind);
        header.set_size(data.len() as u64);
        header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
        header.set_cksum();
        writer.append(&header, data).unwrap();
        writer.into_inner().unwrap()
    }

    fn gzip(data: &[u8]) -> Vec<u8> {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn tar_variants_check_paths_links_ratios_and_gzip_checksum() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("input");
        let make = |name, kind| tar_fixture(name, kind, b"fixture");
        let tar = make("./Pack/setup.bat", tar::EntryType::Regular);
        for ext in ["tar", "tar.gz", "tgz"] {
            fs::write(
                &file,
                if ext == "tar" {
                    tar.clone()
                } else {
                    gzip(&tar)
                },
            )
            .unwrap();
            let dest = t.path().join(ext);
            let entries = extract_package(&file, &dest, &format!("mod.{ext}")).unwrap();
            assert_eq!(entries[0].path, "Pack/setup.bat");
            assert_eq!(fs::read(dest.join("Pack/setup.bat")).unwrap(), b"fixture");
        }
        for (name, kind) in [
            ("../escape", tar::EntryType::Regular),
            ("bad", tar::EntryType::Symlink),
            ("bad", tar::EntryType::Link),
        ] {
            fs::write(&file, make(name, kind)).unwrap();
            assert!(extract_package(&file, &t.path().join("bad"), "test.tar").is_err());
        }
        assert!(!t.path().join("escape").exists());
        let mut corrupt = gzip(&tar);
        corrupt.pop();
        fs::write(&file, corrupt).unwrap();
        assert!(extract_package(&file, &t.path().join("crc"), "test.tgz").is_err());
        fs::write(
            &file,
            gzip(&tar_fixture(
                "big",
                tar::EntryType::Regular,
                &vec![0; 2 << 20],
            )),
        )
        .unwrap();
        assert!(extract_package(&file, &t.path().join("ratio"), "test.tgz").is_err());
    }

    #[test]
    fn approval_is_per_attempt_and_accounts_for_the_whole_archive() {
        // Real Car Logos v1.6 stores its 276.4 MiB asset without compression.
        let name = "Vrais-Logos-Voitures-1.6/logos.pak";
        let size = 289_837_127;
        for approved in [false, true, false] {
            let mut stage = Contents::staging(approved);
            stage
                .add("setup.exe", false, MAX_FILE_BYTES + 1, 64 << 20)
                .unwrap();
            stage.add(name, false, size, 128 << 20).unwrap();
            stage
                .add("data/part.bin", false, MAX_FILE_BYTES, 64 << 20)
                .unwrap();
            stage.add("readme.txt", false, 37, 37).unwrap();
            if approved {
                assert_eq!(stage.finish().unwrap().len(), 4);
            } else {
                let Error::LargeStage(review) = stage.finish().unwrap_err() else {
                    panic!("missing review")
                };
                assert_eq!(
                    review,
                    StageReview {
                        largest_path: name.into(),
                        largest_bytes: size,
                        total_bytes: size + 2 * MAX_FILE_BYTES + 38,
                        large_count: 2
                    }
                );
            }
        }
        let mut boundary = Contents::staging(false);
        boundary
            .add("exact.pak", false, MAX_FILE_BYTES, MAX_FILE_BYTES)
            .unwrap();
        assert_eq!(boundary.finish().unwrap().len(), 1);
        assert!(Contents::default().add(name, false, size, size).is_err());
    }

    #[test]
    fn approval_never_overrides_the_safety_checks() {
        for approved in [false, true] {
            let mut stage = Contents::staging(approved);
            stage
                .add("full.pak", false, MAX_EXTRACTED_BYTES, 64 << 20)
                .unwrap();
            assert!(matches!(
                stage.add("extra.txt", false, 1, 1),
                Err(Error::UnsafeArchive(_))
            ));
            for (name, size, packed) in [
                ("too-big.pak", MAX_EXTRACTED_BYTES + 1, 64 << 20),
                ("bomb.pak", 300 << 20, 4096),
                ("../outside.pak", 300 << 20, 64 << 20),
                ("update.rpf", 300 << 20, 64 << 20),
            ] {
                assert!(matches!(
                    Contents::staging(approved).add(name, false, size, packed),
                    Err(Error::UnsafeArchive(_))
                ));
            }
        }
    }

    #[test]
    fn large_zip_headers_prompt_only_after_validation_and_approval_still_checks_written_size() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("data.zip");
        let stage = t.path().join("stage");
        let size = MAX_FILE_BYTES + 1;
        // Give a small stored entry a large declared length to test header
        // checks separately from the streaming decoder's size checks.
        let large_zip = |last: &str| {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            zip.start_file("data.pak", opts).unwrap();
            zip.write_all(&vec![0; 2 << 20]).unwrap();
            zip.start_file(last, opts).unwrap();
            zip.write_all(b"ok").unwrap();
            let mut bytes = zip.finish().unwrap().into_inner();
            let central = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
            for offset in [22, central + 24] {
                bytes[offset..offset + 4].copy_from_slice(&(size as u32).to_le_bytes());
            }
            fs::write(&file, bytes).unwrap();
        };
        large_zip("../outside");
        assert!(matches!(
            extract_package(&file, &stage, "data.zip"),
            Err(Error::UnsafeArchive(_))
        ));
        large_zip("readme.txt");
        assert!(matches!(list(&file), Err(Error::UnsafeArchive(_))));
        let Error::LargeStage(review) = extract_package(&file, &stage, "data.zip").unwrap_err()
        else {
            panic!("missing review");
        };
        assert_eq!(review.largest_path, "data.pak");
        assert_eq!(review.total_bytes, size + 2);
        assert_eq!(stage.read_dir().unwrap().count(), 0);
        assert!(matches!(
            extract_package_checked(&file, &stage, "data.zip", true),
            Err(Error::UnsafeArchive(_))
        ));
        assert!(!t.path().join("outside").exists());
    }

    #[test]
    fn tar_drains_large_entries_and_validates_later_headers_before_review() {
        let dest = tempfile::tempdir().unwrap();
        let size = MAX_FILE_BYTES + 1;
        let mut header = tar::Header::new_gnu();
        header.set_path("bundle/data.bin").unwrap();
        header.set_entry_type(tar::EntryType::Regular);
        header.set_size(size);
        header.set_cksum();
        // Stream zeroes for a large member without a large fixture or disk write.
        let attempt = |last: &str| {
            let stream = header
                .as_bytes()
                .as_slice()
                .chain(std::io::repeat(0).take(size.next_multiple_of(512)))
                .chain(std::io::Cursor::new(tar_fixture(
                    last,
                    tar::EntryType::Regular,
                    b"ok",
                )));
            tar_entries(stream, dest.path(), size + 3072, Contents::staging(false))
        };
        assert!(matches!(
            attempt("../outside"),
            Err(Error::UnsafeArchive(_))
        ));
        let Error::LargeStage(review) = attempt("later.txt").unwrap_err() else {
            panic!("missing tar review");
        };
        assert_eq!(review.total_bytes, size + 2);
        assert_eq!(review.largest_path, "bundle/data.bin");
        assert_eq!(dest.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn direct_downloads_need_approval_before_copying_and_retain_the_download_limit() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("setup.exe");
        let dest = t.path().join("stage");
        let handle = fs::File::create(&file).unwrap();
        handle.set_len(MAX_FILE_BYTES + 1).unwrap();
        assert!(matches!(
            extract_package(&file, &dest, "setup.exe"),
            Err(Error::LargeStage(_))
        ));
        assert!(!dest.join("setup.exe").exists());
        assert!(matches!(
            list_any(&file, "setup.exe"),
            Err(Error::UnsafeArchive(_))
        ));
        handle.set_len(MAX_ARCHIVE_BYTES + 1).unwrap();
        assert!(matches!(
            extract_package_checked(&file, &dest, "setup.exe", true),
            Err(Error::UnsafeArchive(_))
        ));
        assert!(!dest.join("setup.exe").exists());
    }

    #[test]
    fn all_formats_apply_the_same_entry_and_total_limits() {
        let mut contents = Contents::default();
        assert!(
            contents
                .add("big", false, MAX_FILE_BYTES + 1, MAX_FILE_BYTES)
                .is_err()
        );
        assert!(contents.add("deflated", false, 2 << 20, 1024).is_err());
        for i in 0..4 {
            contents
                .add(&format!("{i}.dll"), false, MAX_FILE_BYTES, MAX_FILE_BYTES)
                .unwrap();
        }
        assert!(
            contents
                .add("over", false, MAX_FILE_BYTES, MAX_FILE_BYTES)
                .is_err()
        );
        let mut many = Contents::default();
        for i in 0..MAX_ENTRIES {
            many.add(&i.to_string(), false, 0, 0).unwrap();
        }
        assert!(many.add("over", false, 0, 0).is_err());
    }
}
