//! Guesses install rules from an archive's file list. Used for mods from GitHub repos the user adds
//! and by `registry-tools draft`; a curator always checks the result for the official list.

use std::collections::HashSet;

use crate::archive::{Entry, is_executable};
use crate::model::InstallRule;

/// DLL names that must sit beside the game exe (proxy loaders and frameworks).
pub const PROXY_NAMES: [&str; 7] = [
    "xinput1_4.dll",
    "winmm.dll",
    "hid.dll",
    "dinput8.dll",
    "version.dll",
    "vicehook.dll",
    "vise_core.dll",
];

/// Files that belong next to the exe together with a proxy (framework config).
const BESIDE_EXE_FILES: [&str; 2] = ["vise.ini", "vicehook.ini"];

/// Folders a framework expects beside the exe.
const BESIDE_EXE_DIRS: [&str; 2] = ["plugins", "scripts"];

/// Result of a guess: the rules and notes for the person checking it.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Guess {
    pub rules: Vec<InstallRule>,
    pub claims: Vec<String>,
    pub notes: Vec<String>,
    /// `true` when nothing loadable was found and a human has to decide.
    pub uncertain: bool,
}

fn is_loadable(path: &str) -> bool {
    let l = path.to_ascii_lowercase();
    l.ends_with(".dll") || l.ends_with(".asi")
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn deployment_dir(name: &str) -> bool {
    name.eq_ignore_ascii_case("mods")
        || BESIDE_EXE_DIRS
            .iter()
            .any(|dir| name.eq_ignore_ascii_case(dir))
}

/// Strip one packaging folder (`Kerosene-1.0/...`), but keep a lone deployment directory intact.
fn common_top(entries: &[Entry]) -> Option<String> {
    let (first, _) = entries.first()?.path.split_once('/')?;
    if deployment_dir(first) {
        return None;
    }
    entries
        .iter()
        .all(|e| {
            e.path
                .split_once('/')
                .is_some_and(|(dir, _)| dir.eq_ignore_ascii_case(first))
        })
        .then(|| format!("{first}/"))
}

pub fn guess(entries: &[Entry]) -> Guess {
    let mut g = Guess::default();
    let top = common_top(entries).unwrap_or_default();
    let mut handled = HashSet::new();

    // A loose mod may ship its data beside it, e.g. homestead.dll and Homestead/.
    // Keep nested DLLs there too, before considering any of them as standalone loaders.
    let stems: HashSet<_> = entries
        .iter()
        .filter_map(|e| {
            let file = &e.path[top.len()..];
            if file.contains('/')
                || !is_loadable(file)
                || PROXY_NAMES.contains(&file.to_ascii_lowercase().as_str())
            {
                return None;
            }
            Some(file.rsplit_once('.')?.0.to_ascii_lowercase())
        })
        .collect();
    let mut included = HashSet::new();
    for e in entries {
        let Some((dir, _)) = e.path[top.len()..].split_once('/') else {
            continue;
        };
        let key = dir.to_ascii_lowercase();
        if deployment_dir(dir) || !stems.contains(&key) {
            continue;
        }
        handled.insert(e.path.clone());
        if !is_executable(&e.path) && included.insert(key) {
            g.rules.push(InstallRule {
                from: format!("{top}{dir}/**"),
                to: format!("{{mods}}/{dir}/"),
                program: false,
            });
        }
    }

    // 1. Proxy DLLs and framework files go beside the exe.
    for e in entries {
        if handled.contains(&e.path) {
            continue;
        }
        let n = name_of(&e.path).to_ascii_lowercase();
        if PROXY_NAMES.contains(&n.as_str()) || BESIDE_EXE_FILES.contains(&n.as_str()) {
            let to = format!("{{exe}}/{}", name_of(&e.path));
            if PROXY_NAMES.contains(&n.as_str()) {
                g.claims.push(to.clone());
            }
            g.rules.push(InstallRule {
                from: e.path.clone(),
                to,
                program: false,
            });
            handled.insert(e.path.clone());
        }
    }

    // 2. A `mods/` folder in the zip maps onto the build's mods folder.
    let mods_prefix = format!("{top}mods/");
    if entries.iter().any(|e| {
        e.path
            .to_lowercase()
            .starts_with(&mods_prefix.to_lowercase())
            && !handled.contains(&e.path)
    }) {
        g.rules.push(InstallRule {
            from: format!("{mods_prefix}**"),
            to: "{mods}/".into(),
            program: false,
        });
        for e in entries.iter().filter(|e| {
            e.path
                .to_lowercase()
                .starts_with(&mods_prefix.to_lowercase())
        }) {
            handled.insert(e.path.clone());
        }
    }

    // 3. Framework folders (VISE plugins/scripts) go beside the exe.
    for dir in BESIDE_EXE_DIRS {
        let prefix = format!("{top}{dir}/");
        let hits: Vec<&Entry> = entries
            .iter()
            .filter(|e| {
                e.path.to_lowercase().starts_with(&prefix.to_lowercase())
                    && !handled.contains(&e.path)
            })
            .collect();
        if !hits.is_empty() {
            g.rules.push(InstallRule {
                from: format!("{prefix}**"),
                to: format!("{{exe}}/{dir}/"),
                program: false,
            });
            for h in hits {
                handled.insert(h.path.clone());
            }
        }
    }

    // 4. Remaining loose loadable files go into the mods folder.
    for e in entries {
        if handled.contains(&e.path) || !is_loadable(&e.path) {
            continue;
        }
        g.rules.push(InstallRule {
            from: e.path.clone(),
            to: "{mods}/".into(),
            program: false,
        });
        handled.insert(e.path.clone());
        if e.path[top.len()..].contains('/') {
            g.notes.push(format!(
                "'{}' was inside a folder; check that it should go straight into mods",
                e.path
            ));
        }
    }

    for e in entries {
        if is_executable(&e.path) {
            g.notes.push(format!(
                "'{}' is a program or script and is not installed",
                e.path
            ));
        }
    }
    if g.rules.is_empty() {
        g.uncertain = true;
        g.notes
            .push("no .dll or .asi files found: decide by hand where the files go".into());
    }
    g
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

    #[test]
    fn kerosene_like() {
        let g = guess(&[
            e("bin/xinput1_4.dll"),
            e("mods/Kerosene/kerosene.asi"),
            e("README.md"),
            e("install.bat"),
        ]);
        assert!(g.rules.contains(&InstallRule {
            from: "bin/xinput1_4.dll".into(),
            to: "{exe}/xinput1_4.dll".into(),
            program: false,
        }));
        assert!(g.rules.contains(&InstallRule {
            from: "mods/**".into(),
            to: "{mods}/".into(),
            program: false,
        }));
        assert_eq!(g.claims, vec!["{exe}/xinput1_4.dll"]);
        assert!(g.notes.iter().any(|n| n.contains("install.bat")));
    }

    #[test]
    fn vise_like_with_top_folder() {
        let g = guess(&[
            e("VISE/xinput1_4.dll"),
            e("VISE/vise_core.dll"),
            e("VISE/vise.ini"),
            e("VISE/plugins/a.dll"),
        ]);
        assert!(g.rules.iter().any(|r| r.to == "{exe}/vise.ini"));
        assert!(
            g.rules
                .iter()
                .any(|r| r.from == "VISE/plugins/**" && r.to == "{exe}/plugins/")
        );
    }

    #[test]
    fn script_only_archive_does_not_need_a_dll_or_asi() {
        let entries = [e("scripts/Patrol.luau")];
        let plan = crate::rules::plan(&guess(&entries).rules, &entries).unwrap();
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].to.to_string(), "{exe}/scripts/Patrol.luau");
    }

    #[test]
    fn lone_deployment_folders_keep_their_destination_and_nested_assets() {
        for (folder, file, target) in [
            ("MoDs", "Camera.asi", "{mods}"),
            ("ScRiPtS", "Camera.luau", "{exe}/scripts"),
            ("PlUgInS", "Camera.dll", "{exe}/plugins"),
        ] {
            for (wrapper, other_case) in [("", ""), ("Pack-1.0/", "pack-1.0/")] {
                let entries = [
                    e(&format!("{wrapper}{folder}/{file}")),
                    e(&format!("{other_case}{folder}/Camera/assets/Lens.json")),
                    e(&format!("{wrapper}{folder}/install.bat")),
                ];
                let g = guess(&entries);
                assert!(!g.uncertain);
                let plan = crate::rules::plan(&g.rules, &entries).unwrap();
                assert_eq!(plan.len(), 2);
                for (source, relative) in [
                    (&entries[0], file),
                    (&entries[1], "Camera/assets/Lens.json"),
                ] {
                    assert!(plan.iter().any(|p| p.from == source.path
                        && p.to.to_string() == format!("{target}/{relative}")));
                }
            }
        }
    }

    #[test]
    fn loose_mod_keeps_only_its_matching_companion_tree() {
        for (wrapper, file) in [("", "homestead.dll"), ("Pack/", "HOMESTEAD.asi")] {
            let entries = [
                file,
                "Homestead/assets/Icon.png",
                "Homestead/runtime/helper.dll",
                "Homestead/runtime/version.dll",
                "Homestead/install.exe",
                "Homestead/init.bat",
                "HomesteadExtras/Other.json",
                "docs/README.md",
                "Other/Homestead/extra.ini",
            ]
            .map(|p| e(&format!("{wrapper}{p}")));
            let g = guess(&entries);
            assert_eq!(g.rules.len(), 2);
            assert!(g.claims.is_empty());
            let plan = crate::rules::plan(&g.rules, &entries).unwrap();
            assert_eq!(plan.len(), 4);
            for input in &entries[..4] {
                let destination = format!("{{mods}}/{}", &input.path[wrapper.len()..]);
                assert!(
                    plan.iter()
                        .any(|p| p.from == input.path && p.to.to_string() == destination)
                );
            }
        }
    }

    #[test]
    fn companion_rule_is_emitted_once_and_only_for_installable_assets() {
        let entries = [
            e("camera.asi"),
            e("Camera.dll"),
            e("Camera/update.exe"),
            e("Camera/Lens.json"),
            e("camera/More.png"),
            e("Solo.dll"),
            e("Solo/setup.exe"),
        ];
        let g = guess(&entries);
        assert_eq!(
            g.rules.iter().filter(|r| r.from.ends_with("/**")).count(),
            1
        );
        let plan = crate::rules::plan(&g.rules, &entries).unwrap();
        assert_eq!(plan.len(), 5);
        assert!(plan.iter().all(|p| !is_executable(&p.from)));
    }

    #[test]
    fn loose_asi() {
        let g = guess(&[e("camera.asi"), e("camera.ini")]);
        assert_eq!(
            g.rules,
            vec![InstallRule {
                from: "camera.asi".into(),
                to: "{mods}/".into(),
                program: false,
            }]
        );
    }

    #[test]
    fn nothing_loadable() {
        assert!(guess(&[e("readme.txt")]).uncertain);
    }
}
