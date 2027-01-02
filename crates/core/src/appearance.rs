//! Local display overrides. A catalog key stays the same through renames and
//! new releases. Neither the catalog nor any installation is written here.
//!
//! One .card per key: a small JSON line, then optional raw JPEG bytes. This
//! lets us list names without loading all the images and atomically replace
//! or reset both fields together without leaving old images behind.

use crate::{
    Error, Result, crypto::sha256_bytes, error::IoContext, frameworks::plain, paths::DataDirs,
};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

const JPEG: &str = "data:image/jpeg;base64,";
const MAX_IMAGE: usize = 1024 * 1024;
const MAX_HEADER: u64 = 4096;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Appearance {
    pub name: Option<String>,
    pub image_revision: Option<String>,
}

/// Omit a field to preserve it, or send an empty string to restore its default.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    pub name: Option<String>,
    pub image: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Card {
    key: String,
    #[serde(flatten)]
    appearance: Appearance,
}

fn folder(dirs: &DataDirs) -> Result<PathBuf> {
    let folder = dirs.home.join("appearance");
    // Check the first existing ancestor before creating any missing directories.
    for p in folder.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        if matches!(p.symlink_metadata(), Err(e) if e.kind() == ErrorKind::NotFound) {
            continue;
        }
        if !plain(p, true) {
            return Err(Error::Other(
                "The appearance folder cannot use a link or junction.".into(),
            ));
        }
        break;
    }
    Ok(folder)
}

fn filename(key: &str) -> Result<String> {
    if key.len() > 512
        || key.split('/').count() > 2
        || key.split('/').any(|part| {
            matches!(part, "" | "." | "..")
                || !part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        })
    {
        return Err(Error::Invalid("Invalid catalog key.".into()));
    }
    Ok(format!("{}.card", sha256_bytes(key.as_bytes())))
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().count() <= 100
        && !name.chars().any(|c| c.is_control() || matches!(c,
            '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

fn read(path: &Path) -> Result<Option<(Card, BufReader<File>)>> {
    if matches!(path.symlink_metadata(), Err(e) if e.kind() == ErrorKind::NotFound) {
        return Ok(None);
    }
    if !plain(path, false) {
        return Err(Error::Other(
            "Expected a regular mod appearance file.".into(),
        ));
    }
    let mut reader = BufReader::with_capacity(
        1024,
        File::open(path).ctx(|| "opening mod appearance".into())?,
    );
    let mut line = Vec::new();
    (&mut reader)
        .take(MAX_HEADER)
        .read_until(b'\n', &mut line)
        .ctx(|| "reading mod appearance".into())?;
    let card: Card = serde_json::from_slice(&line).ctx(|| "mod appearance".into())?;
    if !line.ends_with(b"\n")
        || path.file_name().and_then(|n| n.to_str()) != Some(&filename(&card.key)?)
        || card
            .appearance
            .name
            .as_ref()
            .is_some_and(|s| !valid_name(s))
        || card
            .appearance
            .image_revision
            .as_ref()
            .is_some_and(|s| s.len() != 64 || !s.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return Err(Error::Invalid("Damaged mod appearance.".into()));
    }
    Ok(Some((card, reader)))
}

/// A damaged card never hides another mod's name or artwork.
pub fn list(dirs: &DataDirs) -> Result<BTreeMap<String, Appearance>> {
    let mut records = BTreeMap::new();
    let entries = match fs::read_dir(folder(dirs)?) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(records),
        result => result.ctx(|| "listing mod appearances".into())?,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "card")
            && let Ok(Some((card, _))) = read(&path)
        {
            records.insert(card.key, card.appearance);
        }
    }
    Ok(records)
}

// Accept the current 16:9 crop and covers saved by earlier versions. Check the
// frame dimensions in the JPEG header, never by scanning for marker bytes
// inside a metadata segment. Pixel decoding stays in the WebView.
fn card_jpeg(bytes: &[u8]) -> bool {
    if bytes.len() > MAX_IMAGE || !bytes.ends_with(&[0xff, 0xd9]) {
        return false;
    }
    let Some(mut remaining) = bytes.strip_prefix(&[0xff, 0xd8]) else {
        return false;
    };
    let mut frame = false;
    while let [0xff, marker, hi, lo, ..] = remaining {
        let length = u16::from_be_bytes([*hi, *lo]) as usize;
        let Some(body) = remaining.get(4..2 + length) else {
            return false;
        };
        remaining = &remaining[2 + length..];
        match marker {
            0xc0 | 0xc2 if !frame && body.len() == 15 => {
                let height = u16::from_be_bytes([body[1], body[2]]);
                let width = u16::from_be_bytes([body[3], body[4]]);
                frame = body[0] == 8
                    && matches!((width, height), (1280, 720) | (1075, 500))
                    && body[5] == 3;
                if !frame {
                    return false;
                }
            }
            0xda => return frame && body.len() >= 6 && remaining.len() > 2,
            0xc4 | 0xdb | 0xdd | 0xe0..=0xef | 0xfe => {}
            _ => return false,
        }
    }
    false
}

fn decode(url: &str) -> Result<Vec<u8>> {
    let invalid = || Error::Invalid("Expected a 1280 × 720 or 1075 × 500 JPEG up to 1 MiB.".into());
    let data = url
        .strip_prefix(JPEG)
        .filter(|s| s.len() <= MAX_IMAGE.div_ceil(3) * 4)
        .ok_or_else(invalid)?;
    let bytes = B64.decode(data).map_err(|_| invalid())?;
    if !card_jpeg(&bytes) {
        return Err(invalid());
    }
    Ok(bytes)
}

fn load_image(card: &Card, reader: BufReader<File>) -> Result<Option<Vec<u8>>> {
    let Some(revision) = &card.appearance.image_revision else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    reader
        .take(MAX_IMAGE as u64 + 1)
        .read_to_end(&mut bytes)
        .ctx(|| "reading mod artwork".into())?;
    if !card_jpeg(&bytes) || &sha256_bytes(&bytes) != revision {
        return Err(Error::Invalid("Damaged mod artwork.".into()));
    }
    Ok(Some(bytes))
}

pub fn image(dirs: &DataDirs, key: &str) -> Result<Option<String>> {
    let Some((card, reader)) = read(&folder(dirs)?.join(filename(key)?))? else {
        return Ok(None);
    };
    Ok(load_image(&card, reader)?.map(|bytes| format!("{JPEG}{}", B64.encode(bytes))))
}

/// Serialize read/modify/write calls through the application's session lock.
pub fn save(dirs: &DataDirs, key: &str, patch: Patch) -> Result<Appearance> {
    if patch.name.is_none() && patch.image.is_none() {
        return Err(Error::Invalid("Choose a display name or an image.".into()));
    }
    let folder = folder(dirs)?;
    let path = folder.join(filename(key)?);
    let (mut appearance, mut bytes) = match read(&path) {
        Ok(Some((card, reader))) => {
            let bytes = if patch.image.is_none() {
                load_image(&card, reader)?
            } else {
                None
            };
            (card.appearance, bytes)
        }
        // A new edit can repair a damaged header, never an I/O or link error.
        Ok(None) | Err(Error::Json { .. } | Error::Invalid(_)) => (Appearance::default(), None),
        Err(e) => return Err(e),
    };
    if let Some(name) = patch.name {
        appearance.name = if name.is_empty() {
            None
        } else if valid_name(name.trim()) {
            Some(name.trim().into())
        } else {
            return Err(Error::Invalid(
                "Use a single-line name of 1 to 100 characters.".into(),
            ));
        };
    }
    if let Some(url) = patch.image {
        bytes = if url.is_empty() {
            None
        } else {
            Some(decode(&url)?)
        };
        appearance.image_revision = bytes.as_deref().map(sha256_bytes);
    }
    if appearance == Appearance::default() {
        match fs::remove_file(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            result => result.ctx(|| "resetting mod appearance".into())?,
        }
        return Ok(appearance);
    }
    fs::create_dir_all(&folder).ctx(|| "creating mod appearance folder".into())?;
    let mut tmp =
        tempfile::NamedTempFile::new_in(folder).ctx(|| "creating mod appearance".into())?;
    let card = Card {
        key: key.into(),
        appearance,
    };
    serde_json::to_writer(&mut tmp, &card).ctx(|| "encoding mod appearance".into())?;
    tmp.write_all(b"\n")
        .and_then(|_| tmp.write_all(bytes.as_deref().unwrap_or_default()))
        .and_then(|_| tmp.as_file().sync_all())
        .ctx(|| "writing mod appearance".into())?;
    tmp.persist(path)
        .map_err(|e| e.error)
        .ctx(|| "saving mod appearance".into())?;
    Ok(card.appearance)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "gh-robin00795-gta6-real-car-logos/gta6-real-car-logos";

    fn name(value: &str) -> Patch {
        Patch {
            name: Some(value.into()),
            image: None,
        }
    }

    fn art(value: &str) -> Patch {
        Patch {
            name: None,
            image: Some(value.into()),
        }
    }

    // JPEG marker fixture. The local store checks headers, not pixel data.
    fn jpeg(width: u16, height: u16, entropy: u8) -> String {
        let [hi, lo] = width.to_be_bytes();
        let [hh, hl] = height.to_be_bytes();
        let bytes = [
            0xff, 0xd8, 0xff, 0xe0, 0, 6, b'J', b'F', b'I', b'F', 0xff, 0xc0, 0, 17, 8, hh, hl, hi,
            lo, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1, 0xff, 0xda, 0, 12, 3, 1, 0, 2, 0x11, 3,
            0x11, 0, 63, 0, entropy, 0xff, 0xd9,
        ];
        format!("{JPEG}{}", B64.encode(bytes))
    }

    #[test]
    fn aliases_are_local_to_the_source_and_survive_reopening() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("profile");
        let dirs = DataDirs::new(&home);
        assert!(list(&dirs).unwrap().is_empty());
        assert_eq!(image(&dirs, KEY).unwrap(), None);
        assert!(!home.exists());
        save(&dirs, KEY, name("  Real Car Logos  ")).unwrap();
        let other = "gta6-real-car-logos";
        save(&dirs, other, name("Different source")).unwrap();
        let saved = list(&DataDirs::new(&home)).unwrap();
        assert_eq!(saved[KEY].name.as_deref(), Some("Real Car Logos"));
        assert_eq!(saved[other].name.as_deref(), Some("Different source"));
        assert_eq!(fs::read_dir(&home).unwrap().count(), 1);
        assert!(!dirs.config_file().exists());
        save(&dirs, KEY, name("")).unwrap();
        assert_eq!(list(&dirs).unwrap().keys().collect::<Vec<_>>(), vec![other]);
    }

    #[test]
    fn replacing_or_resetting_a_field_preserves_the_other() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path());
        let first = jpeg(1075, 500, 1);
        let second = jpeg(1280, 720, 2);
        let original = save(&dirs, KEY, art(&first)).unwrap();
        assert!(original.image_revision.is_some());
        let renamed = save(&dirs, KEY, name("Real Car Logos")).unwrap();
        assert_eq!(renamed.image_revision, original.image_revision);
        assert_eq!(image(&dirs, KEY).unwrap().unwrap(), first);
        let replaced = save(&dirs, KEY, art(&second)).unwrap();
        assert_ne!(replaced.image_revision, original.image_revision);
        assert_eq!(replaced.name, renamed.name);
        let summary = list(&dirs).unwrap();
        assert_eq!(summary[KEY], replaced);
        assert!(!serde_json::to_string(&summary).unwrap().contains(JPEG));
        save(&dirs, KEY, name("")).unwrap();
        assert_eq!(image(&dirs, KEY).unwrap().unwrap(), second);
        save(&dirs, KEY, name("Renamed")).unwrap();
        let cleared = save(&dirs, KEY, art("")).unwrap();
        assert_eq!(cleared.name.as_deref(), Some("Renamed"));
        assert_eq!(image(&dirs, KEY).unwrap(), None);
        save(&dirs, KEY, name("")).unwrap();
        assert_eq!(fs::read_dir(folder(&dirs).unwrap()).unwrap().count(), 0);
    }

    #[test]
    fn invalid_edits_do_not_replace_good_data() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path());
        let valid = save(&dirs, KEY, name(&"🚗".repeat(100))).unwrap();
        for value in ["   ", "a\nb", "a\u{202e}b", "a\u{2028}b", &"🚗".repeat(101)] {
            assert!(save(&dirs, KEY, name(value)).is_err());
        }
        for value in [
            "https://example.test/image.jpg",
            "data:image/svg+xml;base64,PHN2Zy8+",
            "data:image/jpeg;base64,/9j/wAAB/9k=",
            "data:image/jpeg;base64,/9j/4P//",
            &jpeg(1200, 500, 1),
            &jpeg(1280, 500, 1),
            &jpeg(1075, 720, 1),
            &format!("{JPEG}{}", B64.encode(vec![0; MAX_IMAGE + 1])),
        ] {
            let patch = Patch {
                image: Some(value.into()),
                ..name("Reject this too")
            };
            assert!(save(&dirs, KEY, patch).is_err());
        }
        assert_eq!(list(&dirs).unwrap()[KEY], valid);
    }

    #[test]
    fn bad_records_are_isolated_and_repairable() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path());
        let original = save(&dirs, KEY, art(&jpeg(1280, 720, 1))).unwrap();
        let dir = folder(&dirs).unwrap();
        let path = dir.join(filename(KEY).unwrap());
        fs::write(dir.join(filename("broken").unwrap()), b"{").unwrap();
        fs::copy(&path, dir.join(filename("wrong-key").unwrap())).unwrap();
        assert_eq!(
            list(&dirs).unwrap(),
            BTreeMap::from([(KEY.into(), original)])
        );
        let mut bytes = fs::read(&path).unwrap();
        let index = bytes.len() - 3;
        bytes[index] ^= 1;
        fs::write(&path, bytes).unwrap();
        assert!(image(&dirs, KEY).is_err());
        save(&dirs, KEY, art("")).unwrap();
        save(&dirs, "broken", name("Recovered")).unwrap();
        assert_eq!(
            list(&dirs).unwrap()["broken"].name.as_deref(),
            Some("Recovered")
        );
    }

    #[test]
    fn traversal_and_nonregular_paths_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path());
        for key in ["", "..", "../game", "/abs", "a/b/c", "C:\\file", "a/.."] {
            assert!(save(&dirs, key, name("Unsafe")).is_err());
            assert!(image(&dirs, key).is_err());
        }
        let dir = folder(&dirs).unwrap();
        fs::create_dir_all(dir.join(filename(KEY).unwrap())).unwrap();
        assert!(save(&dirs, KEY, name("Unsafe")).is_err());
        assert!(image(&dirs, KEY).is_err());
    }
}
