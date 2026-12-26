//! Only the two reviewed v1 JSON formats cross this boundary. Tool hints are
//! evidence, never commands. Do not persist raw reports, paths or source code.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::Deserialize;

use super::{Doctor, Finding, ScriptCheck, plain};
use crate::paths::check_relative;
use crate::{Error, Result};

mod health;
mod integrity;
mod scripts;

#[cfg(test)]
mod tests;

pub(super) use health::doctor;
pub(super) use scripts::validate;

const GAME_BUILD: &str = "1.0.2.1";

fn invalid() -> Error {
    Error::Invalid("Unexpected VISE diagnostic report. Check the tools and try again.".into())
}

// Exact inventory comparisons also accept Python's normal Windows path
// representation when the caller supplied an extended-length path.
fn normalized(path: &str) -> String {
    path.trim_start_matches(r"\\?\")
        .replace('\\', "/")
        .to_lowercase()
}

fn relative(root: &Path, label: &str) -> Option<String> {
    let label = label.trim_start_matches(r"\\?\").replace('\\', "/");
    let root = root
        .to_str()?
        .trim_start_matches(r"\\?\")
        .replace('\\', "/");
    let root = root.trim_end_matches('/');
    let rel = if label
        .get(..root.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(root))
    {
        label[root.len()..].strip_prefix('/')?
    } else {
        &label
    };
    check_relative(rel).ok()?;
    (!rel.is_empty()).then(|| rel.to_owned())
}

fn bounded(path: &Path, limit: u64) -> Option<Vec<u8>> {
    if !plain(path, false) || fs::metadata(path).ok()?.len() > limit {
        return None;
    }
    fs::read(path).ok().filter(|v| v.len() as u64 <= limit)
}

fn note(root: &Path, text: &str) -> String {
    let mut text = text.to_owned();
    if let Some(prefix) = root.to_str().filter(|s| !s.is_empty()) {
        let prefix = prefix.trim_start_matches(r"\\?\");
        text = text
            .replace(prefix, "{exe}")
            .replace(&prefix.replace('\\', "/"), "{exe}");
    }
    // A legacy launcher, an untrusted mod or a malformed setting can point
    // outside the runner. Omit that detail rather than store a personal path.
    if [":\\", ":/", r"\\", "/Users/", "/home/"]
        .iter()
        .any(|s| text.contains(s))
    {
        return "The tool reported an external path. Check the selected runner and folder settings.".into();
    }
    text.chars().filter(|c| !c.is_control()).take(460).collect()
}

#[derive(Deserialize)]
struct Summary {
    warnings: usize,
    errors: usize,
}

impl Summary {
    fn matches(&self, warnings: usize, errors: usize, exit: i32) -> bool {
        self.warnings == warnings && self.errors == errors && exit == i32::from(errors != 0)
    }
}
