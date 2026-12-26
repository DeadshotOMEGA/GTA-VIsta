//! Checks for registry files. The CLI and CI print every problem, not just the first.

use std::collections::HashSet;
use std::path::Path;

use crate::archive;
use crate::crypto::sha256_file;
use crate::forge::{self, Repo};
use crate::model::{BuildsFile, ModEntry, SCHEMA};
use crate::paths::TokenPath;
use crate::rules;

/// Problems found in one file; empty means valid.
pub type Problems = Vec<String>;

pub(crate) fn is_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

/// Splits a GitHub URL into (owner, repo).
pub fn github_owner_repo(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://github.com/")?;
    let mut it = rest.split('/');
    let owner = it.next()?.to_string();
    let repo = it.next()?.trim_end_matches(".git").to_string();
    (!owner.is_empty() && !repo.is_empty()).then_some((owner, repo))
}

pub fn check_builds(b: &BuildsFile) -> Problems {
    let mut p = Problems::new();
    if let Some(rules) = &b.framework_rules {
        p.extend(rules.validate());
    }
    if b.schema != SCHEMA {
        p.push(format!("schema must be {SCHEMA}"));
    }
    let mut ids = HashSet::new();
    for d in &b.builds {
        if !is_id(&d.id) {
            p.push(format!(
                "build id '{}' must be lower-case letters, digits and '-'",
                d.id
            ));
        }
        if !ids.insert(&d.id) {
            p.push(format!("build id '{}' appears twice", d.id));
        }
        if d.exe.is_empty() {
            p.push(format!("{}: needs at least one exe name", d.id));
        }
        if d.mods_dirs.is_empty() {
            p.push(format!("{}: needs at least one mods_dirs entry", d.id));
        }
        for m in &d.mods_dirs {
            if !(m.starts_with("{exe}")
                || m.starts_with("{root}")
                || m.starts_with("{localappdata}"))
            {
                p.push(format!(
                    "{}: mods dir '{m}' must start with {{exe}}, {{root}} or {{localappdata}}",
                    d.id
                ));
            }
            if m.split(['/', '\\']).any(|s| s == "..") {
                p.push(format!("{}: mods dir '{m}' must not contain '..'", d.id));
            }
        }
    }
    p
}

/// Checks an entry without downloading anything. `known_builds` are the ids from `builds.json`.
pub fn check_entry(m: &ModEntry, known_builds: &[String], file_stem: Option<&str>) -> Problems {
    let mut p = Problems::new();
    if m.schema != SCHEMA {
        p.push(format!("schema must be {SCHEMA}"));
    }
    if !is_id(&m.id) {
        p.push(format!(
            "id '{}' must be lower-case letters, digits and '-'",
            m.id
        ));
    }
    if let Some(stem) = file_stem
        && stem != m.id
    {
        p.push(format!(
            "file name '{stem}.json' must match the id '{}'",
            m.id
        ));
    }
    if m.name.trim().is_empty() {
        p.push("name is empty".into());
    }
    if m.author.trim().is_empty() {
        p.push("author is empty".into());
    }
    if Repo::parse(&m.homepage).is_none() {
        p.push(format!(
            "homepage '{}' must be a https://github.com/<owner>/<repo> link (or a project on {})",
            m.homepage,
            forge::GITEA_HOSTS.join(", ")
        ));
    }
    if m.license.trim().is_empty() {
        p.push("license is missing".into());
    }
    if !m.summary.contains_key("en") || m.summary.get("en").is_some_and(|s| s.trim().is_empty()) {
        p.push("summary needs English text ('en')".into());
    }
    for img in &m.images {
        // Release files redirect to a storage host the app does not load pictures from.
        if img.contains("/releases/download/") {
            p.push(format!(
                "image '{img}' is a release file; use a file in the repository"
            ));
        } else if !IMAGE_HOSTS.iter().any(|h| img.starts_with(h)) {
            p.push(format!(
                "image '{img}' must be a file in the repository (raw.githubusercontent.com or {})",
                forge::GITEA_HOSTS.join(", ")
            ));
        }
    }
    for c in &m.claims.files {
        if let Err(e) = TokenPath::parse(c) {
            p.push(format!("claims.files: {e}"));
        }
    }
    for r in &m.requires {
        if r.id == m.id {
            p.push("a mod cannot require itself".into());
        }
    }
    if m.versions.is_empty() {
        p.push("needs at least one version".into());
    }
    let mut versions = HashSet::new();
    let home = Repo::parse(&m.homepage);
    for v in &m.versions {
        let tag = format!("version {}", v.version);
        if !versions.insert(&v.version) {
            p.push(format!("{tag}: appears twice"));
        }
        if !v.asset.url.starts_with("https://") {
            p.push(format!("{tag}: asset url must be https"));
        }
        if let Some(home) = &home {
            let (owner, repo) = (&home.owner, &home.name);
            // A release file, or the source zip of a tag (for script mods that publish no zip).
            let url = v.asset.url.to_lowercase();
            let release = home.release_downloads().to_lowercase();
            let tag_zip =
                format!("https://github.com/{owner}/{repo}/archive/refs/tags/").to_lowercase();
            // A repository without releases: the zip of one exact commit (it never changes).
            let commit_zip = format!("https://github.com/{owner}/{repo}/archive/").to_lowercase();
            let is_commit_zip = url
                .strip_prefix(&commit_zip)
                .and_then(|r| r.strip_suffix(".zip"))
                .is_some_and(|sha| sha.len() == 40 && sha.chars().all(|c| c.is_ascii_hexdigit()));
            let source_zip = home.is_github()
                && ((url.starts_with(&tag_zip) && url.ends_with(".zip")) || is_commit_zip);
            if !url.starts_with(&release) && !source_zip {
                p.push(format!(
                    "{tag}: asset must be a release download from {}",
                    home.label()
                ));
            }
        }
        if v.asset.sha256.len() != 64
            || !v
                .asset
                .sha256
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        {
            p.push(format!(
                "{tag}: sha256 must be 64 lower-case hex characters"
            ));
        }
        if v.asset.size == 0 || v.asset.size > archive::MAX_ARCHIVE_BYTES {
            p.push(format!("{tag}: size must be between 1 byte and 300 MB"));
        }
        match &v.installer {
            None if v.install.is_empty() => p.push(format!("{tag}: needs install rules")),
            Some(_) if !v.install.is_empty() || !v.launch.is_empty() || !v.ini.is_empty() => p
                .push(format!(
                    "{tag}: a mod with its own installer has no install rules, launch or ini"
                )),
            Some(i) if !archive::is_program(&i.file) => {
                p.push(format!("{tag}: installer '{}' must be an .exe", i.file))
            }
            _ => {}
        }
        for l in &v.launch {
            if !archive::is_program(&l.from) {
                p.push(format!("{tag}: launch '{}' must be an .exe", l.from));
            }
            if !l.label.contains_key("en") {
                p.push(format!("{tag}: launch '{}' needs an English label", l.from));
            }
        }
        for s in &v.ini {
            check_ini(&mut p, &tag, s);
        }
        check_extras(&mut p, &tag, v);
        for r in &v.install {
            if let Err(e) = rules::check_rule(r) {
                p.push(format!("{tag}: {e}"));
            }
        }
        for k in &v.keep_on_update {
            if let Err(e) = TokenPath::parse(k) {
                p.push(format!("{tag}: keep_on_update: {e}"));
            }
        }
        for pr in &v.provides {
            if pr.id.trim().is_empty() || pr.id == m.id {
                p.push(format!("{tag}: provides needs the id of another mod"));
            }
            if pr.version.trim().is_empty() {
                p.push(format!("{tag}: provides '{}' needs a version", pr.id));
            }
            match TokenPath::parse(&pr.plugins) {
                Ok(t) if t.is_dir() && t.root == crate::paths::RootToken::Exe => {}
                Ok(_) => p.push(format!(
                    "{tag}: provides '{}': plugins must be a folder in {{exe}}, ending in /",
                    pr.id
                )),
                Err(e) => p.push(format!("{tag}: provides '{}': {e}", pr.id)),
            }
        }
        for b in v.builds.keys() {
            if !known_builds.is_empty() && !known_builds.contains(b) {
                p.push(format!("{tag}: unknown build '{b}'"));
            }
        }
    }
    p
}

fn check_ini(p: &mut Problems, tag: &str, s: &crate::model::IniSetting) {
    match TokenPath::parse(&s.file) {
        Ok(t) if !t.rel.to_ascii_lowercase().ends_with(".ini") => {
            p.push(format!("{tag}: ini file '{}' must end in .ini", s.file))
        }
        Err(e) => p.push(format!("{tag}: ini: {e}")),
        _ => {}
    }
    let bad = |x: &str| x.contains(['\n', '\r', '[', ']', '=', ';']);
    if s.key.trim().is_empty() || bad(&s.key) || bad(&s.section) || s.value.contains(['\n', '\r']) {
        p.push(format!(
            "{tag}: ini setting '{}' is not a plain key = value",
            s.key
        ));
    }
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64
        && s.chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// One package line of an extra: `name==version --hash=sha256:<hex>` with at least one hash.
pub fn is_pinned_package(line: &str) -> bool {
    let mut parts = line.split_whitespace();
    let Some(req) = parts.next() else {
        return false;
    };
    let Some((name, version)) = req.split_once("==") else {
        return false;
    };
    let name_ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    let version_ok = !version.is_empty()
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '!' | '-' | '_'));
    let hashes: Vec<&str> = parts.collect();
    name_ok
        && version_ok
        && !hashes.is_empty()
        && hashes
            .iter()
            .all(|h| h.strip_prefix("--hash=sha256:").is_some_and(is_sha256))
}

fn check_extras(p: &mut Problems, tag: &str, v: &crate::model::ModVersion) {
    let mut ids = HashSet::new();
    for x in &v.extras {
        let tag = format!("{tag}: extra '{}'", x.id);
        if !is_id(&x.id) || !ids.insert(&x.id) {
            p.push(format!(
                "{tag}: id must be unique, lower-case letters, digits and '-'"
            ));
        }
        if !x.label.contains_key("en") {
            p.push(format!("{tag}: needs an English label"));
        }
        if !x.about.contains_key("en") {
            p.push(format!("{tag}: needs an English 'about'"));
        }
        if x.disk_mb == 0 {
            p.push(format!("{tag}: disk_mb must be set"));
        }
        if x.python.is_none() && x.files.is_empty() {
            p.push(format!("{tag}: has nothing to set up"));
        }
        let rel_ok = |r: &str| crate::paths::check_relative(r).is_ok() && !r.is_empty();
        for c in &x.copy {
            match TokenPath::parse(&c.from) {
                Ok(t) if t.is_dir() => p.push(format!("{tag}: copy '{}' must be a file", c.from)),
                Err(e) => p.push(format!("{tag}: copy: {e}")),
                _ => {}
            }
            if !rel_ok(&c.to) || archive::is_executable(&c.to) {
                p.push(format!(
                    "{tag}: copy to '{}' is not a plain relative path",
                    c.to
                ));
            }
        }
        for f in &x.files {
            if !f.url.starts_with("https://") {
                p.push(format!("{tag}: file url '{}' must be https", f.url));
            }
            if !is_sha256(&f.sha256) {
                p.push(format!(
                    "{tag}: file '{}': sha256 must be 64 lower-case hex characters",
                    f.to
                ));
            }
            if f.size == 0 {
                p.push(format!("{tag}: file '{}': size must be set", f.to));
            }
            if !rel_ok(&f.to) || archive::is_executable(&f.to) {
                p.push(format!(
                    "{tag}: file to '{}' is not a plain relative path (and no program)",
                    f.to
                ));
            }
        }
        if let Some(py) = &x.python {
            let ver_ok = py.version.split_once('.').is_some_and(|(a, b)| {
                a == "3" && !b.is_empty() && b.chars().all(|c| c.is_ascii_digit())
            });
            if !ver_ok {
                p.push(format!("{tag}: python version must look like 3.12"));
            }
            if !rel_ok(&py.venv) {
                p.push(format!(
                    "{tag}: venv '{}' is not a plain relative path",
                    py.venv
                ));
            }
            if py.groups.is_empty() {
                p.push(format!("{tag}: python needs package groups"));
            }
            let mut names = HashSet::new();
            for g in &py.groups {
                if !crate::model::PACKAGE_INDEXES.iter().any(|i| {
                    g.index == *i
                        || (i.ends_with('/') && g.index.starts_with(i) && g.index.len() > i.len())
                }) || g.index.contains(['?', '#', ' ', '@'])
                {
                    p.push(format!("{tag}: package index '{}' is not allowed", g.index));
                }
                for l in &g.packages {
                    if !is_pinned_package(l) {
                        p.push(format!(
                            "{tag}: package '{}' must be name==version with --hash=sha256:...",
                            l.split_whitespace().next().unwrap_or("")
                        ));
                    } else if !names.insert(
                        l.split("==")
                            .next()
                            .unwrap_or("")
                            .to_ascii_lowercase()
                            .replace('_', "-"),
                    ) {
                        p.push(format!(
                            "{tag}: package '{}' appears twice",
                            l.split_whitespace().next().unwrap_or("")
                        ));
                    }
                }
            }
        }
        for s in &x.ini {
            check_ini(p, &tag, s);
            if s.value.contains('{') && s.value != "{extra}" {
                p.push(format!(
                    "{tag}: ini value '{}' may only use {{extra}} on its own",
                    s.value
                ));
            }
        }
    }
}

/// Where images may come from: the hosts the app's content policy lets it load.
pub const IMAGE_HOSTS: &[&str] = &[
    "https://raw.githubusercontent.com/",
    "https://user-images.githubusercontent.com/",
    "https://git.gtahub.st/",
];

/// Extra rules for entries a mod author submits (not a curator): files only, all of them
/// switchable. No programs, launch buttons, own installers or ini changes.
pub fn check_community(m: &ModEntry) -> Problems {
    let mut p = Problems::new();
    for v in &m.versions {
        let tag = format!("version {}", v.version);
        if v.install.iter().any(|r| r.program) || !v.launch.is_empty() {
            p.push(format!(
                "{tag}: programs (.exe) are only added by GTA VIsta's curators"
            ));
        }
        if !v.provides.is_empty() {
            p.push(format!(
                "{tag}: provides is only added by GTA VIsta's curators"
            ));
        }
        if v.installer.is_some() {
            p.push(format!(
                "{tag}: own installers are only added by GTA VIsta's curators"
            ));
        }
        if !v.ini.is_empty() {
            p.push(format!(
                "{tag}: ini changes are only added by GTA VIsta's curators"
            ));
        }
        if !v.extras.is_empty() {
            p.push(format!(
                "{tag}: extra parts are only added by GTA VIsta's curators"
            ));
        }
    }
    p
}

/// Checks one version's downloaded archive: hash, size, zip safety and that every rule matches.
pub fn check_asset(m: &ModEntry, version: &str, zip: &Path) -> Problems {
    let mut p = Problems::new();
    let Some(v) = m.version(version) else {
        return vec![format!("no version {version}")];
    };
    match sha256_file(zip) {
        Ok(h) if h == v.asset.sha256 => {}
        Ok(h) => p.push(format!(
            "version {version}: sha256 is {h}, the entry says {}",
            v.asset.sha256
        )),
        Err(e) => p.push(e.to_string()),
    }
    match std::fs::metadata(zip) {
        Ok(meta) if meta.len() == v.asset.size => {}
        Ok(meta) => p.push(format!(
            "version {version}: size is {}, the entry says {}",
            meta.len(),
            v.asset.size
        )),
        Err(e) => p.push(e.to_string()),
    }
    match archive::list_any(zip, &v.asset.url) {
        Ok(entries) => {
            if let Some(i) = &v.installer {
                if !entries.iter().any(|e| e.path.eq_ignore_ascii_case(&i.file)) {
                    p.push(format!(
                        "version {version}: installer '{}' is not in the download",
                        i.file
                    ));
                }
            } else {
                match rules::plan(&v.install, &entries) {
                    Ok(placed) => {
                        for l in &v.launch {
                            if !placed.iter().any(|x| x.from.eq_ignore_ascii_case(&l.from)) {
                                p.push(format!("version {version}: launch '{}' is not placed by a program rule", l.from));
                            }
                        }
                    }
                    Err(e) => p.push(format!("version {version}: {e}")),
                }
            }
        }
        Err(e) => p.push(format!("version {version}: {e}")),
    }
    p
}

#[cfg(test)]
mod extra_tests {
    use super::is_pinned_package;

    #[test]
    fn package_lines_must_be_pinned_with_hashes() {
        let h = "a".repeat(64);
        assert!(is_pinned_package(&format!("six==1.17.0 --hash=sha256:{h}")));
        assert!(is_pinned_package(&format!(
            "torch==2.11.0+cu128 --hash=sha256:{h} --hash=sha256:{h}"
        )));
        assert!(!is_pinned_package("six==1.17.0"));
        assert!(!is_pinned_package(&format!("six>=1.0 --hash=sha256:{h}")));
        assert!(!is_pinned_package(&format!("six==1.17.0 --hash=md5:{h}")));
        assert!(!is_pinned_package(&format!(
            "six==1.17.0 --index-url=http://evil --hash=sha256:{h}"
        )));
        assert!(!is_pinned_package(&format!(
            "git+https://x/y==1 --hash=sha256:{h}"
        )));
    }
}

#[cfg(test)]
mod host_tests {
    use super::check_entry;
    use crate::model::ModEntry;

    fn entry(home: &str, url: &str, image: &str) -> ModEntry {
        serde_json::from_value(serde_json::json!({
            "schema": 1, "id": "homestead", "name": "Homestead", "author": "seven",
            "homepage": home, "license": "Proprietary", "kind": "mod",
            "summary": {"en": "Buy homes."}, "images": [image],
            "versions": [{
                "version": "0.2.0", "released": "2026-12-19",
                "asset": {"url": url, "sha256": "a".repeat(64), "size": 10},
                "install": [{"from": "homestead.dll", "to": "{mods}/"}]
            }]
        }))
        .unwrap()
    }

    #[test]
    fn gtahub_projects_are_accepted() {
        let home = "https://git.gtahub.st/seven/homestead";
        let ok = entry(
            home,
            "https://git.gtahub.st/seven/homestead/releases/download/v0.2.0/Homestead.zip",
            "https://git.gtahub.st/seven/homestead/raw/branch/main/assets/a.png",
        );
        assert!(
            check_entry(&ok, &[], None).is_empty(),
            "{:?}",
            check_entry(&ok, &[], None)
        );
        let other_repo = entry(
            home,
            "https://git.gtahub.st/someone/else/releases/download/v0.2.0/Homestead.zip",
            "https://git.gtahub.st/seven/homestead/raw/branch/main/assets/a.png",
        );
        assert!(
            check_entry(&other_repo, &[], None)
                .iter()
                .any(|p| p.contains("release download"))
        );
        // GitHub's source zips are not taken from other hosts.
        let archive = entry(
            home,
            "https://git.gtahub.st/seven/homestead/archive/refs/tags/v0.2.0.zip",
            "https://git.gtahub.st/seven/homestead/raw/branch/main/assets/a.png",
        );
        assert!(!check_entry(&archive, &[], None).is_empty());
        let unknown = entry(
            "https://gitlab.com/seven/homestead",
            "https://gitlab.com/seven/homestead/releases/download/v0.2.0/Homestead.zip",
            "https://gitlab.com/seven/homestead/raw/a.png",
        );
        let p = check_entry(&unknown, &[], None);
        assert!(p.iter().any(|p| p.contains("homepage")) && p.iter().any(|p| p.contains("image")));
        let release_image = entry(
            home,
            "https://git.gtahub.st/seven/homestead/releases/download/v0.2.0/Homestead.zip",
            "https://git.gtahub.st/seven/homestead/releases/download/v0.2.0/phone.jpg",
        );
        assert!(
            check_entry(&release_image, &[], None)
                .iter()
                .any(|p| p.contains("release file"))
        );
    }
}
