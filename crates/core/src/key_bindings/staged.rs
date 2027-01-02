//! Predict overlaps without adding staged files to the installed report.
use super::*;
use crate::{forge::Repo, repositories::RepositoryLinks};
use std::borrow::Cow;

const STAGED_ROOT: &str = "{staged}";
const MAX_WARNINGS: usize = 32;

#[derive(Serialize)]
pub struct StagedBindings {
    pub complete: bool,
    pub warnings: Vec<StagedOverlap>,
}

#[derive(Serialize)]
pub struct StagedOverlap {
    pub kind: &'static str,
    pub staged: Participant,
    pub installed: Participant,
}

#[derive(Serialize)]
pub struct Participant {
    pub chord: String,
    pub project: Option<String>,
    pub provider: String,
    pub action: String,
    pub path: Option<String>,
}

fn participant(action: &Action, staged: bool) -> Participant {
    Participant {
        chord: action.chord.clone(),
        project: action.project.clone(),
        provider: action.provider.clone(),
        action: action.name.clone(),
        path: action.evidence.first().map(|e| {
            if staged {
                e.path
                    .strip_prefix("{staged}/")
                    .unwrap_or(&e.path)
                    .to_owned()
            } else {
                e.path.clone()
            }
        }),
    }
}

fn stage_report(path: PathBuf) -> Report {
    // An isolated scope with no installed owners, runner defaults, or workspace.
    let scope = Context {
        id: String::new(),
        stamp: String::new(),
        revision: String::new(),
        roots: vec![(path, STAGED_ROOT.into(), "staged")],
        excluded: vec![],
        inventory_gap: false,
        owners: BTreeMap::new(),
        plugins: vec![],
        siblings: BTreeMap::new(),
        runner: Owner {
            label: String::new(),
            path: String::new(),
            project: None,
            version: None,
            loader: "staged",
            active: false,
            system: false,
            hash: String::new(),
            file_digest: None,
        },
        vise: None,
        lootgoblin: Ok(None),
        vodka: false,
        lmb: false,
        root_hash: String::new(),
        ignore_path: None,
    };
    scan_scope(&scope, &mut Cache::default(), true)
}

fn canonical(project: &str, links: &[RepositoryLinks]) -> String {
    let root = Repo::source_page(project)
        .map(|repo| repo.web())
        .unwrap_or_else(|| project.to_owned());
    RepositoryLinks::primary_for(links, &root).to_ascii_lowercase()
}

fn overlaps(
    staged: &Report,
    installed: &Report,
    package_key: &str,
    project: Option<&str>,
    links: &[RepositoryLinks],
) -> StagedBindings {
    let project = project.map(|p| canonical(p, links));
    let mut by_key = BTreeMap::<_, Vec<_>>::new();
    for action in installed.actions.iter().filter(|a| {
        a.active
            && a.project.as_deref().is_none_or(|p| {
                !p.eq_ignore_ascii_case(package_key)
                    && project.as_ref().is_none_or(|id| canonical(p, links) != *id)
            })
    }) {
        by_key
            .entry(action.key)
            .or_default()
            .push(Cow::Borrowed(action));
        if let Some((key, label)) = action.alternate.as_deref().and_then(chord)
            && label != action.chord
        {
            let mut alternate = action.clone();
            alternate.key = key;
            alternate.chord = label;
            alternate.confidence = "uncertain";
            by_key.entry(key).or_default().push(Cow::Owned(alternate));
        }
    }

    let mut report = StagedBindings {
        complete: staged.complete && installed.complete && staged.uncertain.is_empty(),
        warnings: Vec::new(),
    };
    for a in staged.actions.iter().filter(|a| a.active) {
        for b in by_key.get(&a.key).into_iter().flatten() {
            if review::separate(a, b) {
                continue;
            }
            if report.warnings.len() == MAX_WARNINGS {
                report.complete = false;
                return report;
            }
            let kind = if a.chord == b.chord && review::definite(a) && review::definite(b) {
                "conflict"
            } else {
                "possible"
            };
            report.warnings.push(StagedOverlap {
                kind,
                staged: participant(a, true),
                installed: participant(b, false),
            });
        }
    }
    report
}

/// Read one complete, managed stage and compare it with the selected game's
/// existing report. This path reads data only and produces display evidence.
pub fn scan_staged(s: &Session, id: &str, installed: &Report) -> Result<StagedBindings> {
    crate::locations::require(s, &installed.install_id, &installed.fingerprint)?;
    let (info, path) = s.package_stage(id)?;
    let mut staged = stage_report(path);
    for action in &mut staged.actions {
        action.provider.clone_from(&info.name);
        action.project.clone_from(&info.project);
    }
    Ok(overlaps(
        &staged,
        installed,
        &info.key,
        info.project.as_deref(),
        &s.config.repositories(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_stage_scan_does_not_use_disabled_examples_or_documentation() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        fs::create_dir(root.join("examples")).unwrap();
        fs::write(root.join("examples/demo.ini"), "toggle_key=F3").unwrap();
        fs::write(root.join("disabled.ini.off"), "toggle_key=F4").unwrap();
        fs::write(root.join("README.md"), "## Controls\nF5 - Example").unwrap();
        fs::write(root.join("settings.ini"), "toggle_key=Ctrl+F6").unwrap();
        fs::write(
            root.join("tracker.luau"),
            "if is_key_pressed('F7') then print('static scan only') end",
        )
        .unwrap();
        let report = stage_report(root);
        assert!(report.complete);
        assert!(report.groups.is_empty());
        assert_eq!(
            report
                .actions
                .iter()
                .filter(|a| a.active)
                .map(|a| a.chord.as_str())
                .collect::<Vec<_>>(),
            ["Ctrl+F6", "F7"]
        );
    }

    #[test]
    fn staged_keyboard_scans_use_expanded_keys_without_linked_app_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        fs::write(root.join("settings.ini"), "toggle_key=Ctrl+G").unwrap();
        let report = stage_report(root);
        assert_eq!(report.actions.len(), 1);
        assert_eq!(report.actions[0].chord, "Ctrl+G");
    }

    #[test]
    fn modifier_flags_are_not_digit_assignments() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for key in ["F7", "1"] {
            let settings = format!("[keys]\nctrl=1\nshift=0\nalt=0\nkey={key}");
            fs::write(root.join("settings.ini"), settings).unwrap();
            let report = stage_report(root.clone());
            assert_eq!(report.actions.len(), 1);
            assert_eq!(report.actions[0].chord, format!("Ctrl+{key}"));
        }
    }

    #[test]
    fn only_live_overlaps_with_other_projects_are_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        fs::write(root.join("settings.cfg"), "toggle_key=Ctrl+F6").unwrap();
        let staged = stage_report(root);
        let mut installed = staged.clone();
        let configured = installed.actions[0].clone();
        let mut other = configured.clone();
        other.project = Some("https://github.com/other/Mod".into());
        let mut mirror = configured.clone();
        mirror.project = Some("https://github.com/Me/Mirror/releases".into());
        let mut catalog = configured.clone();
        catalog.project = Some("source:project".into());
        let mut distinct_context = other.clone();
        distinct_context.context = "menu";
        let mut distinct_modifier = other.clone();
        distinct_modifier.chord = "Shift+F6".into();
        let mut inactive = other.clone();
        inactive.active = false;
        let mut loose = other.clone();
        loose.confidence = "uncertain";
        let mut alternate = other.clone();
        alternate.key = 7;
        alternate.chord = "F7".into();
        alternate.alternate = Some("Ctrl+F6".into());
        installed.actions = vec![
            other,
            mirror,
            catalog,
            distinct_context,
            distinct_modifier,
            inactive,
            loose,
            alternate,
        ];
        let links = [RepositoryLinks {
            primary_url: "https://git.gtahub.st/me/project".into(),
            fallback_url: Some("https://github.com/me/mirror".into()),
            installer_url: None,
        }];
        let mut staged = staged;
        staged.actions[0].context = "gameplay";
        let report = overlaps(
            &staged,
            &installed,
            "source:project",
            Some("https://git.gtahub.st/me/project"),
            &links,
        );
        assert!(report.complete);
        assert_eq!(
            report.warnings.iter().map(|w| w.kind).collect::<Vec<_>>(),
            ["conflict", "possible", "possible"]
        );
        assert_eq!(
            report.warnings[0].staged.path.as_deref(),
            Some("settings.cfg")
        );
        assert_eq!(installed.actions.len(), 8);
        assert_eq!(staged.actions.len(), 1);
    }
}
