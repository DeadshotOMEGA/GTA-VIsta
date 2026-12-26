//! The VISE 0.9.x one-click installer records assets its CLI cannot verify.
//! Check those files too, without treating a local manifest as a trust root.
use super::*;
use crate::crypto::sha256_file;

#[derive(Deserialize)]
struct Installer {
    schema: String,
    file_hashes: BTreeMap<String, String>,
    installed_files: Vec<String>,
}

#[derive(Deserialize)]
pub(super) struct Coverage {
    source: Option<String>,
    checked: usize,
}

#[derive(Default)]
pub(super) struct Audit {
    pub summary: Option<Finding>,
    pub excluded_assets: usize,
    pub fishing: bool,
}

fn recorded_path(root: &Path, rel: &str) -> std::path::PathBuf {
    let path = root.join(rel);
    if fs::symlink_metadata(&path).is_ok() {
        return path;
    }
    if rel.eq_ignore_ascii_case("xinput1_4.dll") {
        return root.join("xinput1_4.dll.off");
    }
    if let Some((dir, name)) = rel.split_once('/')
        && matches!(dir, "plugins" | "scripts")
        && !name.contains('/')
    {
        for alternative in [format!("{dir}/.disabled/{name}"), format!("{rel}.off")] {
            let candidate = root.join(alternative);
            if plain(&candidate, false) {
                return candidate;
            }
        }
    }
    path
}

fn has_fishing_watch(root: &Path) -> bool {
    let data: Option<serde_json::Value> = bounded(&root.join("profiles/1.0.2.1.json"), 1 << 20)
        .and_then(|v| serde_json::from_slice(&v).ok());
    data.and_then(|v| {
        Some(
            v.pointer("/hooks/native_watch")?
                .as_array()?
                .iter()
                .any(|entry| {
                    matches!(
                        entry["name"].as_str(),
                        Some("STATS::_STAT_FISH_CAUGHT" | "STATS::_STAT_FISH_WEIGHED")
                    )
                }),
        )
    })
    .unwrap_or(false)
}

pub(super) fn inspect(root: &Path, coverage: Option<&Coverage>) -> Audit {
    let name = ".vise-install-manifest.json";
    let path = root.join(name);
    if !path.exists() {
        return Audit::default();
    }
    let mut check = Finding {
        id: "manifest.check:vista".into(),
        category: "integrity".into(),
        severity: "review".into(),
        title: "Installer file verification".into(),
        detail: "The local installer record could not be checked completely.".into(),
        action: "Review the installer record and modified files before making changes.".into(),
        component: Some("vise".into()),
        count: 1,
        ..Default::default()
    };
    let manifest =
        bounded(&path, 4 << 20).and_then(|v| serde_json::from_slice::<Installer>(&v).ok());
    let Some(m) = manifest.filter(|m| {
        m.schema == "vise.installer_manifest.v1"
            && !m.file_hashes.is_empty()
            && m.file_hashes.len() <= 8192
            && m.installed_files.len() == m.file_hashes.len()
            && m.installed_files
                .iter()
                .all(|p| m.file_hashes.contains_key(p))
            && m.installed_files
                .iter()
                .map(|p| p.to_lowercase())
                .collect::<BTreeSet<_>>()
                .len()
                == m.file_hashes.len()
    }) else {
        return Audit {
            summary: Some(check),
            ..Default::default()
        };
    };
    let total = m.file_hashes.len();
    let mut matches = 0;
    let mut assets = 0;
    let mut fishing = false;
    let mut budget = 512_u64 << 20;
    let mut incomplete = false;
    for (rel, digest) in m.file_hashes {
        let state = if rel.is_empty()
            || check_relative(&rel).is_err()
            || digest.len() != 64
            || !digest.bytes().all(|c| c.is_ascii_hexdigit())
        {
            incomplete = true;
            "Invalid record"
        } else {
            let file = recorded_path(root, &rel);
            if !plain(&file, false) {
                incomplete = true;
                "Missing or inaccessible"
            } else if let Some(next) = fs::metadata(&file)
                .ok()
                .and_then(|m| budget.checked_sub(m.len()))
            {
                budget = next;
                match sha256_file(&file) {
                    Ok(sum) if sum.eq_ignore_ascii_case(&digest) => {
                        matches += 1;
                        if rel.starts_with("plugins/Kerosene/") {
                            assets += 1;
                        }
                        continue;
                    }
                    Ok(_) => {
                        if rel == "profiles/1.0.2.1.json" {
                            fishing = has_fishing_watch(root);
                        }
                        "Changed"
                    }
                    Err(_) => {
                        incomplete = true;
                        "Unreadable"
                    }
                }
            } else {
                incomplete = true;
                "Size limit or inaccessible"
            }
        };
        if check.evidence.len() < 12 {
            let label = if state == "Invalid record" {
                "invalid path or digest"
            } else {
                &rel
            };
            check.evidence.push(format!(
                "{state} · {}",
                label.chars().take(180).collect::<String>()
            ));
        }
    }
    check.detail = format!(
        "{matches} of {total} files match the installer’s SHA-256 records, including {assets} Kerosene assets."
    );
    if matches == total {
        check.severity = "ok".into();
        check.action =
            "The files match the local record. This check cannot establish their origin.".into();
    }
    let excluded = coverage.is_some_and(|c| {
        c.source.as_deref() == Some(name) && c.checked.checked_add(assets) == Some(total)
    });
    Audit {
        summary: Some(check),
        excluded_assets: if !incomplete && excluded { assets } else { 0 },
        fishing,
    }
}
