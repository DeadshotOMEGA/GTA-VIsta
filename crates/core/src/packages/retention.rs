//! Prune only files that still match a VIsta receipt after saving a tracked installation.
use super::*;
use crate::{
    config::{Install, MAX_RELEASE_RETENTION},
    installation::{self, Record},
    model::release_number,
    repositories::RepositoryLinks,
};

#[derive(Debug, Default, Serialize)]
pub struct RetentionReport {
    pub removed_versions: Vec<String>,
    pub reclaimed_bytes: u64,
    pub warnings: Vec<String>,
}

#[derive(Default)]
struct Uses {
    ids: BTreeSet<String>,
    versions: BTreeSet<String>,
    keys: BTreeSet<(String, String)>,
    payloads: BTreeMap<String, BTreeSet<Option<String>>>,
    unknown: bool,
}

fn canonical(links: &[RepositoryLinks], url: &str) -> Option<String> {
    let url = Repo::source_page(url)?.web();
    Some(RepositoryLinks::primary_for(links, &url).to_lowercase())
}

impl Uses {
    fn version(&mut self, version: Option<&str>) {
        match version {
            Some(v) => {
                self.versions.insert(v.to_owned());
            }
            None => self.unknown = true,
        }
    }

    fn retains(&self, r: &Receipt) -> bool {
        self.unknown
            || self.ids.contains(&r.info.id)
            || self.versions.contains(&r.info.version)
            || self
                .keys
                .contains(&(r.info.key.clone(), r.info.version.clone()))
            || self.has_installed_payload(&r.payloads)
    }

    fn has_installed_payload(&self, payloads: &BTreeMap<String, String>) -> bool {
        payloads.iter().any(|(path, hash)| {
            let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
            self.payloads
                .get(&name)
                .is_some_and(|found| found.contains(&None) || found.contains(&Some(hash.clone())))
        })
    }
}

fn in_use(s: &Session, record: &Record, project: &str, links: &[RepositoryLinks]) -> Result<Uses> {
    let mut uses = Uses::default();
    // A recorded tag can be reused by the author. Without a reliable identity
    // for every installation, preserve every copy of the reported tag.
    uses.version(record.version.as_deref());
    uses.ids.extend(record.package_id.clone());
    uses.ids.extend(s.pending_stage().keys().cloned());
    for reference in crate::applications::retention_references(s)? {
        if canonical(links, &reference.project).as_deref() == Some(project) {
            uses.ids.extend(reference.receipt);
            uses.version(reference.version.as_deref());
        }
    }
    let catalog = Catalog {
        builds: s.builds_offline(),
        mods: vec![],
        problems: vec![],
        offline: true,
        generated: None,
    };
    for game in &s.config.installs {
        if Install::id_for(&game.exe) != game.id {
            return Err(Error::Invalid(
                "A configured game could not be verified.".into(),
            ));
        }
        if let Some(h) = installation::previous(s, &game.id)?
            .into_iter()
            .find(|h| installation::project_key(h, links) == project)
        {
            uses.ids.extend(h.package_id);
            uses.version(h.version.as_deref());
        }
        let target = s.target(&catalog.builds, Some(&game.id))?;
        uses.keys.extend(
            s.engine
                .state(target)?
                .mods
                .into_values()
                .map(|installed| (installed.key, installed.version)),
        );
        for file in s.manage_scan(target, &catalog)? {
            if let Some(link) = file.project_link.or(file.link)
                && canonical(links, &link.url).as_deref() == Some(project)
            {
                uses.version(
                    link.version
                        .as_deref()
                        .or(file.installed_version.as_deref()),
                );
            }
            uses.payloads
                .entry(file.name.to_lowercase())
                .or_default()
                .insert(file.sha256);
        }
    }
    Ok(uses)
}

/// Retention treats a same-tag replacement as a separate release. Download and
/// stage copies share a receipt, and equivalent mirrors share version and digest.
fn order(groups: &mut [Vec<&Receipt>]) {
    let numbered = groups
        .iter()
        .all(|group| release_number(&group[0].info.version).is_some());
    let date = |value: Option<&str>| {
        value
            .and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok())
            .map(|d| d.timestamp_millis())
    };
    let recency = |r: &Receipt| {
        let published = r.info.identity.as_ref().and_then(|i| {
            i.uploaded
                .as_deref()
                .and_then(|d| date(Some(d)))
                .or_else(|| date(i.published.as_deref()))
        });
        let downloaded = date(Some(&r.info.downloaded_at));
        (published.or(downloaded), downloaded)
    };
    groups.sort_by_cached_key(|group| {
        std::cmp::Reverse((
            numbered.then(|| release_number(&group[0].info.version)),
            group.iter().map(|r| recency(r)).max(),
            (&group[0].info.version, &group[0].info.digest),
        ))
    });
}

fn found(path: &Path) -> bool {
    // Unreadable folders still count as a copy. The preflight will keep them.
    !path
        .symlink_metadata()
        .is_err_and(|err| err.kind() == std::io::ErrorKind::NotFound)
}

fn path_id(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

struct CheckedFile {
    path: PathBuf,
    size: u64,
    modified: std::time::SystemTime,
}

#[derive(Default)]
struct Deletion {
    files: Vec<CheckedFile>,
    directories: Vec<PathBuf>,
}

impl Deletion {
    fn tree(
        &mut self,
        dir: &Path,
        relative: &str,
        expected: &BTreeMap<String, (u64, &str)>,
    ) -> std::io::Result<()> {
        if !plain(dir, true) {
            return Err(std::io::Error::other("a folder changed or is a link"));
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name
                .to_str()
                .ok_or_else(|| std::io::Error::other("the folder contains an unknown filename"))?;
            let key = if relative.is_empty() {
                name.to_owned()
            } else {
                format!("{relative}/{name}")
            };
            let path = entry.path();
            let before = fs::symlink_metadata(&path)?;
            if linked(&before) {
                return Err(std::io::Error::other(
                    "the folder contains a link or junction",
                ));
            }
            if before.is_dir() {
                let prefix = format!("{key}/");
                let child = expected.range(prefix.clone()..).next();
                if child.is_some_and(|(file, _)| file.starts_with(&prefix)) {
                    self.tree(&path, &key, expected)?;
                    continue;
                }
            }
            let Some((size, digest)) = expected.get(&key) else {
                return Err(std::io::Error::other(
                    "the folder contains files added outside VIsta",
                ));
            };
            let modified = before.modified()?;
            if !before.is_file()
                || before.len() != *size
                || !sha256_file(&path).is_ok_and(|actual| actual.eq_ignore_ascii_case(digest))
                || !unchanged(&path, *size, modified)
            {
                return Err(std::io::Error::other(
                    "a package file changed or could not be verified",
                ));
            }
            self.files.push(CheckedFile {
                path,
                size: *size,
                modified,
            });
        }
        self.directories.push(dir.to_owned());
        Ok(())
    }

    fn copy(
        &mut self,
        s: &Session,
        r: &Receipt,
        dir: &Path,
        kind: Folder,
        claims: &BTreeMap<String, usize>,
    ) -> std::io::Result<()> {
        if !found(dir) {
            return Ok(());
        }
        let expected_id = sha256_bytes(
            format!(
                "{}\0{}\0{}\0{}",
                r.info.key, r.info.version, r.info.url, r.info.digest
            )
            .as_bytes(),
        );
        if r.info.id != expected_id
            || archive::single_name(&r.info.url).ok().as_ref() != Some(&r.info.filename)
        {
            return Err(std::io::Error::other(
                "the package receipt could not be verified",
            ));
        }
        let root = folder_path(&s.dirs, &s.config, kind);
        let valid = || {
            let name = dir.file_name()?.to_str()?;
            if !name.starts_with("VIsta-")
                || !dir.is_absolute()
                || dir
                    .components()
                    .any(|c| c == std::path::Component::ParentDir)
                || check_relative(name).is_err()
                || claims.get(&path_id(dir)) != Some(&1)
            {
                return None;
            }
            let root_key = validate_root(s, &root).ok()?;
            let parent = validate_root(s, dir.parent()?).ok()?;
            if !plain(dir, true) || root_key != parent || path_key(dir).ok()?.parent()? != root_key
            {
                return None;
            }
            if crate::applications::check_location(s, &root, false).is_err() {
                return None;
            }
            for other in [Folder::Downloads, Folder::Staging, Folder::Applications] {
                if std::mem::discriminant(&other) != std::mem::discriminant(&kind)
                    && overlaps(
                        &root_key,
                        &path_key(&folder_path(&s.dirs, &s.config, other)).ok()?,
                    )
                {
                    return None;
                }
            }
            Some(())
        };
        if valid().is_none() {
            return Err(std::io::Error::other(
                "the package folder is shared or outside current VIsta storage",
            ));
        }
        let expected = match kind {
            Folder::Downloads => {
                let name = &r.info.filename;
                if check_relative(name).is_err() || name.contains(['/', '\\']) {
                    return Err(std::io::Error::other(
                        "the receipt names an unsafe download",
                    ));
                }
                BTreeMap::from([(name.clone(), (r.size, r.info.digest.as_str()))])
            }
            Folder::Staging => r
                .entries
                .iter()
                .map(|e| {
                    r.tree
                        .get(&e.path)
                        .map(|hash| (e.path.clone(), (e.size, hash.as_str())))
                        .ok_or_else(|| std::io::Error::other("the stage has no complete receipt"))
                })
                .collect::<std::io::Result<BTreeMap<_, _>>>()?,
            Folder::Applications => return Err(std::io::Error::other("not a package folder")),
        };
        if expected.is_empty() {
            return Err(std::io::Error::other(
                "the receipt has no verified package files",
            ));
        }
        let before = self.files.len();
        self.tree(dir, "", &expected)?;
        if self.files.len() - before != expected.len() {
            return Err(std::io::Error::other("the package folder is incomplete"));
        }
        Ok(())
    }

    fn remove(self, report: &mut RetentionReport) -> std::io::Result<()> {
        for file in self.files {
            if !unchanged(&file.path, file.size, file.modified) {
                return Err(std::io::Error::other("a file changed during cleanup"));
            }
            fs::remove_file(&file.path)?;
            report.reclaimed_bytes = report.reclaimed_bytes.saturating_add(file.size);
        }
        for directory in self.directories {
            if !safe_ancestors(&directory) || !plain(&directory, true) {
                return Err(std::io::Error::other("a folder changed during cleanup"));
            }
            // Non-recursive: an unexpected file added during cleanup is preserved.
            fs::remove_dir(&directory)?;
        }
        Ok(())
    }
}

fn safe_ancestors(path: &Path) -> bool {
    path.ancestors().skip(1).all(|p| plain(p, true))
}

fn unchanged(path: &Path, size: u64, modified: std::time::SystemTime) -> bool {
    safe_ancestors(path)
        && fs::symlink_metadata(path).is_ok_and(|m| {
            !linked(&m) && m.is_file() && m.len() == size && m.modified().ok() == Some(modified)
        })
}

impl Session {
    pub fn remove_uninstalled_project(
        &mut self,
        catalog: &Catalog,
        source_id: Option<&str>,
        package_id: Option<&str>,
    ) -> Result<RetentionReport> {
        let links = self.config.repositories();
        let project_of = |url: &str| canonical(&links, url);
        let source_project = source_id
            .map(|id| {
                self.config
                    .sources
                    .iter()
                    .find(|s| s.id == id)
                    .and_then(|s| s.repository())
                    .and_then(|repo| project_of(&repo.web()))
                    .ok_or_else(|| {
                        Error::Invalid("This source is no longer available for removal.".into())
                    })
            })
            .transpose()?;
        let dir = records_dir(&self.dirs);
        if found(&dir) && (!safe_ancestors(&dir) || !plain(&dir, true)) {
            return Err(Error::Invalid(
                "Could not verify the package receipts folder.".into(),
            ));
        }
        let records = receipts(&self.dirs);
        let selected = package_id
            .map(|id| {
                records.iter().find(|r| r.info.id == id).ok_or_else(|| {
                    Error::Invalid("The selected package is no longer available.".into())
                })
            })
            .transpose()?;
        let package_project = selected
            .and_then(|r| r.info.project.as_deref())
            .and_then(project_of);
        if source_project.is_some() && selected.is_some() && source_project != package_project {
            return Err(Error::Invalid(
                "The selected source and package no longer match.".into(),
            ));
        }
        let project = source_project.or(package_project);
        if project.is_none() && selected.is_none() {
            return Err(Error::Invalid(
                "Select a source or saved package to remove.".into(),
            ));
        }
        let matches_project = |url: &str| {
            project
                .as_ref()
                .is_some_and(|id| project_of(url).as_ref() == Some(id))
        };
        let matches_receipt = |r: &Receipt| match &project {
            Some(_) => r.info.project.as_deref().is_some_and(matches_project),
            None => selected.is_some_and(|s| {
                r.info.key == s.info.key && r.info.project.as_deref().and_then(project_of).is_none()
            }),
        };
        let source_keys: BTreeSet<_> = self
            .config
            .sources
            .iter()
            .filter_map(|s| {
                let repo = s.repository()?;
                matches_project(&repo.web()).then_some(s.id.as_str())
            })
            .collect();
        let keys: BTreeSet<_> = records
            .iter()
            .filter(|r| matches_receipt(r))
            .map(|r| r.info.key.as_str())
            .chain(
                catalog
                    .mods
                    .iter()
                    .filter(|m| matches_project(&m.entry.homepage))
                    .map(|m| m.key.as_str()),
            )
            .collect();
        let matches_key = |key: &str| {
            keys.contains(key)
                || key
                    .split_once('/')
                    .is_some_and(|(source, _)| source_keys.contains(source))
        };
        let installed = || {
            Error::Conflict("The project has installation evidence. Remove its installation before deleting this card.".into())
        };
        if crate::applications::retention_references(self)?
            .iter()
            .any(|r| matches_project(&r.project))
        {
            return Err(installed());
        }
        let builds = self.builds_offline();
        for game in &self.config.installs {
            let target = self.target(&builds, Some(&game.id))?;
            let state = self.engine.state(target)?;
            if state.mods.keys().any(|k| matches_key(k))
                || self
                    .package_versions_for_target(target)?
                    .keys()
                    .any(|k| matches_key(k))
            {
                return Err(installed());
            }
            let observed = crate::inventory::observe(self, target, &state)?;
            if let Some(warning) = observed.warnings.iter().find(|w| {
                !matches!(
                    w.as_str(),
                    "launch-options.json" | "reviewed-conflicts" | "Comparison limit"
                )
            }) {
                return Err(Error::Conflict(format!(
                    "A game scan is incomplete at {warning}. Resolve its scan warnings before removing this project."
                )));
            }
            let rows = self.manage_inventory(target, catalog, &observed)?;
            if project.is_none() {
                let mut uses = Uses::default();
                for file in &rows {
                    uses.payloads
                        .entry(file.name.to_lowercase())
                        .or_default()
                        .insert(file.sha256.clone());
                }
                if records.iter().filter(|r| matches_receipt(r)).any(|r| {
                    uses.has_installed_payload(&r.payloads)
                        || uses
                            .payloads
                            .get(&r.info.filename.to_lowercase())
                            .is_some_and(|hashes| {
                                hashes.contains(&None)
                                    || hashes.contains(&Some(r.info.digest.clone()))
                            })
                }) {
                    return Err(installed());
                }
            }
            if rows.iter().any(|f| {
                f.project_link
                    .as_ref()
                    .or(f.link.as_ref())
                    .is_some_and(|l| matches_project(&l.url))
                    || f.candidates.iter().any(|c| matches_project(&c.url))
            }) {
                return Err(installed());
            }
            let report = installation::report_for_target(self, target, &rows)?;
            if !report.warnings.is_empty() {
                return Err(Error::Conflict(
                    "Could not verify a game's installation records.".into(),
                ));
            }
            if report.findings.iter().any(|r| {
                r.confidence == "verified" && r.project.as_deref().is_some_and(matches_project)
            }) || report.history.iter().any(|r| {
                matches!(r.current.as_str(), "current" | "partial" | "changed")
                    && r.project.as_deref().is_some_and(matches_project)
            }) {
                return Err(installed());
            }
        }
        let report = self.clear_matching_packages(&records, |r| matches_receipt(r));
        if report.warnings.is_empty() && project.is_some() {
            let old = self.config.sources.clone();
            self.config.sources.retain(|s| {
                !s.repository()
                    .is_some_and(|repo| matches_project(&repo.web()))
            });
            if self.config.sources.len() != old.len()
                && let Err(error) = self.save()
            {
                self.config.sources = old;
                return Err(error);
            }
        }
        Ok(report)
    }

    pub fn clear_project_packages(&self, id: &str) -> Result<RetentionReport> {
        let dir = records_dir(&self.dirs);
        if !safe_ancestors(&dir) || !plain(&dir, true) {
            return Err(Error::Invalid(
                "Could not verify the package receipts folder.".into(),
            ));
        }
        let records = receipts(&self.dirs);
        let selected = records
            .iter()
            .find(|r| r.info.id == id)
            .ok_or_else(|| Error::Invalid("The selected package is no longer available.".into()))?;
        let links = self.config.repositories();
        let project = |r: &Receipt| {
            r.info
                .project
                .as_deref()
                .and_then(|url| canonical(&links, url))
        };
        let target = project(selected);
        Ok(self.clear_matching_packages(&records, |r| match &target {
            Some(project_id) => project(r).as_ref() == Some(project_id),
            None => r.info.key == selected.info.key && project(r).is_none(),
        }))
    }

    fn clear_matching_packages(
        &self,
        records: &[Receipt],
        matches: impl Fn(&Receipt) -> bool,
    ) -> RetentionReport {
        let mut claims = BTreeMap::new();
        for receipt in records {
            for path in std::iter::once(&receipt.download).chain(&receipt.stage) {
                *claims.entry(path_id(path)).or_default() += 1;
            }
        }
        let mut report = RetentionReport::default();
        let pending = self.pending_stage();
        for receipt in records.iter().filter(|r| matches(r)) {
            let version = &receipt.info.version;
            if pending.contains_key(&receipt.info.id) {
                report
                    .warnings
                    .push(format!("{version}: a staging decision is pending."));
                continue;
            }
            let mut failed = false;
            for (kind, path) in std::iter::once((Folder::Downloads, &receipt.download))
                .chain(receipt.stage.iter().map(|path| (Folder::Staging, path)))
                .filter(|(_, path)| found(path))
            {
                let mut deletion = Deletion::default();
                if let Err(error) = deletion
                    .copy(self, receipt, path, kind, &claims)
                    .and_then(|()| deletion.remove(&mut report))
                {
                    failed = true;
                    report
                        .warnings
                        .push(format!("{version}: {}", redact(&error.to_string())));
                }
            }
            if !failed {
                report.removed_versions.push(version.clone());
            }
        }
        report
    }

    pub(crate) fn retain_installed_releases(&self, record: &Record) -> RetentionReport {
        let mut report = RetentionReport::default();
        let limit = self.config.release_retention;
        if limit == 0 || limit > MAX_RELEASE_RETENTION || record.version.is_none() {
            return report;
        }
        let links = self.config.repositories();
        let Some(project) = record.project.as_deref().and_then(|p| canonical(&links, p)) else {
            return report;
        };
        let receipt_dir = records_dir(&self.dirs);
        if !found(&receipt_dir) {
            return report;
        }
        if !safe_ancestors(&receipt_dir) || !plain(&receipt_dir, true) {
            report.warnings.push(
                "The package receipts folder could not be verified. Cleanup was skipped.".into(),
            );
            return report;
        }
        let records = receipts(&self.dirs);
        let mut groups = BTreeMap::<_, Vec<&Receipt>>::new();
        let mut claims = BTreeMap::new();
        for r in &records {
            for path in std::iter::once(&r.download).chain(&r.stage) {
                *claims.entry(path_id(path)).or_default() += 1;
            }
            if r.info
                .project
                .as_deref()
                .and_then(|p| canonical(&links, p))
                .as_deref()
                == Some(project.as_str())
                && (found(&r.download) || r.stage.as_deref().is_some_and(found))
            {
                groups
                    .entry((&r.info.version, &r.info.digest))
                    .or_default()
                    .push(r);
            }
        }
        if groups.len() <= usize::from(limit) {
            return report;
        }
        if let Some(id) = &record.package_id
            && !records.iter().any(|r| {
                r.info.id == *id
                    && Some(&r.info.version) == record.version.as_ref()
                    && r.info
                        .project
                        .as_deref()
                        .and_then(|p| canonical(&links, p))
                        .as_deref()
                        == Some(project.as_str())
            })
        {
            report.warnings.push(
                "The saved release differs from the staged package. Cleanup was skipped.".into(),
            );
            return report;
        }
        let uses = match in_use(self, record, &project, &links) {
            Ok(uses) => uses,
            Err(e) => {
                report.warnings.push(format!(
                    "Could not check releases in use. {}",
                    redact(&e.to_string())
                ));
                return report;
            }
        };
        let mut ordered: Vec<_> = groups.into_values().collect();
        order(&mut ordered);
        for group in ordered.into_iter().skip(usize::from(limit)) {
            if group.iter().any(|r| uses.retains(r)) {
                continue;
            }
            let mut deletion = Deletion::default();
            let version = &group[0].info.version;
            let planned = group.iter().try_for_each(|r| {
                deletion.copy(self, r, &r.download, Folder::Downloads, &claims)?;
                if let Some(stage) = &r.stage {
                    deletion.copy(self, r, stage, Folder::Staging, &claims)?;
                }
                Ok(())
            });
            if let Err(e) = planned.and_then(|()| deletion.remove(&mut report)) {
                report
                    .warnings
                    .push(format!("{version}: {}", redact(&e.to_string())));
            } else {
                report.removed_versions.push(version.clone());
            }
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_installed_dll_protects_both_releases() {
        let mut uses = Uses::default();
        uses.payloads
            .insert("shared.dll".into(), BTreeSet::from([Some("same".into())]));
        for digest in ["old", "new"] {
            let mut files = BTreeMap::from([("mods/Main.dll".into(), digest.into())]);
            assert!(!uses.has_installed_payload(&files));
            files.insert("mods/Shared.dll".into(), "same".into());
            assert!(uses.has_installed_payload(&files));
        }
    }
}
