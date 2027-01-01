//! Read-only recovery of known installers' records. Each format has its own
//! namespace. The configured roots, never a path from a log or a JSON value,
//! determine where a trusted token resolves.
use super::{InstallFile, Record, Scope, allowed, hash, resolve};
use crate::framework_rules::{self, FrameworkRules};
use crate::frameworks::evidence::{Bundle, Installer, SessionLog, WardrobeSetup, json};
use crate::paths::check_relative;
use crate::session::Session;
use chrono::{DateTime, NaiveDateTime};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;

pub fn discover(session: &Session, scope: &Scope) -> Vec<Record> {
    let Ok((rules, _)) = framework_rules::load(&session.dirs) else {
        return vec![];
    };
    let mut records = [
        wardrobe(scope, &rules),
        vise(scope, &rules),
        homestead(scope, &rules),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    records.extend(runtime(scope, &rules));
    records
}

fn release(tag: &str) -> Option<String> {
    let tag = tag.strip_prefix('v').unwrap_or(tag);
    (tag.len() <= 64 && semver::Version::parse(tag).is_ok()).then(|| tag.to_owned())
}

fn date(value: Option<String>, allow_local: bool) -> Option<String> {
    value.filter(|s| {
        s.len() <= 48
            && (DateTime::parse_from_rfc3339(s).is_ok()
                || allow_local && NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f").is_ok())
    })
}

fn project(rules: &FrameworkRules, id: &str) -> Option<String> {
    rules.mods.iter().find(|r| r.id == id)?.project.clone()
}

/// A manifest may omit files, retain old entries, describe another machine or
/// contain duplicate destinations. Only claim a release when its primary binary
/// matches. Record secondary drift without turning it into ownership.
#[derive(Default)]
struct Entries {
    files: BTreeMap<String, (String, String)>,
    skipped: bool,
}

impl Entries {
    fn add(&mut self, token: Option<String>, digest: &str) {
        let Some(token) = token.filter(|s| {
            s.len() <= 1024
                && s.split_once('/')
                    .is_some_and(|(_, rel)| !rel.is_empty() && check_relative(rel).is_ok())
        }) else {
            self.skipped = true;
            return;
        };
        if digest.len() != 64
            || !digest.bytes().all(|b| b.is_ascii_hexdigit())
            || self.files.len() >= 4096
        {
            self.skipped = true;
            return;
        }
        let key = token.to_lowercase();
        if let Some((_, hash)) = self.files.get_mut(&key) {
            // Even identical duplicate names are ambiguous on Windows.
            hash.clear();
            self.skipped = true;
        } else {
            self.files.insert(key, (token, digest.to_ascii_lowercase()));
        }
    }

    fn compare(self, scope: &Scope, mut record: Record, primaries: &[&str]) -> Option<Record> {
        let mut remaining = 3_u64 << 30;
        let mut skipped = self.skipped;
        for (_, (path, expected)) in self.files {
            if expected.is_empty() || allowed(scope, &path).is_none() {
                skipped = true;
                continue;
            }
            let actual = if let Some(disk) = resolve(scope, &path) {
                let Some(budget) = disk
                    .metadata()
                    .ok()
                    .and_then(|m| remaining.checked_sub(m.len()))
                else {
                    skipped = true;
                    continue;
                };
                remaining = budget;
                let Some(pair) = hash(scope, &path) else {
                    skipped = true;
                    continue;
                };
                Some(pair)
            } else {
                None
            };
            let (sha256, size) = actual.map_or((None, 0), |(h, n)| (Some(h), n));
            let change = match sha256.as_ref() {
                Some(actual) if actual == &expected => "present",
                Some(_) => "modified",
                None => "missing",
            };
            let lower = path.to_ascii_lowercase();
            let shared = matches!(
                lower.as_str(),
                "{mods}/uikit.dll" | "{exe}/vicehook.dll" | "{exe}/plugins/kerosene.asi"
            ) || lower.starts_with("{exe}/plugins/kerosene/")
                || lower.starts_with("{mods}/fonts/")
                || lower.starts_with("{mods}/rpf/");
            record.files.push(InstallFile {
                path,
                sha256,
                size,
                shared,
                selected: change == "present",
                previous_sha256: (change != "present").then_some(expected),
                change: change.into(),
                ..Default::default()
            });
        }
        if !record.files.iter().any(|f| f.sha256.is_some()) {
            return None;
        }
        record.verification_files = record
            .files
            .iter()
            .filter(|f| f.selected && primaries.iter().any(|p| f.path.eq_ignore_ascii_case(p)))
            .map(|f| f.path.clone())
            .collect();
        let primary = !record.verification_files.is_empty();
        if skipped {
            record.warnings.push("Some manifest entries were invalid, inaccessible or outside the selected game folders.".into());
        }
        if record.files.iter().any(|f| !f.selected) {
            record.warnings.push("Some files no longer match the installer record. Check missing and modified files.".into());
        }
        record.confidence = if !primary {
            for f in &mut record.files {
                f.selected = false;
            }
            record
                .warnings
                .push("The main file does not match this installation record.".into());
            record.version = None;
            "unconfirmed"
        } else if record.version.is_some() {
            "verified"
        } else {
            "detected"
        }
        .into();
        Some(record)
    }
}

fn wardrobe(scope: &Scope, rules: &FrameworkRules) -> Option<Record> {
    let mut setup =
        json::<WardrobeSetup>(&scope.roots.mods.join("WardrobeStudio-setup-state.json"))?;
    let recipe = setup.recipe()?;
    let source = format!(
        "WardrobeStudio-setup-state.json · ws-setup {} · {} backups",
        recipe.tool,
        setup.backed_up.len()
    );
    let version = recipe.release.map(str::to_owned);
    let mut entries = Entries::default();
    for (raw, digest) in std::mem::take(&mut setup.plugin) {
        // Older installers wrote the ASI under mods. VISE may have relocated
        // that file. Accept only a matching hash at the known alternate path.
        let token = match raw.as_str() {
            "WardrobeStudio.asi"
                if resolve(scope, "{mods}/WardrobeStudio.asi").is_none()
                    && hash(scope, "{exe}/plugins/WardrobeStudio.asi")
                        .is_some_and(|(h, _)| h.eq_ignore_ascii_case(&digest)) =>
            {
                Some("{exe}/plugins/WardrobeStudio.asi".into())
            }
            "WardrobeStudio.asi" | "UiKit.dll" | "WardrobeStudioArchives.dll" => {
                Some(format!("{{mods}}/{raw}"))
            }
            "../plugins/WardrobeStudio.asi" => Some("{exe}/plugins/WardrobeStudio.asi".into()),
            _ if raw.starts_with("fonts/") => Some(format!("{{mods}}/{raw}")),
            _ if raw.starts_with("../plugins/WardrobeStudio/") => {
                Some(format!("{{exe}}/{}", &raw[3..]))
            }
            _ => None,
        };
        entries.add(token, &digest);
    }
    for (raw, digest) in setup.installed {
        let token = match raw.as_str() {
            "<mods>/../plugins/0-WardrobeStudioRow.asi" => {
                Some("{exe}/plugins/0-WardrobeStudioRow.asi".into())
            }
            "<mods>/../plugins/WardrobeStudio_added.txt" => {
                Some("{exe}/plugins/WardrobeStudio_added.txt".into())
            }
            _ if raw.starts_with("<game>/pack/wardrobe") => {
                Some(raw.replacen("<game>", "{game}", 1))
            }
            _ if raw.starts_with("<mods>/rpf/") => Some(raw.replacen("<mods>", "{mods}", 1)),
            _ => None,
        };
        entries.add(token, &digest);
    }
    entries.compare(
        scope,
        Record {
            name: "Wardrobe Studio".into(),
            project: project(rules, "wardrobe-studio"),
            version,
            method: "bat".into(),
            installer: Some("Install.bat".into()),
            installed_at: date(setup.time, true),
            source,
            ..Default::default()
        },
        &[
            "{exe}/plugins/WardrobeStudio.asi",
            "{mods}/WardrobeStudio.asi",
        ],
    )
}

fn vise(scope: &Scope, rules: &FrameworkRules) -> Option<Record> {
    let meta = json::<Installer>(&scope.roots.exe.join(".vise-install-manifest.json"))?;
    if meta.schema != "vise.installer_manifest.v1" {
        return None;
    }
    let mut entries = Entries::default();
    for (raw, digest) in meta.file_hashes {
        let raw = raw.replace('\\', "/");
        let token = if scope.roots.mods == scope.roots.exe.join("mods") && raw.starts_with("mods/")
        {
            format!("{{mods}}/{}", &raw[5..])
        } else {
            format!("{{exe}}/{raw}")
        };
        entries.add(Some(token), &digest);
    }
    let bundle = json::<Bundle>(&scope.roots.exe.join("vise-bundle.json"))
        .filter(|m| m.schema == "vise.bundle_manifest.v1");
    let backups =
        u8::from(meta.backed_up_existing_xinput) + u8::from(meta.backed_up_existing_vicehook);
    let mut record = entries.compare(
        scope,
        Record {
            name: "VISE".into(),
            project: rules
                .frameworks
                .iter()
                .find(|r| r.id == "vise")
                .and_then(|r| r.project.clone()),
            version: bundle.and_then(|b| release(&b.version)),
            method: "cmd".into(),
            installer: Some("Install-VISE.cmd".into()),
            installed_at: date(meta.installed_at_utc, false),
            source: format!(".vise-install-manifest.json · vise-bundle.json · {backups} backups"),
            ..Default::default()
        },
        &["{exe}/vise_core.dll"],
    )?;
    if !record
        .files
        .iter()
        .any(|f| f.selected && f.path.eq_ignore_ascii_case("{exe}/vise-bundle.json"))
    {
        record.version = None;
        if record.confidence == "verified" {
            record.confidence = "detected".into();
        }
    } else {
        record
            .verification_files
            .push("{exe}/vise-bundle.json".into());
    }
    Some(record)
}

fn homestead(scope: &Scope, rules: &FrameworkRules) -> Option<Record> {
    let file = resolve(scope, "{mods}/Homestead/MANIFEST.txt")?;
    let mut text = String::new();
    File::open(file)
        .ok()?
        .take(1_048_577)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() > 1_048_576 {
        return None;
    }
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let version = release(
        lines
            .next()?
            .split('|')
            .next()?
            .trim()
            .strip_prefix("Homestead ")?,
    )?;
    let mut entries = Entries::default();
    for line in lines.filter(|l| !l.trim().is_empty()) {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        let Some((digest, rest)) = fields.split_first() else {
            continue;
        };
        let rel = if rest.first().is_some_and(|s| s.parse::<u64>().is_ok()) {
            &rest[1..]
        } else {
            rest
        };
        let rel = rel.join(" ").replace('\\', "/");
        let rel = rel.trim_start_matches('*');
        let token = (rel.eq_ignore_ascii_case("homestead.dll") || rel.starts_with("Homestead/"))
            .then(|| format!("{{mods}}/{rel}"));
        entries.add(token, digest);
    }
    entries.compare(
        scope,
        Record {
            name: "Homestead".into(),
            project: project(rules, "homestead"),
            version: Some(version),
            method: "unknown".into(),
            source: "Homestead/MANIFEST.txt".into(),
            ..Default::default()
        },
        &["{mods}/homestead.dll"],
    )
}

/// No installer date is derived from a file's modification time. A fresh
/// startup observation is only evidence of the version of that binary.
fn runtime(scope: &Scope, rules: &FrameworkRules) -> Vec<Record> {
    let log = SessionLog::read(&scope.roots);
    let mut results = Vec::new();
    for (id, name, file) in [
        (
            "variable-weather",
            "Variable Weather Everywhere",
            "VarIableWeather.dll",
        ),
        ("x3gps", "x3GPS", "x3GPS.dll"),
        ("vice-patch", "Vice Patch", "VicePatch.dll"),
        ("vanity", "VanIty", "VanIty.asi"),
        ("real-brands", "Real Brands", "RealBrands_BySFXenzo.asi"),
    ] {
        let mut candidates = ["{mods}", "{exe}/plugins"].into_iter().filter_map(|root| {
            let token = format!("{root}/{file}");
            Some((resolve(scope, &token)?, token))
        });
        let Some((disk, path)) = candidates.next() else {
            continue;
        };
        if candidates.next().is_some() {
            continue;
        }
        let modified = disk.metadata().ok().and_then(|m| m.modified().ok());
        let Some((version, source)) = log.separate_version(&file.to_ascii_lowercase(), modified)
        else {
            continue;
        };
        let Some((sha256, size)) = hash(scope, &path) else {
            continue;
        };
        results.push(Record {
            name: name.into(),
            project: project(rules, id),
            version: Some(version.into()),
            method: "unknown".into(),
            source: source.into(),
            confidence: "detected".into(),
            files: vec![InstallFile {
                path,
                sha256: Some(sha256),
                size,
                change: "present".into(),
                selected: true,
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{crypto::sha256_bytes, paths::Roots};
    use serde_json::json;
    use std::{fs, path::Path};

    fn fixture() -> (tempfile::TempDir, Scope) {
        let temp = tempfile::tempdir().unwrap();
        let scope = Scope {
            roots: Roots {
                root: temp.path().join("root"),
                exe: temp.path().join("runner"),
                mods: temp.path().join("redirected"),
            },
            game: Some(temp.path().join("assets")),
            extra: vec![],
        };
        (temp, scope)
    }

    fn put(root: &Path, name: &str, content: impl AsRef<[u8]>) -> String {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content.as_ref()).unwrap();
        sha256_bytes(content.as_ref())
    }

    #[test]
    fn wardrobe_checks_both_maps_and_only_known_aliases_in_the_selected_game() {
        let (_tmp, mut scope) = fixture();
        let rules = framework_rules::bundled().unwrap();
        let mods = &scope.roots.mods;
        let exe = &scope.roots.exe;
        let main = put(exe, "plugins/WardrobeStudio.asi", "main");
        let ui = put(mods, "UiKit.dll", "independent component");
        let row = put(exe, "plugins/0-WardrobeStudioRow.asi", "secondary");
        let pack = put(
            scope.game.as_ref().unwrap(),
            "pack/wardrobe000/content.xml",
            "assets",
        );
        put(mods, "rpf/common.rpf", "changed");
        put(
            mods,
            "WardrobeStudio-setup-state.json",
            json!({
                "setup": "ws-setup 10.3 (pack round 21 recipe, 1.0.8)",
                "time": "2026-12-20T20:08:46",
                "game": "C:\\private",
                "backed_up": {"asset": "C:\\private"},
                "plugin": {
                    "../plugins/WardrobeStudio.asi": main, "UiKit.dll": ui,
                    "../plugins/WardrobeStudio/logos/missing.png": main,
                    "../plugins/WardrobeStudio/../escape.asi": main,
                    "../plugins/other.asi": main, "C:\\private\\test.dll": main
                },
                "installed": {
                    "<mods>/../plugins/0-WardrobeStudioRow.asi": row,
                    "<game>/pack/wardrobe000/content.xml": pack,
                    "<game>/pack/wardrobebad/content.xml": pack,
                    "<mods>/rpf/common.rpf": main
                }
            })
            .to_string(),
        );
        let report = wardrobe(&scope, &rules).unwrap();
        assert_eq!(report.version.as_deref(), Some("1.0.8"));
        assert!(report.project.is_some());
        assert!(report.source.contains("10.3"));
        assert_eq!(report.installed_at.as_deref(), Some("2026-12-20T20:08:46"));
        assert_eq!(report.confidence, "verified");
        assert_eq!(report.files.len(), 6);
        assert_eq!(report.files.iter().filter(|f| f.selected).count(), 4);
        assert!(
            report
                .files
                .iter()
                .any(|f| f.shared && f.path == "{mods}/UiKit.dll")
        );
        assert!(report.files.iter().any(|f| f.change == "missing"));
        assert!(
            report
                .files
                .iter()
                .any(|f| f.change == "modified" && f.previous_sha256.as_ref() == Some(&main))
        );
        assert!(!serde_json::to_string(&report).unwrap().contains("private"));

        scope.game = None;
        put(exe, "plugins/WardrobeStudio.asi", "newer");
        let stale = wardrobe(&scope, &rules).unwrap();
        assert_eq!(stale.files.len(), 5);
        assert_eq!(stale.confidence, "unconfirmed");
        assert!(stale.version.is_none());
        assert!(stale.files.iter().all(|f| !f.selected));
    }

    #[test]
    fn vise_requires_the_bundle_and_core_to_agree_with_the_manifest() {
        let (_tmp, scope) = fixture();
        let rules = framework_rules::bundled().unwrap();
        let root = &scope.roots.exe;
        let core = put(root, "vise_core.dll", "core");
        let helper = put(root, "plugins/Sub/tool.asi", "helper");
        let bundle = put(
            root,
            "vise-bundle.json",
            json!({
                "schema":"vise.bundle_manifest.v1", "version":"0.9.1","vicehook_abi":"0.17.0"
            })
            .to_string(),
        );
        put(root, ".vise-install-manifest.json", json!({
            "schema":"vise.installer_manifest.v1",
            "installed_at_utc":"2026-12-20T22:55:11.7188380Z",
            "file_hashes": {
                "vise_core.dll":core, "vise-bundle.json":bundle,
                "plugins\\Sub\\tool.asi":helper, "plugins/../vise_core.dll":core, "vodka.exe":core
            }
        }).to_string());
        let report = vise(&scope, &rules).unwrap();
        assert!(report.installed_at.is_some());
        assert_eq!(report.version.as_deref(), Some("0.9.1"));
        assert_eq!(report.files.len(), 3);
        assert!(report.files.iter().all(|f| f.selected));
        put(
            root,
            "vise-bundle.json",
            json!({
                "schema":"vise.bundle_manifest.v1","version":"0.9.2"
            })
            .to_string(),
        );
        let stale = vise(&scope, &rules).unwrap();
        assert!(stale.version.is_none());
        assert_eq!(stale.confidence, "detected");
        put(root, "vise_core.dll", "changed");
        assert_eq!(vise(&scope, &rules).unwrap().confidence, "unconfirmed");
    }

    #[test]
    fn vise_review_verifies_disabled_plugins_at_their_known_location() {
        let (_tmp, scope) = fixture();
        let rules = framework_rules::bundled().unwrap();
        let root = &scope.roots.exe;
        let core = put(root, "vise_core.dll", "core");
        let bundle = put(
            root,
            "vise-bundle.json",
            json!({"schema":"vise.bundle_manifest.v1","version":"1.2.2"}).to_string(),
        );
        let plugin = put(root, "plugins/.disabled/vise-mnk.asi", "bundle plugin");
        put(
            root,
            ".vise-install-manifest.json",
            json!({
                "schema":"vise.installer_manifest.v1",
                "installed_at_utc":"2026-12-20T22:55:11Z",
                "file_hashes":{
                    "vise_core.dll":core,"vise-bundle.json":bundle,"plugins/vise-mnk.asi":plugin
                }
            })
            .to_string(),
        );

        let check = || {
            let mut report = super::super::InstallationReport {
                findings: vec![vise(&scope, &rules).unwrap()],
                ..Default::default()
            };
            super::super::review::inspect(&scope, &mut report, &mut Default::default(), &[]);
            report.checks.pop().unwrap()
        };
        let disabled = check();
        assert!(disabled.verified_version && !disabled.incomplete);
        let f = disabled
            .files
            .iter()
            .find(|f| f.change == "disabled")
            .unwrap();
        assert_eq!(f.path, "{exe}/plugins/.disabled/vise-mnk.asi");
        assert_eq!(f.from.as_deref(), Some("{exe}/plugins/vise-mnk.asi"));
        assert_eq!(f.sha256.as_deref(), Some(plugin.as_str()));
        assert!(disabled.files.iter().all(|f| f.change != "missing"));

        put(root, "plugins/.disabled/vise-mnk.asi", "different bytes");
        let modified = check();
        assert!(modified.files.iter().any(|f| {
            f.path == "{exe}/plugins/.disabled/vise-mnk.asi" && f.change == "modified"
        }));

        fs::remove_file(root.join("plugins/.disabled/vise-mnk.asi")).unwrap();
        let missing = check();
        assert!(
            missing
                .files
                .iter()
                .any(|f| { f.path == "{exe}/plugins/vise-mnk.asi" && f.change == "missing" })
        );

        put(root, "plugins/.disabled/vise-mnk.asi", "bundle plugin");
        put(root, "plugins/vise-mnk.asi", "changed active plugin");
        let active = check();
        assert!(
            active
                .files
                .iter()
                .any(|f| { f.path == "{exe}/plugins/vise-mnk.asi" && f.change == "modified" })
        );
    }

    #[test]
    fn homestead_requires_the_real_binary_and_a_bounded_manifest() {
        let (_tmp, scope) = fixture();
        let rules = framework_rules::bundled().unwrap();
        let mods = &scope.roots.mods;
        let main = put(mods, "homestead.dll", "core");
        let data = put(mods, "Homestead/an asset.tsv", "data");
        let manifest = "Homestead/MANIFEST.txt";
        let text = format!(
            "\u{feff}Homestead 0.2.0-rc.25 | revision\r\n{main}  4  homestead.dll\r\n{data}   4  Homestead/an asset.tsv\r\n{main} 4 Homestead/../../escape.dll\r\n"
        );
        put(mods, manifest, &text);
        let report = homestead(&scope, &rules).unwrap();
        assert_eq!(report.version.as_deref(), Some("0.2.0-rc.25"));
        assert_eq!(report.files.len(), 2);
        assert!(report.files.iter().all(|f| f.selected));
        assert!(report.installed_at.is_none() && report.installer.is_none());
        put(mods, manifest, format!("{text}{main} 4 Homestead.DLL"));
        assert!(homestead(&scope, &rules).unwrap().version.is_none());
        put(mods, manifest, format!("{text}{}", "x".repeat(1024 * 1024)));
        assert!(homestead(&scope, &rules).is_none());
    }

    #[test]
    fn runtime_is_fresh_unique_and_never_dated_as_an_installation() {
        let (_tmp, scope) = fixture();
        let rules = framework_rules::bundled().unwrap();
        let mods = &scope.roots.mods;
        put(mods, "VarIableWeather.dll", "weather");
        put(
            mods,
            "VarIableWeather.log",
            "[15:51:55] VarIable Weather Everywhere 0.2.2 loaded from private",
        );
        let reports = runtime(&scope, &rules);
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].version.as_deref(), Some("0.2.2"));
        assert!(reports[0].installed_at.is_none());
        assert!(!reports[0].source.contains("private"));
        put(&scope.roots.exe, "plugins/VarIableWeather.dll", "ambiguous");
        assert!(runtime(&scope, &rules).is_empty());
        put(mods, "VicePatch.dll", "new");
        put(mods, "VicePatch.log", "[  1] Vice Patch 0.3.0 started");
        fs::OpenOptions::new()
            .write(true)
            .open(mods.join("VicePatch.log"))
            .unwrap()
            .set_modified(std::time::SystemTime::UNIX_EPOCH)
            .unwrap();
        assert!(runtime(&scope, &rules).is_empty());
    }
}
