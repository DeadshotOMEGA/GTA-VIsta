//! Advisory rules for the Frameworks screen. The scanner never consumes rules
//! from project responses, third-party catalogs or an unsigned JSON file.
use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::catalog::{verified_index, verified_official_cache};
use crate::crypto::OFFICIAL_PUBLIC_KEY;
use crate::error::{Error, Result};
use crate::forge::Repo;
use crate::paths::DataDirs;
use crate::validate::is_id;

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FrameworkRules {
    pub revision: u32,
    pub frameworks: Vec<FrameworkRule>,
    pub mods: Vec<ModRule>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FrameworkRule {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub files: Vec<String>,
    pub requires: Vec<Need>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<Conflict>,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ModRule {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    pub files: Vec<String>,
    pub requires: Vec<Need>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<Conflict>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub builds: Vec<String>,
    pub sources: Vec<String>,
}

/// Entries in the requires list are cumulative. Any one provider in a group
/// can satisfy that group. An absent optional group never blocks a mod.
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Need {
    pub any_of: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<String>,
    #[serde(default)]
    pub optional: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Conflict {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub code: String,
}

fn source_page(url: &str) -> bool {
    let Some(repo) = Repo::parse(url) else {
        return false;
    };
    let root = repo.web();
    Repo::source_page(&root).is_some()
        && url.starts_with(&root)
        && url.len() <= 512
        && !url.contains(['?', '\\', '%'])
        && !url.contains(char::is_whitespace)
        && !url.contains(char::is_control)
        && !url.split('/').any(|part| matches!(part, "." | ".."))
}

fn basename(file: &str) -> bool {
    !file.is_empty()
        && file.len() <= 128
        && !file.starts_with('.')
        && file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_. -".contains(&b))
        && matches!(
            file.to_ascii_lowercase().rsplit_once('.'),
            Some((_, "asi" | "dll" | "luau"))
        )
}

impl FrameworkRules {
    /// Check references before accepting a reviewed set. Nothing here grants
    /// access to paths or describes an installation action.
    pub fn validate(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if self.revision == 0 || self.frameworks.is_empty() {
            problems.push("framework_rules needs a positive revision and frameworks".into());
        }
        let known: HashSet<_> = self.frameworks.iter().map(|f| &f.id).collect();
        let mut ids = HashSet::new();
        let mut mod_files = HashSet::new();
        for f in &self.frameworks {
            let mut chain = HashSet::new();
            let mut next = f.parent.as_ref();
            while let Some(id) = next {
                if !chain.insert(id) || !known.contains(id) {
                    problems.push(format!("{}: unknown parent or cycle at {id}", f.id));
                    break;
                }
                next = self
                    .frameworks
                    .iter()
                    .find(|p| p.id == *id)
                    .and_then(|p| p.parent.as_ref());
            }
        }
        for m in &self.mods {
            if m.project.is_none() && m.files.is_empty() {
                problems.push(format!("{}: needs a project or filename", m.id));
            }
            for file in &m.files {
                if !mod_files.insert(file.to_ascii_lowercase()) {
                    problems.push(format!("{}: duplicate mod filename {file}", m.id));
                }
            }
            for build in &m.builds {
                let parts: Vec<_> = build.split('.').collect();
                if parts.len() != 4 || parts.iter().any(|s| s.parse::<u32>().is_err()) {
                    problems.push(format!("{}: invalid game build {build}", m.id));
                }
            }
        }
        let components = self.frameworks.iter().map(|r| {
            (
                &r.id,
                &r.name,
                &r.project,
                &r.files,
                &r.requires,
                &r.conflicts,
                &r.sources,
            )
        });
        let mods = self.mods.iter().map(|r| {
            (
                &r.id,
                &r.name,
                &r.project,
                &r.files,
                &r.requires,
                &r.conflicts,
                &r.sources,
            )
        });
        for (id, name, project, files, requires, conflicts, sources) in components.chain(mods) {
            if !is_id(id)
                || !ids.insert(id)
                || name.trim().is_empty()
                || name.contains(char::is_control)
            {
                problems.push(format!("invalid or duplicate framework_rules entry {id}"));
            }
            if let Some(url) = project
                && Repo::source_page(url).is_none_or(|r| r.web() != *url)
            {
                problems.push(format!(
                    "{id}: expected a canonical GitHub or GTA Hub project"
                ));
            }
            if files.iter().any(|file| !basename(file)) {
                problems.push(format!("{id}: expected a DLL, ASI or Luau basename"));
            }
            if sources.is_empty() || sources.iter().any(|url| !source_page(url)) {
                problems.push(format!("{id}: cite a GitHub or GTA Hub project page"));
            }
            for need in requires {
                if need.any_of.is_empty()
                    || need
                        .any_of
                        .iter()
                        .any(|provider| provider == id || !known.contains(provider))
                    || need
                        .min
                        .as_ref()
                        .is_some_and(|v| semver::Version::parse(v).is_err())
                {
                    problems.push(format!("{id}: invalid provider or minimum version"));
                }
            }
            for issue in conflicts {
                if !known.contains(&issue.id)
                    || issue.code.is_empty()
                    || !issue
                        .code
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                    || issue
                        .version
                        .as_ref()
                        .is_some_and(|v| semver::Version::parse(v).is_err())
                {
                    problems.push(format!("{id}: invalid conflict"));
                }
            }
        }
        problems
    }
}

pub(crate) fn bundled() -> Result<FrameworkRules> {
    verified_index(
        include_bytes!("../data/frameworks/index.json"),
        include_str!("../data/frameworks/index.json.sig"),
        OFFICIAL_PUBLIC_KEY,
    )?
    .framework_rules
    .ok_or_else(|| Error::Invalid("No bundled framework rules".into()))
}

pub fn load(dirs: &DataDirs) -> Result<(FrameworkRules, String)> {
    let verified = verified_official_cache(dirs).and_then(|i| i.framework_rules);
    Ok(newest(bundled()?, verified))
}

fn newest(baseline: FrameworkRules, verified: Option<FrameworkRules>) -> (FrameworkRules, String) {
    if let Some(current) = verified.filter(|r| r.revision > baseline.revision) {
        (current, "official".into())
    } else {
        (baseline, "bundled".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{crypto, model::Index};
    use std::fs;

    #[test]
    fn signed_baseline_works_with_no_cache_or_mod_subscriptions() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(dir.path());
        let (rules, origin) = load(&dirs).unwrap();
        assert_eq!(origin, "bundled");
        assert!(!dirs.cache().exists());
        let index: Index =
            serde_json::from_str(include_str!("../data/frameworks/index.json")).unwrap();
        assert!(index.mods.is_empty());
        assert_eq!(index.builds, crate::catalog::default_builds());
        assert!(rules.frameworks.iter().any(|r| r.id == "vise-vicehook"));
        let get = |id| rules.mods.iter().find(|r| r.id == id).unwrap();
        assert_eq!(get("vanity").requires[0].any_of, ["vise"]);
        assert_eq!(get("too-much-baggage").requires[0].any_of, ["vicehook"]);
        assert_eq!(
            get("extendedshops").requires[0].min.as_deref(),
            Some("0.7.1")
        );
        let wardrobe = get("wardrobe-studio");
        assert_eq!(wardrobe.requires[0].any_of, ["vicehook", "vise"]);
        assert_eq!(wardrobe.conflicts[0].version.as_deref(), Some("0.9.0"));
        assert_eq!(get("homestead").requires[0].any_of, ["native"]);
    }

    #[test]
    fn only_a_newer_authenticated_revision_replaces_the_entire_baseline() {
        let baseline = bundled().unwrap();
        let mut index: Index =
            serde_json::from_str(include_str!("../data/frameworks/index.json")).unwrap();
        let newer = index.framework_rules.as_mut().unwrap();
        newer.revision = baseline.revision + 1;
        newer.mods.clear();
        let body = serde_json::to_string(&index).unwrap();
        let (secret, public) = crypto::generate_keypair();
        let signature = crypto::sign(&secret, body.as_bytes()).unwrap();
        let updated = verified_index(body.as_bytes(), &signature, &public)
            .unwrap()
            .framework_rules;
        let (winner, source) = newest(baseline.clone(), updated);
        assert_eq!(source, "official");
        assert!(winner.mods.is_empty());
        assert_eq!(newest(winner.clone(), Some(baseline.clone())).0, winner);
        assert_eq!(
            newest(baseline.clone(), Some(baseline.clone())).1,
            "bundled"
        );
        assert_eq!(newest(baseline.clone(), None).0, baseline);

        // A different signer's valid catalog cannot grant official rule updates,
        // even when its cache entry is copied into the official slot.
        let dir = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(dir.path());
        fs::create_dir_all(dirs.cache()).unwrap();
        let pair = serde_json::json!({ "body":body, "signature":signature, "etag":null });
        fs::write(
            dirs.cache().join("official-index.signed.json"),
            pair.to_string(),
        )
        .unwrap();
        assert_eq!(load(&dirs).unwrap(), (baseline, "bundled".into()));
    }

    #[test]
    fn invalid_or_tampered_constraints_are_rejected_before_use() {
        let mut index: Index =
            serde_json::from_str(include_str!("../data/frameworks/index.json")).unwrap();
        let rules = index.framework_rules.as_mut().unwrap();
        rules.frameworks[0].parent = Some(rules.frameworks[0].id.clone());
        let m = &mut rules.mods[0];
        m.requires[0].any_of = vec!["bogus".into()];
        m.files = vec!["../unsafe.dll".into()];
        m.sources = vec!["https://example.org/owner/repo".into()];
        m.project = Some("https://github.com/owner/repo?token=example".into());
        m.conflicts = vec![Conflict {
            id: "vise".into(),
            code: "example".into(),
            version: Some("any".into()),
        }];
        assert_eq!(rules.validate().len(), 6);
        let body = serde_json::to_vec(&index).unwrap();
        let (secret, public) = crypto::generate_keypair();
        let signature = crypto::sign(&secret, &body).unwrap();
        assert!(matches!(
            verified_index(&body, &signature, &public),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            verified_index(
                &body,
                include_str!("../data/frameworks/index.json.sig"),
                OFFICIAL_PUBLIC_KEY
            ),
            Err(Error::BadSignature)
        ));
    }
}
