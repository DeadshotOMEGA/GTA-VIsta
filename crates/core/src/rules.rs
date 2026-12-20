//! Turns a version's install rules plus the archive's file list into a concrete placement plan.

use std::collections::BTreeMap;

use globset::{GlobBuilder, GlobMatcher};

use crate::archive::{Entry, is_executable, is_program};
use crate::error::{Error, Result};
use crate::model::InstallRule;
use crate::paths::{TokenPath, check_relative};

/// One file to place: `from` inside the extracted archive, `to` in the build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub from: String,
    pub to: TokenPath,
}

fn has_glob(s: &str) -> bool {
    s.contains(['*', '?', '[', '{'])
}

fn matcher(pattern: &str) -> Result<GlobMatcher> {
    Ok(GlobBuilder::new(pattern)
        .case_insensitive(true)
        .literal_separator(true)
        .build()
        .map_err(|e| Error::Invalid(format!("bad pattern '{pattern}': {e}")))?
        .compile_matcher())
}

/// The literal folder before the first glob segment: `mods/**` → `mods/`, `**` → ``.
fn glob_base(pattern: &str) -> String {
    let mut base = String::new();
    for seg in pattern.split('/') {
        if has_glob(seg) {
            break;
        }
        base.push_str(seg);
        base.push('/');
    }
    base
}

/// Checks a rule on its own (no archive needed): `from` is a safe relative path or glob, `to` a valid
/// token path, and a glob or folder source goes to a folder.
pub fn check_rule(rule: &InstallRule) -> Result<TokenPath> {
    let from = rule.from.trim_end_matches('/');
    let literal: String = from
        .split('/')
        .filter(|s| !has_glob(s))
        .collect::<Vec<_>>()
        .join("/");
    if !literal.is_empty() {
        check_relative(&literal)
            .map_err(|why| Error::Invalid(format!("from '{}': {why}", rule.from)))?;
    }
    if from.split('/').any(|s| s == ".." || s == ".") || from.starts_with('/') || from.contains(':')
    {
        return Err(Error::Invalid(format!(
            "from '{}' must stay inside the archive",
            rule.from
        )));
    }
    let to = TokenPath::parse(&rule.to)?;
    if (has_glob(&rule.from) || rule.from.ends_with('/')) && !to.is_dir() {
        return Err(Error::Invalid(format!(
            "'{}' matches several files, so 'to' must end with '/'",
            rule.from
        )));
    }
    Ok(to)
}

/// Resolves all rules against the archive. Every rule must match at least one file, no two files may
/// land on the same target, and programs or scripts are never placed.
pub fn plan(rules: &[InstallRule], entries: &[Entry]) -> Result<Vec<Placement>> {
    if rules.is_empty() {
        return Err(Error::Invalid("no install rules".into()));
    }
    let mut out: BTreeMap<String, Placement> = BTreeMap::new();
    for rule in rules {
        let to = check_rule(rule)?;
        let mut matched = 0usize;
        if has_glob(&rule.from) || rule.from.ends_with('/') {
            let pattern = if rule.from.ends_with('/') {
                format!("{}**", rule.from)
            } else {
                rule.from.clone()
            };
            let m = matcher(&pattern)?;
            let base = glob_base(&pattern).to_lowercase();
            for e in entries {
                // A folder often carries the author's own helper scripts (an updater, an
                // installer). A glob never places those, unless a curator marked the rule `program`
                // (then `.exe` only); naming one directly without that is still an error.
                if !m.is_match(&e.path)
                    || (is_executable(&e.path) && !(rule.program && is_program(&e.path)))
                {
                    continue;
                }
                let lower = e.path.to_lowercase();
                let rest = lower
                    .strip_prefix(&base)
                    .map(|_| &e.path[base.len()..])
                    .unwrap_or(&e.path);
                add(&mut out, &e.path, to.join(rest), rule.program)?;
                matched += 1;
            }
        } else if let Some(e) = entries
            .iter()
            .find(|e| e.path.eq_ignore_ascii_case(&rule.from))
        {
            let target = if to.is_dir() {
                to.join(e.path.rsplit('/').next().unwrap_or(&e.path))
            } else {
                to
            };
            add(&mut out, &e.path, target, rule.program)?;
            matched = 1;
        }
        if matched == 0 {
            return Err(Error::Invalid(format!(
                "'{}' is not in the archive",
                rule.from
            )));
        }
    }
    Ok(out.into_values().collect())
}

fn add(
    out: &mut BTreeMap<String, Placement>,
    from: &str,
    to: TokenPath,
    programs: bool,
) -> Result<()> {
    if is_executable(from) && !(programs && is_program(from)) {
        return Err(Error::Invalid(if programs {
            format!("'{from}' is a script; GTA VIsta only places programs (.exe), never scripts")
        } else {
            format!("'{from}' is a program; only a rule with \"program\": true may place it")
        }));
    }
    let key = to.to_string().to_lowercase();
    if let Some(prev) = out.get(&key) {
        if prev.from == from {
            return Ok(());
        }
        return Err(Error::Invalid(format!(
            "'{}' and '{from}' would both go to {to}",
            prev.from
        )));
    }
    out.insert(
        key,
        Placement {
            from: from.to_string(),
            to,
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(p: &str) -> Entry {
        Entry {
            path: p.into(),
            size: 1,
        }
    }
    fn r(from: &str, to: &str) -> InstallRule {
        InstallRule {
            from: from.into(),
            to: to.into(),
            program: false,
        }
    }

    #[test]
    fn maps_files_and_globs() {
        let entries = [
            e("bin/xinput1_4.dll"),
            e("mods/Kerosene/k.asi"),
            e("mods/Kerosene/settings.json"),
            e("README.md"),
        ];
        let p = plan(
            &[
                r("bin/xinput1_4.dll", "{exe}/xinput1_4.dll"),
                r("mods/**", "{mods}/"),
            ],
            &entries,
        )
        .unwrap();
        let tos: Vec<String> = p.iter().map(|p| p.to.to_string()).collect();
        assert!(tos.contains(&"{exe}/xinput1_4.dll".to_string()));
        assert!(tos.contains(&"{mods}/Kerosene/k.asi".to_string()));
        assert!(tos.contains(&"{mods}/Kerosene/settings.json".to_string()));
        assert_eq!(p.len(), 3);
    }

    #[test]
    fn file_into_folder() {
        let p = plan(&[r("dist/a.asi", "{mods}/")], &[e("dist/a.asi")]).unwrap();
        assert_eq!(p[0].to.to_string(), "{mods}/a.asi");
    }

    #[test]
    fn missing_file_is_an_error() {
        let err = plan(&[r("bin/nope.dll", "{exe}/nope.dll")], &[e("bin/x.dll")]).unwrap_err();
        assert!(err.to_string().contains("not in the archive"));
    }

    #[test]
    fn refuses_programs_and_escapes() {
        assert!(
            plan(
                &[r("install.bat", "{exe}/install.bat")],
                &[e("install.bat")]
            )
            .is_err()
        );
        assert!(plan(&[r("x.dll", "{exe}/../x.dll")], &[e("x.dll")]).is_err());
        assert!(plan(&[r("../x.dll", "{exe}/x.dll")], &[e("x.dll")]).is_err());
        assert!(plan(&[r("mods/**", "{mods}/file.dll")], &[e("mods/a.dll")]).is_err());
    }

    #[test]
    fn globs_skip_programs_but_named_programs_fail() {
        let entries = [
            e("mods/Kerosene/menu.ini"),
            e("mods/Kerosene/update.bat"),
            e("mods/Kerosene/updater/install.bat"),
        ];
        let p = plan(&[r("mods/Kerosene/**", "{mods}/Kerosene/")], &entries).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].to.to_string(), "{mods}/Kerosene/menu.ini");
        // a glob that only finds programs places nothing, which is an error
        assert!(plan(&[r("tools/**", "{exe}/")], &[e("tools/a.ps1")]).is_err());
        assert!(plan(&[r("mods/Kerosene/update.bat", "{mods}/")], &entries).is_err());
    }

    #[test]
    fn collisions_are_errors() {
        let entries = [e("a/x.dll"), e("b/x.dll")];
        assert!(
            plan(
                &[r("a/x.dll", "{mods}/"), r("b/x.dll", "{mods}/")],
                &entries
            )
            .is_err()
        );
    }
}
