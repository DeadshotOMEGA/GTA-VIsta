//! Display hints for a staged package. Inspect relative paths and static metadata only.
//! Nothing discovered here is a trusted installation or execution target.
use std::{collections::BTreeMap, fs, path::Path};

use serde::Serialize;

use super::{archive, check_relative, linked, plain};

#[derive(Clone, Debug, Default, Serialize)]
pub struct StageInspection {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub override_method: Option<String>,
    pub project_default: bool,
    pub installers: Vec<String>,
    pub payloads: Vec<String>,
    /// Static loader contracts from PE tables, keyed by original relative path.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub interfaces: BTreeMap<String, Vec<&'static str>>,
    pub preferred: Option<String>,
    pub incomplete: bool,
    /// Common archive wrapper containing the files to copy.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub content_root: String,
}

const MAX_DEPTH: usize = 16;
const MAX_PATHS: usize = 256;

/// Skip common dependency trees that contain runtime DLLs and tool scripts.
pub(crate) fn support_directory(name: &str) -> bool {
    matches!(
        name,
        "__macosx"
            | ".git"
            | "node_modules"
            | ".venv"
            | "site-packages"
            | "__pycache__"
            | "vendor"
            | "runtime"
            | "sdk"
            | "examples"
            | ".disabled"
    ) || name
        .trim_start_matches('_')
        .strip_prefix("python")
        .is_some_and(|s| {
            s.is_empty() || s.starts_with(['-', '_']) || s.starts_with(|c: char| c.is_ascii_digit())
        })
}

fn runtime(stem: &str) -> bool {
    let name = stem.trim_end_matches('w');
    matches!(
        stem,
        "node"
            | "dotnet"
            | "update"
            | "updater"
            | "crashreporter"
            | "helper"
            | "unins"
            | "repair"
            | "cleanup"
            | "7z"
            | "7za"
            | "7zr"
            | "pip"
            | "powershell"
            | "pwsh"
            | "cmd"
    ) || name
        .strip_prefix("python")
        .is_some_and(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.'))
        || ["vcruntime", "msvcp", "vc_redist.", "api-ms-win-"]
            .iter()
            .any(|prefix| stem.starts_with(prefix))
}

fn named_installer(stem: &str) -> bool {
    // Require an action word, not a prefix such as installtoken.py.
    stem.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|part| matches!(part, "install" | "installer" | "setup"))
        || stem.ends_with("installer")
        || stem.ends_with("setup")
}

/// Both French spellings end with "installer". Exclude the action word
/// before ranking installers, while preserving the original staged file.
pub(super) fn french_uninstaller(lower_name: &str) -> bool {
    lower_name.split([' ', '-', '_', '.']).any(|word| {
        matches!(
            word,
            "desinstaller" | "désinstaller" | "de\u{301}sinstaller"
        )
    })
}

fn candidate(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    if stem.is_empty()
        || runtime(stem)
        || [
            "uninstall",
            "unins0",
            "unsetup",
            "remove",
            "rollback",
            "restore",
        ]
        .iter()
        .any(|s| stem.contains(s))
    {
        return false;
    }
    matches!(ext, "bat" | "cmd" | "ps1" | "exe" | "msi" | "msix")
        || (matches!(ext, "py" | "vbs" | "js") && named_installer(stem))
}

impl StageInspection {
    fn record(&mut self, relative: String, name: &str, path: &Path) {
        if french_uninstaller(name) {
            return;
        }
        let Some((stem, ext)) = name.rsplit_once('.') else {
            return;
        };
        let list = if candidate(name) {
            &mut self.installers
        } else if matches!(ext, "dll" | "asi" | "luau") && !runtime(stem) {
            &mut self.payloads
        } else {
            return;
        };
        if list.len() < MAX_PATHS {
            if matches!(ext, "dll" | "asi") {
                let interfaces = crate::frameworks::staged_interfaces(path);
                if !interfaces.is_empty() {
                    self.interfaces.insert(relative.clone(), interfaces);
                }
            }
            list.push(relative);
        } else {
            self.incomplete = true;
        }
    }

    fn visit(&mut self, dir: &Path, prefix: &str, depth: usize, budget: &mut usize) {
        if depth > MAX_DEPTH || !plain(dir, true) {
            self.incomplete = true;
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            self.incomplete = true;
            return;
        };
        for entry in entries {
            if *budget == 0 {
                self.incomplete = true;
                return;
            }
            *budget -= 1;
            let Ok(entry) = entry else {
                self.incomplete = true;
                continue;
            };
            let (Ok(name), Ok(metadata)) = (entry.file_name().into_string(), entry.metadata())
            else {
                self.incomplete = true;
                continue;
            };
            let relative = format!("{prefix}{name}");
            if linked(&metadata) || relative.len() > 4096 || check_relative(&name).is_err() {
                self.incomplete = true;
                continue;
            }
            let name = name.to_lowercase();
            if metadata.is_dir() && !support_directory(&name) {
                self.visit(&entry.path(), &format!("{relative}/"), depth + 1, budget);
            } else if metadata.is_file() {
                self.record(relative, &name, &entry.path());
            }
        }
    }
}

/// Prefer a single clearly named entry point at the shallowest depth. A launcher
/// alongside a plugin is not proof that the launcher installs the plugin.
fn rank(path: &str) -> Option<usize> {
    let stem = Path::new(path).file_stem()?.to_str()?.to_ascii_lowercase();
    named_installer(&stem).then(|| path.matches('/').count())
}

/// Peel a wrapper only when opening it cannot hide a sibling package file.
fn content_root(root: &Path) -> String {
    let mut path = root.to_owned();
    let mut wrapper = Vec::new();
    for _ in 0..MAX_DEPTH {
        let Ok(entries) = fs::read_dir(&path) else {
            break;
        };
        let mut only = None;
        let mut clean = true;
        for (index, entry) in entries.enumerate() {
            let Some((name, entry)) = entry.ok().and_then(|entry| {
                entry
                    .file_name()
                    .into_string()
                    .ok()
                    .map(|name| (name, entry))
            }) else {
                clean = false;
                break;
            };
            if index >= MAX_PATHS || check_relative(&name).is_err() {
                clean = false;
                break;
            }
            let lower = name.to_ascii_lowercase();
            let (stem, ext) = lower.rsplit_once('.').unwrap_or((lower.as_str(), ""));
            let documentation = matches!(stem, "readme" | "license" | "changelog")
                && matches!(ext, "" | "md" | "txt" | "rst");
            if lower == "__macosx"
                || ((lower == ".ds_store" || documentation) && plain(&entry.path(), false))
            {
                continue;
            }
            if only.is_some()
                || ["mods", "plugins", "scripts", "shvi"].contains(&lower.as_str())
                || !plain(&entry.path(), true)
            {
                clean = false;
                break;
            }
            only = Some((name, entry.path()));
        }
        let Some((name, dir)) = only.filter(|_| clean) else {
            break;
        };
        wrapper.push(name);
        path = dir;
    }
    wrapper.join("/")
}

pub(super) fn scan(root: &Path) -> StageInspection {
    let mut result = StageInspection::default();
    let mut remaining = archive::MAX_ENTRIES;
    result.visit(root, "", 0, &mut remaining);
    if !result.incomplete && (!result.payloads.is_empty() || !result.installers.is_empty()) {
        result.content_root = content_root(root);
    }
    result.payloads.sort();
    result
        .installers
        .sort_by_cached_key(|p| (rank(p).unwrap_or(usize::MAX), p.to_ascii_lowercase()));
    if !result.incomplete
        && let Some(first) = result.installers.first()
        && let Some(best) = rank(first)
        && result
            .installers
            .get(1)
            .is_none_or(|second| rank(second) != Some(best))
    {
        result.preferred = Some(first.clone());
    }
    result
}
