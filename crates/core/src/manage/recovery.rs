//! Recover reviewed metadata only. No filesystem operations in game directories.
use super::*;
use crate::{
    crypto::sha256_bytes,
    frameworks::{self, FrameworkReport},
    inventory::{Inventory, InventoryFile},
    locations,
};

#[derive(Debug, Serialize)]
pub struct Distribution {
    component: String,
    path: String,
    project: String,
    release: String,
    entry: String,
}
#[derive(Debug, Serialize)]
pub struct Repair {
    pub id: String,
    pub project: String,
    pub old: String,
    pub new: String,
    loader: String,
    version: Option<String>,
    sha256: String,
    reason: &'static str,
}
fn stale() -> Error {
    Error::Invalid("The game, files or links changed. Rescan and review again.".into())
}
fn stamp(v: impl Serialize) -> Result<String> {
    Ok(sha256_bytes(&serde_json::to_vec(&v).map_err(|_| stale())?))
}
fn saved(s: &Session, i: &Install) -> Result<Matches> {
    read_matches(&matches_path(&s.dirs, i)?, &i.id)
}
fn canon(s: &Session, u: &str) -> String {
    RepositoryLinks::primary_for(&s.config.repositories(), u).to_ascii_lowercase()
}
fn claims(m: &Matches) -> BTreeMap<String, (&str, &ModLink)> {
    let mut rows: BTreeMap<_, _> = m
        .links
        .iter()
        .map(|(k, v)| (k.clone(), (v.sha256.as_str(), &v.link)))
        .collect();
    for group in &m.projects {
        for (k, h) in &group.files {
            rows.insert(k.clone(), (h.as_str(), &group.link));
        }
    }
    rows
}
fn unique<'a>(inv: &'a Inventory, sha: &str) -> Option<&'a InventoryFile> {
    let mut it = inv
        .files
        .iter()
        .filter(|f| f.sha256.as_deref() == Some(sha) && f.eligible);
    let f = it.next()?;
    (it.next().is_none()
        && f.linkable
        && f.owner.is_none()
        && !inv.conflicts.iter().any(|c| c.a == f.path || c.b == f.path)
        && matches!(f.role, "plugin" | "script")
        && !["uikit", "vise", "scripthook", "vicehook", "kerosene"]
            .iter()
            .any(|n| f.name.to_lowercase().contains(n)))
    .then_some(f)
}
fn same_project(s: &Session, f: &InventoryFile, url: &str) -> bool {
    f.project
        .as_deref()
        .is_none_or(|p| canon(s, p) == canon(s, url))
}
pub(crate) fn enrich(s: &Session, t: Target, r: &mut FrameworkReport) -> Result<()> {
    let receipts = payload_matches(&s.dirs);
    for c in &r.components {
        let Some(f) = r
            .inventory
            .files
            .iter()
            .find(|f| Some(&f.path) == c.path.as_ref())
        else {
            continue;
        };
        for hit in &receipts {
            let Some(project) = &hit.project else {
                continue;
            };
            if f.sha256.as_ref() == Some(&hit.sha256)
                && f.name.eq_ignore_ascii_case(&hit.filename)
                && (matches!(c.id.as_str(), "shvi" | "uikit")
                    || !c
                        .project
                        .as_ref()
                        .is_some_and(|u| canon(s, u) == canon(s, project)))
            {
                r.distributions.push(Distribution {
                    component: c.id.clone(),
                    path: f.path.clone(),
                    project: project.clone(),
                    release: hit.version.clone(),
                    entry: hit.entry.clone(),
                });
            }
        }
    }
    if !r.inventory.warnings.is_empty() {
        return Ok(());
    }
    let m = saved(s, t.install)?;
    let claimed = claims(&m);
    let inv = &r.inventory;
    for (old, &(sha, link)) in &claimed {
        let Ok(path) = TokenPath::parse(old) else {
            continue;
        };
        let prev = path.resolve(&t.roots());
        if !matches!(prev.try_exists(), Ok(false)) {
            continue;
        }
        if !matches!(off_path(&prev).try_exists(), Ok(false))
            || inv.files.iter().any(|f| f.path.eq_ignore_ascii_case(old))
        {
            continue;
        }
        let Some(f) = unique(inv, sha) else { continue };
        let key = f.path.to_lowercase();
        let u = canon(s, &link.url);
        if !path.file_name().eq_ignore_ascii_case(&f.name)
            || claimed.contains_key(&key)
            || !same_project(s, f, &u)
            || claimed.values().filter(|(h, _)| *h == sha).count() != 1
            || m.links
                .get(old)
                .is_some_and(|e| e.sha256 != sha || canon(s, &e.link.url) != u)
            || m.projects
                .iter()
                .filter(|p| p.files.contains_key(old))
                .count()
                > 1
        {
            continue;
        }
        let tracker = u == "https://github.com/matotoru/lootgoblintracker"
            && f.name.eq_ignore_ascii_case("auto_tracker.asi")
            && f.loader == "shvi";
        let hits: BTreeSet<_> = receipts
            .iter()
            .filter(|h| h.sha256 == sha && f.name.eq_ignore_ascii_case(&h.filename))
            .filter_map(|h| h.project.as_deref().map(|a| canon(s, a)))
            .collect();
        if hits.len() > 1 || (!hits.is_empty() && !hits.contains(&u)) {
            continue;
        }
        if !tracker
            && (hits.is_empty()
                || !(old.starts_with("{exe}/plugins/") && f.loader == "vise"
                    || old.starts_with("{exe}/scripts/") && f.role == "script"
                    || old.starts_with("{mods}/") && f.loader == "native"))
        {
            continue;
        }
        let id = stamp((
            &m,
            &r.fingerprint,
            old,
            &f.path,
            sha,
            f.loader,
            &u,
            &f.version,
        ))?;
        r.repairs.push(Repair {
            id,
            old: old.clone(),
            new: f.path.clone(),
            sha256: sha.into(),
            project: link.url.clone(),
            version: link.version.clone().or_else(|| f.version.clone()),
            loader: f.loader.into(),
            reason: if tracker { "tracker" } else { "package" },
        });
    }
    Ok(())
}
pub fn repair(s: &Session, id: &str, token: &str, cat: &Catalog) -> Result<()> {
    let i = s.config.active_install().ok_or_else(stale)?;
    let m = &mut saved(s, i)?;
    let scan = frameworks::scan(s, id, Some(cat))?;
    let r = scan
        .repairs
        .iter()
        .find(|p| p.id == token)
        .ok_or_else(stale)?;
    if stamp(&m)? != stamp(saved(s, i)?)? {
        return Err(stale());
    }
    let key = r.new.to_lowercase();
    if let Some(mut record) = m.links.remove(&r.old) {
        record.path = TokenPath::parse(&r.new)?;
        m.links.insert(key.clone(), record);
    }
    for p in &mut m.projects {
        if let Some(h) = p.files.remove(&r.old) {
            p.files.insert(key.clone(), h);
        }
    }
    if let Some(v) = m.versions.get_mut(&r.old).and_then(|a| a.remove(&r.sha256)) {
        m.versions
            .entry(key)
            .or_default()
            .entry(r.sha256.clone())
            .or_insert(v);
    }
    locations::require(s, id, &scan.fingerprint)?;
    write_json_atomic(&matches_path(&s.dirs, i)?, m)
}

#[derive(Serialize)]
pub struct Comparison {
    pub previous: PathBuf,
    pub current: PathBuf,
    pub incomplete: bool,
    pub shared_game: bool,
    pub wardrobe: [bool; 2],
    pub groups: Vec<Group>,
}
#[derive(Serialize, Default)]
pub struct Group {
    pub project: Option<String>,
    pub files: Vec<Row>,
    pub packages: Vec<(String, String, crate::packages::Status)>,
    pub tier: u8,
    pub review: Option<String>,
}
#[derive(Serialize)]
pub struct Row {
    pub old: String,
    pub new: Option<String>,
    pub state: &'static str,
    pub version: Option<String>,
    pub restore: bool,
    #[serde(skip)]
    sha: String,
}
fn previous(s: &Session, old: &str, cat: &Catalog) -> Option<FrameworkReport> {
    let mut config = s.config.clone();
    config.active = Some(old.into());
    let temp = Session {
        dirs: s.dirs.clone(),
        config,
        engine: crate::engine::Engine::new(
            s.dirs.clone(),
            s.engine.http.clone(),
            s.engine.probe.clone(),
        ),
    };
    frameworks::scan(&temp, old, Some(cat)).ok()
}
fn tier(name: &str, role: &str) -> u8 {
    let name = name.to_lowercase();
    if name.contains("kerosene") {
        3
    } else if name.contains("vise") || name.contains("vicehook") {
        0
    } else if matches!(role, "runtime" | "framework") || name.contains("uikit") {
        1
    } else {
        2
    }
}
pub fn compare(s: &Session, id: &str, old: &str, cat: &Catalog) -> Result<Comparison> {
    let active = s
        .config
        .active_install()
        .filter(|i| i.id == id && old != id)
        .ok_or_else(stale)?;
    let before = s
        .config
        .installs
        .iter()
        .find(|i| i.id == old && i.build_id == active.build_id)
        .ok_or_else(stale)?;
    let a = saved(s, before)?;
    let b = saved(s, active)?;
    let old_links = claims(&a);
    let links = claims(&b);
    let reference = before
        .exe
        .is_file()
        .then(|| previous(s, old, cat))
        .flatten();
    let current = frameworks::scan(s, id, Some(cat))?;
    let inv = &current.inventory;
    let incomplete = !crate::frameworks::plain(&active.exe, false)
        || reference
            .as_ref()
            .is_none_or(|r| !r.inventory.warnings.is_empty())
        || !inv.warnings.is_empty();
    let mut groups = BTreeMap::new();
    let mut list = BTreeMap::new();
    for record in crate::installation::previous(s, old)? {
        for f in record.files.into_iter().filter(|f| f.selected && !f.shared) {
            if let Some(h) = f.sha256 {
                list.insert(
                    f.path.to_lowercase(),
                    (
                        f.path,
                        h,
                        record.project.clone(),
                        record.version.clone(),
                        "history",
                        false,
                    ),
                );
            }
        }
    }
    for (p, (sha, l)) in &old_links {
        list.insert(
            p.clone(),
            (
                p.clone(),
                sha.to_string(),
                Some(l.url.clone()),
                l.version.clone(),
                "saved",
                false,
            ),
        );
    }
    let hits = payload_matches(&s.dirs);
    if let Some(r) = &reference {
        for f in &r.inventory.files {
            if f.role == "support" {
                continue;
            }
            let key = f.path.to_lowercase();
            let sha = f.sha256.clone().unwrap_or_default();
            let known = old_links.get(&key).filter(|(h, _)| *h == sha);
            let mut url = known
                .map(|(_, l)| l.url.clone())
                .or_else(|| f.project.clone());
            if url.is_none() && f.role == "plugin" {
                let found: BTreeSet<_> = hits
                    .iter()
                    .filter(|h| h.sha256 == sha && f.name.eq_ignore_ascii_case(&h.filename))
                    .filter_map(|h| h.project.clone())
                    .collect();
                if found.len() == 1 {
                    url = found.into_iter().next()
                }
            }
            list.insert(
                key,
                (
                    f.path.clone(),
                    sha,
                    url,
                    f.version
                        .clone()
                        .or_else(|| known.and_then(|(_, l)| l.version.clone())),
                    f.role,
                    f.enabled,
                ),
            );
        }
    }
    let packages = s.packages();
    for (key, (path, h, url, version, role, enabled)) in list {
        let project = url.as_deref().map(|u| canon(s, u));
        let rank = tier(&path, role);
        let group = groups
            .entry(project.clone().unwrap_or_else(|| key.clone()))
            .or_insert_with(|| Group {
                tier: rank,
                project: url.clone(),
                ..Default::default()
            });
        group.tier = group.tier.min(rank);
        let matches: Vec<_> = inv
            .files
            .iter()
            .filter(|f| f.sha256.as_ref() == Some(&h))
            .collect();
        let new = matches.first().copied().or_else(|| {
            inv.files
                .iter()
                .find(|f| f.path.eq_ignore_ascii_case(&path))
        });
        let restore = !incomplete
            && enabled
            && matches.len() == 1
            && old_links.get(&key).is_some_and(|(sha, _)| *sha == h)
            && reference
                .as_ref()
                .and_then(|r| unique(&r.inventory, &h))
                .is_some_and(|old| {
                    old.path == path
                        && unique(inv, &h).is_some_and(|f| {
                            old.role == f.role
                                && (old.loader == f.loader
                                    || (project.as_deref()
                                        == Some("https://github.com/matotoru/lootgoblintracker")
                                        && f.name.eq_ignore_ascii_case("auto_tracker.asi")
                                        && f.loader == "shvi"))
                        })
                })
            && unique(inv, &h).is_some_and(|f| {
                f.name
                    .eq_ignore_ascii_case(path.rsplit('/').next().unwrap_or_default())
                    && !links.contains_key(&f.path.to_lowercase())
                    && project.as_ref().is_some_and(|u| same_project(s, f, u))
            })
            && !b.projects.iter().any(|p| {
                Some(canon(s, &p.link.url)) == project
                    && p.files.iter().any(|(k, h)| {
                        !inv.files
                            .iter()
                            .any(|f| f.path.eq_ignore_ascii_case(k) && f.sha256.as_ref() == Some(h))
                    })
            });
        let state = if matches.len() > 1 {
            "ambiguous"
        } else if restore {
            "link"
        } else if let Some(f) = new {
            if f.sha256.as_ref() != Some(&h) {
                "different"
            } else if !f.eligible {
                "inactive"
            } else {
                "present"
            }
        } else if incomplete || !enabled {
            "review"
        } else {
            "missing"
        };
        group.files.push(Row {
            old: path,
            new: new.map(|f| f.path.clone()),
            version,
            state,
            restore,
            sha: h,
        });
    }
    let mut groups: Vec<_> = groups.into_values().collect();
    for g in &mut groups {
        if let Some(url) = &g.project {
            g.packages = packages
                .iter()
                .filter(|p| {
                    p.project
                        .as_ref()
                        .is_some_and(|u| canon(s, u) == canon(s, url))
                })
                .map(|p| (p.key.clone(), p.version.clone(), p.status))
                .collect();
            if g.files.iter().any(|f| f.restore) {
                g.review = Some(stamp((
                    &a,
                    &b,
                    &current.fingerprint,
                    reference.as_ref().map(|r| &r.fingerprint),
                    &g,
                ))?);
            }
        }
    }
    groups.sort_by_key(|g| g.tier);
    let game_a = locations::game_dir(s, before);
    let game_b = locations::game_dir(s, active);
    let wardrobe = [&game_a, &game_b].map(|p| {
        p.as_ref()
            .is_some_and(|d| d.join("pack/wardrobe000").exists())
    });
    Ok(Comparison {
        previous: before.exe.clone(),
        current: active.exe.clone(),
        incomplete,
        shared_game: game_a.is_some() && game_a == game_b,
        wardrobe,
        groups,
    })
}
pub fn restore(
    s: &Session,
    id: &str,
    old: &str,
    token: &str,
    paths: &[String],
    cat: &Catalog,
) -> Result<()> {
    let active = s.config.active_install().ok_or_else(stale)?;
    let before = s
        .config
        .installs
        .iter()
        .find(|i| i.id == old)
        .ok_or_else(stale)?;
    let a = saved(s, before)?;
    let mut b = saved(s, active)?;
    let comp = compare(s, id, old, cat)?;
    let g = comp
        .groups
        .iter()
        .find(|g| g.review.as_deref() == Some(token))
        .ok_or_else(stale)?;
    if paths.is_empty()
        || stamp(&a)? != stamp(saved(s, before)?)?
        || stamp(&b)? != stamp(saved(s, active)?)?
    {
        return Err(stale());
    }
    let old_links = claims(&a);
    let mut files = BTreeMap::new();
    let mut group = None;
    for p in paths {
        let f = g
            .files
            .iter()
            .find(|f| f.restore && f.new.as_ref() == Some(p))
            .ok_or_else(stale)?;
        let prior = f.old.to_lowercase();
        let key = p.to_lowercase();
        let (_, link) = old_links.get(&prior).ok_or_else(stale)?;
        if files.insert(key.clone(), f.sha.clone()).is_some() {
            return Err(stale());
        }
        let mut item = (*link).clone().validated()?;
        group = Some(item.clone());
        item.version = None;
        b.links.insert(
            key.clone(),
            Record {
                path: TokenPath::parse(p)?,
                sha256: f.sha.clone(),
                link: item,
            },
        );
        if let Some(v) = a.versions.get(&prior).and_then(|m| m.get(&f.sha)) {
            b.versions
                .entry(key)
                .or_default()
                .entry(f.sha.clone())
                .or_insert(v.clone());
        }
    }
    if let Some(mut link) = group {
        if let Some(existing) = b
            .projects
            .iter_mut()
            .find(|p| canon(s, &p.link.url) == canon(s, &link.url))
        {
            existing.files.extend(files);
            return write_json_atomic(&matches_path(&s.dirs, active)?, &b);
        }
        if files.len() != g.files.len() {
            link.version = None;
        }
        b.projects.push(ProjectRecord {
            link,
            original_url: None,
            files,
        });
    }
    write_json_atomic(&matches_path(&s.dirs, active)?, &b)
}
