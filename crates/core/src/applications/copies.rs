use super::*;
use crate::archive::{MAX_ENTRIES, MAX_EXTRACTED_BYTES};
use crate::installation::snapshot::linked;

pub(super) fn validate_root(s: &Session, root: &Path) -> Result<()> {
    if !plain(root, true) || !root.is_absolute() {
        return Err(invalid(
            "Select an accessible folder without links or junctions.",
        ));
    }
    let key = path_key(root)?;
    let apps = s.storage_path(Folder::Applications);
    // The default Applications root is inside the private profile. Validate the
    // reserved parent, and the entire chain down to this specific copy.
    let home = s.dirs.home.join("applications");
    if key.starts_with(path_key(&home)?) {
        packages::validate_root(s, &home)?;
    } else {
        packages::validate_root(s, root)?;
    }
    if path_key(&apps)?.starts_with(&key) {
        return Err(invalid("Choose an application subfolder."));
    }
    for f in [Folder::Downloads, Folder::Staging] {
        if overlaps(&key, &path_key(&s.storage_path(f))?) {
            return Err(invalid(
                "Choose a permanent copy outside Downloads and Staging.",
            ));
        }
    }
    let builds = s.builds_offline();
    for i in &s.config.installs {
        if let Some(b) = builds.iter().find(|b| b.id == i.build_id) {
            for dir in &b.mods_dirs {
                let d = crate::paths::expand_build_template(dir, &i.exe_dir(), &i.root());
                if overlaps(&key, &path_key(&d)?) {
                    return Err(invalid("Keep apps outside game loader paths."));
                }
            }
        }
    }
    Ok(())
}
fn executable(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let name = lower
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .trim_end_matches(".exe");
    lower.ends_with(".exe")
        && ![
            "node",
            "python",
            "pythonw",
            "dotnet",
            "cmd",
            "powershell",
            "pwsh",
            "msiexec",
            "7z",
            "pip",
            "update",
            "updater",
            "uninstall",
        ]
        .contains(&name)
        && ![
            "setup",
            "install",
            "installer",
            "unins",
            "uninst",
            "remove",
            "repair",
            "vc_redist",
        ]
        .iter()
        .any(|w| name.starts_with(w) || name.ends_with(w))
        && !lower.split('/').any(|v| {
            matches!(
                v,
                "node_modules" | "runtime" | "python" | "sdk" | "vendor" | "examples"
            )
        })
}
pub(super) fn validate_copy(s: &Session, c: &CopyInfo) -> Result<()> {
    validate_root(s, &c.root)?;
    if !executable(&c.exe)
        || check_relative(&c.exe).is_err()
        || check_relative(&c.working).is_err()
        || !plain(&c.root.join(&c.exe), false)
        || !plain(&c.root.join(&c.working), true)
    {
        return Err(invalid(
            "Review the application executable and working directory.",
        ));
    }
    Ok(())
}
pub(super) fn entries(root: &Path) -> Result<Vec<(String, u64)>> {
    let mut out = vec![];
    if !plain(root, true) {
        return Err(invalid("Folder is missing or linked."));
    }
    for (n, item) in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .enumerate()
    {
        let e = item.map_err(|_| invalid("Application folder check incomplete."))?;
        if n > MAX_ENTRIES * 3
            || e.depth() > 48
            || linked(
                &e.path()
                    .symlink_metadata()
                    .ctx(|| "Checking folder".into())?,
            )
        {
            return Err(invalid(
                "Application contains links or exceeds scan limits.",
            ));
        }
        if e.file_type().is_dir() {
            continue;
        }
        let rel = e
            .path()
            .strip_prefix(root)
            .unwrap()
            .to_str()
            .ok_or_else(|| invalid("Invalid path."))?
            .replace('\\', "/");
        if !e.file_type().is_file() || check_relative(&rel).is_err() || out.len() >= MAX_ENTRIES {
            return Err(invalid("Unsupported file or too many entries."));
        }
        out.push((
            rel,
            e.path()
                .metadata()
                .ctx(|| "Checking application file".into())?
                .len(),
        ));
    }
    Ok(out)
}
pub(super) fn tree(root: &Path) -> Result<Tree> {
    let mut bytes = 0u64;
    entries(root)?
        .into_iter()
        .map(|(name, size)| {
            bytes = bytes.saturating_add(size);
            if bytes > MAX_EXTRACTED_BYTES * 2 {
                return Err(invalid("Copy too large. Review files manually."));
            }
            Ok((name.clone(), sha256_file(&root.join(&name))?))
        })
        .collect()
}
pub(super) fn current_stamp(a: &App) -> Result<String> {
    Ok(match &a.active {
        Some(c) if c.root.exists() => digest(&tree(&c.root)?),
        _ => String::new(),
    })
}
fn personal(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    let parts = lower.split('/');
    let name = lower.rsplit('/').next().unwrap_or_default();
    matches!(
        name.rsplit('.').next(),
        Some("json" | "ini" | "cfg" | "db" | "sqlite" | "sqlite3" | "sav" | "toml" | "dat")
    ) && !parts.clone().any(|p| {
        matches!(
            p,
            "node_modules" | "vendor" | "runtime" | "python" | "lib" | "sdk"
        )
    }) && (parts.clone().any(|p| {
        matches!(
            p,
            "profiles" | "saves" | "progress" | "calibration" | "userdata" | "settings"
        )
    }) || [
        "settings.",
        "config.",
        "profile.",
        "calibration.",
        "progress.",
    ]
    .iter()
    .any(|s| name.starts_with(s)))
}
#[derive(Serialize)]
pub struct Inspection {
    pub(super) token: String,
    hashes: Tree,
    versions: BTreeMap<String, String>,
    available: Option<u64>,
    plugins: Tree,
    root: PathBuf,
    destination: PathBuf,
    executables: Vec<String>,
    data: Vec<String>,
    collisions: Vec<String>,
    other: Vec<String>,
    count: usize,
    bytes: u64,
    release: Option<String>,
    #[serde(skip)]
    files: Tree,
    #[serde(skip)]
    source: String,
}
pub(super) fn inspect(s: &Session, store: &Store, a: &App, r: &Request) -> Result<Inspection> {
    let (root, release, original) = if let Some(id) = &r.receipt {
        let (info, root, original) = s.app_stage(id)?;
        if !info
            .project
            .as_deref()
            .and_then(|p| project(s, p).ok())
            .is_some_and(|p| p.eq_ignore_ascii_case(&a.project))
        {
            return Err(invalid("This release belongs to a different project."));
        }
        (root, Some(info.version), Some(original))
    } else {
        let root = r
            .root
            .clone()
            .ok_or_else(|| invalid("Select an application folder."))?;
        validate_root(s, &root)?;
        (root, None, None)
    };
    let files = tree(&root)?;
    if original.as_ref().is_some_and(|o| o != &files) {
        return Err(invalid("The staged files changed. Prepare a clean stage."));
    }
    let destination = if original.is_some() {
        let path = s.storage_path(Folder::Applications);
        packages::validate_root(s, &path)?;
        let label = a
            .project
            .rsplit('/')
            .next()
            .unwrap_or("app")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .take(40)
            .collect::<String>();
        let mut n = 1;
        loop {
            let d = path.join(format!("VIsta-{label}-{}-{n}", &digest(&files)[..8]));
            if matches!(d.symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
                break d;
            }
            n += 1;
            if n > 1000 {
                return Err(invalid("Choose another Applications folder."));
            }
        }
    } else {
        root.clone()
    };
    let k = path_key(&destination)?;
    for c in store.apps.values().flat_map(App::copies) {
        if overlaps(&k, &path_key(&c.root)?) {
            return Err(invalid(
                "This path already belongs to a linked or retained copy.",
            ));
        }
    }
    let executables: Vec<_> = files.keys().filter(|k| executable(k)).cloned().collect();
    if executables.is_empty() {
        return Err(invalid(
            "No portable launcher found. Choose the folder containing the app EXE.",
        ));
    }
    let mut other = vec![];
    let mut data = vec![];
    let mut collisions = vec![];
    let mut source = String::new();
    if r.receipt.is_some()
        && let Some(c) = &a.active
        && c.root.exists()
    {
        validate_root(s, &c.root)?;
        let old = tree(&c.root)?;
        source = digest(&old);
        for (key, sha) in old {
            if files.get(&key) == Some(&sha) {
                continue;
            }
            if personal(&key) {
                if files.contains_key(&key) {
                    collisions.push(key.clone())
                }
                data.push(key);
            } else {
                other.push(key)
            }
        }
    }
    let bytes = entries(&root)?.iter().map(|(_, size)| *size).sum();
    let hashes = executables
        .iter()
        .map(|n| (n.clone(), files[n].clone()))
        .collect();
    let plugins = files
        .iter()
        .filter(|(name, _)| {
            name.to_lowercase().ends_with(".asi")
                || name.to_lowercase().ends_with(".luau")
                || name.to_lowercase().ends_with("scripthookvi.dll")
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let available = space(&destination);
    let versions = executables
        .iter()
        .take(32)
        .filter_map(|name| observe::inspect_version(&root.join(name)).map(|v| (name.clone(), v)))
        .collect();
    Ok(Inspection {
        versions,
        hashes,
        available,
        plugins,
        token: format!(
            "{}:{}",
            chrono::Utc::now().timestamp(),
            digest(&(
                &root,
                &destination,
                &source,
                &files,
                &release,
                &a.project,
                &r.receipt
            ))
        ),
        root,
        destination,
        count: files.len(),
        bytes,
        other,
        files,
        data,
        collisions,
        executables,
        release,
        source,
    })
}
impl Inspection {
    pub(super) fn matches(&self, token: Option<&str>) -> bool {
        let Some((when, review)) = token.and_then(|t| t.split_once(':')) else {
            return false;
        };
        let Ok(issued) = when.parse::<i64>() else {
            return false;
        };
        let age = chrono::Utc::now().timestamp().saturating_sub(issued);
        (0..=900).contains(&age)
            && self
                .token
                .split_once(':')
                .is_some_and(|(_, current)| current == review)
    }
    pub(super) fn confirm(&self, r: &Request) -> Result<CopyInfo> {
        let exe = r
            .exe
            .clone()
            .filter(|e| self.executables.contains(e))
            .ok_or_else(|| invalid("Confirm the launcher EXE."))?;
        let working = r
            .working
            .clone()
            .unwrap_or_else(|| exe.rsplit_once('/').map_or("", |p| p.0).into());
        if check_relative(&working).is_err() || !plain(&self.root.join(&working), true) {
            return Err(invalid("Choose a working folder within the application."));
        }
        let mut c = CopyInfo {
            root: self.root.clone(),
            exe,
            working,
            sha256: String::new(),
            receipt: r.receipt.clone(),
            release: self.release.clone(),
            observed: None,
            manual: manual(r)?,
            evidence: String::new(),
            confirmed_at: chrono::Utc::now().to_rfc3339(),
        };
        let obs = observe::read(&c)?;
        if self.files.get(&c.exe) != Some(&obs.exe) {
            return Err(invalid("The launcher changed during review."));
        }
        c.observed = obs.version;
        c.sha256 = obs.exe;
        c.evidence = obs.stamp;
        c.root = self.destination.clone();
        Ok(c)
    }
}
fn space(path: &Path) -> Option<u64> {
    sysinfo::Disks::new_with_refreshed_list()
        .iter()
        .filter(|d| path.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().components().count())
        .map(|d| d.available_space())
}
fn check_capacity(required: u64, available: Option<u64>) -> Result<()> {
    if required > MAX_EXTRACTED_BYTES * 2 || available.is_some_and(|free| free < required) {
        return Err(invalid("Insufficient space for another copy."));
    }
    Ok(())
}
#[test]
fn copy_capacity_includes_approved_data_and_respects_limits() {
    assert!(check_capacity(101, Some(100)).is_err());
    assert!(check_capacity(100, Some(100)).is_ok());
    assert!(check_capacity(MAX_EXTRACTED_BYTES * 2 + 1, None).is_err());
}
pub(super) fn plan(
    s: &Session,
    c: CopyInfo,
    i: &Inspection,
    a: &App,
    r: &Request,
) -> Result<Pending> {
    let apps = s.storage_folder(Folder::Applications)?;
    if c.root.parent() != Some(apps.as_path()) {
        return Err(invalid("Application destination changed."));
    }
    let mut files = i.files.clone();
    let mut needed = i.bytes;
    for name in &r.data {
        if !i.data.contains(name) {
            return Err(invalid("Select only reviewed settings and progress files."));
        }
        let path = a.active.as_ref().unwrap().root.join(name);
        needed = needed.saturating_add(
            path.metadata()
                .ctx(|| "Measuring selected data".into())?
                .len(),
        );
        files.insert(
            name.clone(),
            sha256_file(&a.active.as_ref().unwrap().root.join(name))?,
        );
    }
    check_capacity(needed, space(&apps))?;
    Ok(Pending {
        copy: c,
        source: i.source.clone(),
        expected: digest(&files),
        ready: false,
        data: r.data.clone(),
    })
}
pub(super) fn prepare(s: &Session, p: &Pending, i: &Inspection, a: &App) -> Result<()> {
    let dest = &p.copy.root;
    fs::create_dir(dest).ctx(|| "Creating separate copy".into())?;
    validate_root(s, dest)?;
    // Write each destination once. No merge into existing directories and no overwrites.
    let data: BTreeSet<_> = p.data.iter().collect();
    let names: BTreeSet<_> = i.files.keys().chain(p.data.iter()).collect();
    for name in names {
        let src = if data.contains(name) {
            &a.active.as_ref().unwrap().root
        } else {
            &i.root
        };
        let from = src.join(name);
        let to = dest.join(name);
        let parent = to.parent().unwrap();
        fs::create_dir_all(parent).ctx(|| "Creating application folders".into())?;
        if !plain(parent, true) || !plain(&from, false) {
            return Err(invalid("A file changed during preparation."));
        }
        let mut input = fs::File::open(from).ctx(|| "Reading application".into())?;
        let mut output = fs::File::create_new(&to).ctx(|| "Creating application file".into())?;
        std::io::copy(&mut input, &mut output).ctx(|| "Copying application files".into())?;
    }
    if digest(&tree(dest)?) != p.expected || current_stamp(a)? != p.source {
        return Err(invalid("Files changed. Original selection preserved."));
    }
    Ok(())
}
