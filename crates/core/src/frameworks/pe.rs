//! Only inspect loader contracts. Never map a library into the process, execute
//! initialization functions, or treat arbitrary strings in a binary as imports.
use std::fs::File;
use std::path::Path;

use object::{
    LittleEndian as LE,
    read::{ReadCache, pe::PeFile64},
};

#[derive(Debug, Default)]
pub(super) struct Metadata {
    pub imports: Vec<String>,
    pub exports: Vec<&'static str>,
}

impl Metadata {
    fn import(&mut self, bytes: &[u8]) {
        if bytes.len() <= 128
            && bytes
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(b))
            && let Ok(name) = std::str::from_utf8(bytes)
        {
            self.imports.push(name.to_ascii_lowercase());
        }
    }

    pub fn exports(&self, symbol: &str) -> bool {
        self.exports.contains(&symbol)
    }
}

pub(super) fn inspect(path: &Path) -> Option<Metadata> {
    let f = File::open(path).ok()?;
    if f.metadata().ok()?.len() > 256 * 1024 * 1024 {
        return None;
    }
    // Read only the PE headings and sections containing the tables. Some mods
    // include hundreds of MB of resources in the same DLL.
    let cache = ReadCache::new(f);
    let file = PeFile64::parse(&cache).ok()?;
    let mut result = Metadata::default();
    if let Some(table) = file.import_table().ok()? {
        for entry in table.descriptors().ok()?.take(512) {
            result.import(table.name(entry.ok()?.name.get(LE)).ok()?);
        }
    }
    if let Some(table) = file.export_table().ok()? {
        for (pointer, _) in table.name_iter().take(4096) {
            let name = table.name_from_pointer(pointer).ok()?;
            for symbol in [
                "vise_plugin_init",
                "shvi_plugin_load",
                "kerosene_addon_info",
                "kerosene_addon_init",
                "getHookVersion",
                "scriptRegister",
                "vise_compat_vicehook_init",
            ] {
                if name == symbol.as_bytes() {
                    result.exports.push(symbol);
                }
            }
        }
    }
    Some(result)
}
