//! Per-game review decisions are observations. They never grant file ownership.
use super::*;
use crate::catalog::Catalog;

#[derive(Default, Debug, Clone, Deserialize, Serialize)]
pub struct ReviewDecision {
    pub project: String,
    pub issue: String,
    pub stamp: String,
    pub action: String,
    pub version: Option<String>,
    pub at: String,
    #[serde(default)]
    pub release: Option<String>,
    #[serde(default)]
    pub files: BTreeMap<String, Option<String>>,
    #[serde(default)]
    pub application: Option<(String, String)>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ReviewBook {
    pub revision: u64,
    pub decisions: Vec<ReviewDecision>,
}
#[derive(Debug, Clone, Serialize)]
pub struct ProjectReview {
    pub project: String,
    pub version: Option<String>,
    pub verified_version: bool,
    pub source: String,
    pub files: Vec<InstallFile>,
    pub incomplete: bool,
}
#[derive(Deserialize)]
pub struct Request {
    pub revision: u64,
    pub decision: ReviewDecision,
    pub fingerprint: String,
    pub catalog_key: Option<String>,
    pub latest: Option<crate::model::ModVersion>,
}
fn path(s: &Session, id: &str) -> PathBuf {
    s.dirs
        .home
        .join("project-reviews")
        .join(format!("{id}.json"))
}
pub(super) fn load(s: &Session, id: &str) -> Result<ReviewBook> {
    let p = path(s, id);
    match fs::symlink_metadata(&p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ReviewBook::default()),
        Ok(m) if m.len() <= 16 * 1024 * 1024 && plain(&p, false) => fs::read(p)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .ok_or_else(|| invalid("Cannot read project reviews. Preserve the existing record.")),
        _ => Err(invalid("Cannot open project reviews.")),
    }
}

pub fn save(s: &Session, id: &str, catalog: &Catalog, request: Request) -> Result<()> {
    let scope = Scope::active(s, id)?;
    crate::locations::require(s, id, &request.fingerprint)?;
    let mut book = load(s, id)?;
    let mut d = request.decision;
    if request.revision != book.revision
        || d.files.len() > 2048
        || d.issue.len() > 300
        || d.stamp.len() > 512
        || d.project.is_empty()
        || d.project.len() > 1024
        || d.release.as_ref().is_some_and(|x| x.len() > 2048)
        || d.version.as_deref().is_some_and(|v| {
            v.trim().is_empty() || v.len() > 160 || v.chars().any(char::is_control)
        })
        || !matches!(
            d.action.as_str(),
            "confirm" | "modified" | "version" | "identify" | "review" | "reopen" | "revoke"
        )
    {
        return Err(invalid("Review changed or invalid. Rescan before saving."));
    }
    if let Some(k) = &request.catalog_key {
        let entry = catalog
            .get(k)
            .ok_or_else(|| invalid("Project changed. Refresh the catalog."))?;
        if entry.entry.latest() != request.latest.as_ref()
            || key(&s.config.repositories(), &entry.entry.homepage) != d.project && k != &d.project
        {
            return Err(invalid("Release changed. Refresh the catalog."));
        }
        if d.action == "confirm"
            && (entry
                .entry
                .latest()
                .is_none_or(|v| Some(&v.version) != d.version.as_ref())
                || catalog
                    .problems
                    .iter()
                    .any(|p| p.source_id == entry.source_id))
        {
            return Err(invalid("Refresh the latest release before confirming."));
        }
    } else if d.action == "confirm" {
        return Err(invalid("Refresh the latest release before confirming."));
    }
    if let Some((app, hash)) = &d.application {
        crate::applications::check_review(s, &d.project, app, hash)?;
    }
    for (token, expected) in &d.files {
        let ok = match expected {
            Some(want) => hash(&scope, token).is_some_and(|(got, _)| &got == want),
            None => absent(&scope, token),
        };
        if !ok {
            return Err(invalid("Files changed. Rescan before saving."));
        }
    }
    d.at = now();
    book.decisions.insert(0, d);
    book.revision += 1;
    if serde_json::to_vec(&book).map_or(true, |v| v.len() > 14 * 1024 * 1024) {
        return Err(invalid("Project review history is full."));
    }
    write_json_atomic(&path(s, id), &book)
}

fn required(f: &InstallFile) -> bool {
    let lower = f.path.to_lowercase();
    !matches!(f.change.as_str(), "removed" | "moved")
        && (binary(&lower)
            || lower.starts_with("{game}/pack/wardrobe")
            || lower.ends_with(".rpf")
            || lower.ends_with(".pak"))
}
// VISE preserves disabled plugins in this exact sibling directory.
fn disabled_vise_plugin(path: &str) -> Option<String> {
    let (folder, name) = path.rsplit_once('/')?;
    (folder.eq_ignore_ascii_case("{exe}/plugins") && name.to_lowercase().ends_with(".asi"))
        .then(|| format!("{folder}/.disabled/{name}"))
}

pub(super) fn inspect(
    scope: &Scope,
    report: &mut InstallationReport,
    checked: &mut BTreeMap<String, Option<String>>,
    links: &[RepositoryLinks],
) {
    let mut seen = BTreeSet::new();
    for r in report
        .findings
        .iter()
        .filter(|r| !r.source.starts_with("Package receipt"))
        .chain(
            report
                .history
                .iter()
                .filter(|r| r.confidence == "verified" && r.current != "superseded"),
        )
        .chain(
            report
                .findings
                .iter()
                .filter(|r| r.source.starts_with("Package receipt")),
        )
    {
        let Some(url) = &r.project else { continue };
        let id = key(links, url);
        let vise_manifest = r.source.starts_with(".vise-install-manifest.json");
        let mut files = Vec::new();
        let mut paths = BTreeSet::new();
        let mut incomplete = r.warnings.iter().any(|w| w.contains("inaccessible"));
        for f in r.files.iter().filter(|f| required(f)) {
            let Some(expected) = (if matches!(f.change.as_str(), "modified" | "missing")
                && r.recorded_at.is_none()
            {
                f.previous_sha256.as_ref()
            } else {
                f.sha256.as_ref()
            }) else {
                continue;
            };
            let mut path = f.path.clone();
            let mut from = None;
            let mut got = actual(scope, &path, checked);
            if vise_manifest
                && got.is_none()
                && absent(scope, &path)
                && let Some(target) = disabled_vise_plugin(&path)
                && !absent(scope, &target)
            {
                from = Some(std::mem::replace(&mut path, target));
                got = actual(scope, &path, checked);
            }
            if !paths.insert(path.to_lowercase()) {
                continue;
            }
            let disabled =
                vise_manifest && path.to_lowercase().starts_with("{exe}/plugins/.disabled/");
            let status = match got.as_ref() {
                Some(g) if g == expected && disabled => "disabled",
                Some(g) if g == expected => "verified",
                Some(_) => "modified",
                None if absent(scope, &path) => "missing",
                None => {
                    incomplete = true;
                    "unreadable"
                }
            };
            files.push(InstallFile {
                path,
                from,
                sha256: got,
                previous_sha256: Some(expected.clone()),
                shared: f.shared || common(&f.path),
                change: status.into(),
                ..Default::default()
            })
        }
        if files.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        report.checks.push(ProjectReview {
            project: id,
            version: r.version.clone(),
            verified_version: r.version.is_some()
                && r.confidence == "verified"
                && (r.recorded_at.is_none() || r.current == "current"),
            source: r.source.clone(),
            files,
            incomplete,
        })
    }
}

/// Same bytes can legitimately survive a reinstall. Reuse only verified evidence for this
/// exact release and check the selected package, independently of watcher events.
pub(super) fn unchanged(s: &Session, r: &mut Record, report: &InstallationReport) {
    if !r.files.is_empty()
        || r.version.is_none()
        || r.previous_version != r.version
        || !r.warnings.is_empty()
    {
        return;
    }
    let k = project_key(r, &s.config.repositories());
    let Some(check) = report
        .checks
        .iter()
        .find(|c| c.project == k && c.version == r.version && !c.incomplete)
    else {
        return;
    };
    if check.files.iter().any(|f| f.change != "verified")
        || !check.files.iter().any(|f| !f.shared && binary(&f.path))
    {
        return;
    }
    if let Some(pkg) = &r.package_id {
        let Some(p) = s
            .packages()
            .into_iter()
            .find(|p| &p.id == pkg && Some(&p.version) == r.version.as_ref())
        else {
            return;
        };
        if p.payloads.is_empty()
            || p.payloads
                .iter()
                .filter(|(name, _)| binary(name) && !common(name))
                .any(|(name, h)| {
                    !check.files.iter().any(|f| {
                        f.path
                            .rsplit('/')
                            .next()
                            .unwrap_or("")
                            .eq_ignore_ascii_case(name.rsplit('/').next().unwrap_or(""))
                            && f.sha256.as_ref() == Some(h)
                    })
                })
        {
            return;
        }
    }
    r.files = check
        .files
        .iter()
        .filter(|f| !f.shared)
        .map(|f| InstallFile {
            selected: true,
            change: "present".into(),
            ..f.clone()
        })
        .collect();
    r.verification_files = r.files.iter().map(|f| f.path.clone()).collect();
    r.confidence = "verified".into();
    r.source = "Verified reinstall".into();
}
