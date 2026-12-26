//! Read-only framework receipts and unpacked Windows runner bundles. Neither
//! installer names nor package folders authorize starting an installer.
use crate::{
    Error, Result,
    crypto::sha256_bytes,
    forge::Repo,
    framework_online::runner_name,
    framework_rules,
    frameworks::plain,
    packages::{Folder, PackageInfo, Status},
    paths::check_relative,
    session::Session,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize)]
pub struct FrameworkPackage {
    pub digest: Option<String>,
    pub id: String,
    pub framework: String,
    pub version: String,
    pub filename: String,
    pub staged: bool,
    pub downloaded: bool,
    pub installers: Vec<String>,
    pub tracked: bool,
}

struct Local {
    package: FrameworkPackage,
    stage: Option<PathBuf>,
    download: Option<PathBuf>,
}

fn valid_tag(tag: &str) -> bool {
    tag.len() <= 80 && semver::Version::parse(tag.strip_prefix('v').unwrap_or(tag)).is_ok()
}

fn matches_release(p: &PackageInfo, repo: &Repo, build: &str) -> bool {
    if !valid_tag(&p.version)
        || !p
            .project
            .as_ref()
            .is_some_and(|v| v.eq_ignore_ascii_case(&repo.web()))
    {
        return false;
    }
    let Some(name) = runner_name(repo, &p.version, Some(build)) else {
        return false;
    };
    p.filename.eq_ignore_ascii_case(&name)
        && p.url
            .eq_ignore_ascii_case(&format!("{}{}/{name}", repo.release_downloads(), p.version))
}

// Windows installer at the root or inside the canonical release wrapper only.
// Never promote tools, examples, uninstallers, or Linux launchers.
fn installer(rel: &str, framework: &str, wrapper: &str) -> bool {
    if check_relative(rel).is_err() {
        return false;
    }
    let file = match rel.rsplit_once('/') {
        None => rel,
        Some((parent, file)) if parent.eq_ignore_ascii_case(wrapper) => file,
        _ => return false,
    };
    let Some((stem, ext)) = file.rsplit_once('.') else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "cmd" | "bat" | "exe" | "msi" | "ps1"
    ) && ["install", "setup"].iter().any(|verb| {
        stem.eq_ignore_ascii_case(verb)
            || stem.eq_ignore_ascii_case(&format!("{verb}-{framework}"))
            || stem.eq_ignore_ascii_case(&format!("{framework}-{verb}"))
    })
}

fn tracked(session: &Session, p: PackageInfo, framework: &str) -> Option<Local> {
    let download = p
        .downloads
        .then(|| session.package_folder(&p.id, Folder::Downloads).ok())
        .flatten()
        .filter(|d| plain(&d.join(&p.filename), false));
    let stage = (p.status == Status::Staged)
        .then(|| session.package_folder(&p.id, Folder::Staging).ok())
        .flatten()
        .filter(|d| {
            plain(d, true)
                && p.files
                    .iter()
                    .all(|f| !f.is_empty() && check_relative(f).is_ok() && plain(&d.join(f), false))
        });
    if stage.is_none() && download.is_none() {
        return None;
    }
    let (wrapper, _) = p.filename.rsplit_once('.')?;
    let installers = if stage.is_some() {
        p.files
            .into_iter()
            .filter(|f| installer(f, framework, wrapper))
            .collect()
    } else {
        vec![]
    };
    let folder = stage.map(|root| {
        if let Some((parent, _)) = installers.first().and_then(|f| f.rsplit_once('/')) {
            return root.join(parent);
        }
        if installers.is_empty() && plain(&root.join(wrapper), true) {
            return root.join(wrapper);
        }
        root
    });
    Some(Local {
        package: FrameworkPackage {
            id: p.id,
            digest: Some(p.digest),
            framework: framework.into(),
            version: p.version,
            filename: p.filename,
            staged: folder.is_some(),
            downloaded: download.is_some(),
            installers,
            tracked: true,
        },
        stage: folder,
        download,
    })
}

#[derive(Deserialize)]
struct Bundle {
    schema: String,
    version: String,
    platform: String,
    target_build: String,
    core_library: String,
}

// Manual copies have no receipt. Require the exact versioned runner folder,
// corresponding manifest and Windows payload. They remain visibly untracked.
fn manual(dir: PathBuf, repo: &Repo, build: &str) -> Option<Local> {
    let name = dir.file_name()?.to_str()?;
    let version = name
        .strip_prefix("VISE-Runner-Bundle-")?
        .strip_suffix("-windows-x64")?;
    if !valid_tag(version) || version.starts_with('v') {
        return None;
    }
    let filename = runner_name(repo, version, Some(build))?;
    if filename.strip_suffix(".zip")? != name || !plain(&dir, true) {
        return None;
    }
    let manifest = dir.join("vise-bundle.json");
    if !plain(&manifest, false) || manifest.metadata().ok()?.len() > 64 * 1024 {
        return None;
    }
    let bundle: Bundle = serde_json::from_slice(&fs::read(manifest).ok()?).ok()?;
    if bundle.schema != "vise.bundle_manifest.v1"
        || bundle.version != version
        || bundle.platform != "windows-x64"
        || bundle.target_build != "1.0.2.1"
        || bundle.core_library != "vise_core.dll"
        || !plain(&dir.join("vise_core.dll"), false)
    {
        return None;
    }
    let installers = [
        "Install-VISE.cmd",
        "Install-VISE.bat",
        "Install-VISE.exe",
        "Install-VISE.msi",
        "Install-VISE.ps1",
    ]
    .into_iter()
    .filter(|s| plain(&dir.join(s), false))
    .map(str::to_owned)
    .collect();
    Some(Local {
        package: FrameworkPackage {
            digest: None,
            id: format!("manual-{}", sha256_bytes(dir.to_str()?.as_bytes())),
            framework: "vise".into(),
            version: format!("v{version}"),
            filename: name.into(),
            staged: true,
            downloaded: false,
            installers,
            tracked: false,
        },
        stage: Some(dir),
        download: None,
    })
}

fn resolve(session: &Session) -> Result<Vec<Local>> {
    let build = &session.install(None)?.build_id;
    let (rules, _) = framework_rules::load(&session.dirs)?;
    let projects: Vec<_> = rules
        .frameworks
        .iter()
        .filter(|r| r.parent.is_none())
        .filter_map(|r| Some((r.id.as_str(), Repo::source_page(r.project.as_deref()?)?)))
        .collect();
    let mut rows = vec![];
    for p in session.packages() {
        if let Some((id, _)) = projects
            .iter()
            .find(|(_, repo)| matches_release(&p, repo, build))
            && let Some(row) = tracked(session, p, id)
        {
            rows.push(row);
        }
    }
    let stage = session.storage_path(Folder::Staging);
    if let Some((_, repo)) = projects.iter().find(|(id, _)| *id == "vise")
        && crate::packages::validate_root(session, &stage).is_ok()
        && plain(&stage, true)
        && let Ok(entries) = fs::read_dir(&stage)
    {
        rows.extend(
            entries
                .take(512)
                .flatten()
                .filter_map(|e| manual(e.path(), repo, build)),
        );
    }
    Ok(rows)
}

pub fn list(session: &Session) -> Result<Vec<FrameworkPackage>> {
    Ok(resolve(session)?.into_iter().map(|v| v.package).collect())
}

/// Extract a new copy on explicit request, even if the old folder still exists.
pub fn stage(session: &Session, id: &str) -> Result<PackageInfo> {
    folder(session, id, Folder::Downloads)?;
    session.extract_download(id, true)
}

pub fn folder(session: &Session, id: &str, folder: Folder) -> Result<PathBuf> {
    resolve(session)?
        .into_iter()
        .find(|v| v.package.id == id)
        .and_then(|v| match folder {
            Folder::Staging => v.stage,
            Folder::Applications => None,
            Folder::Downloads => v.download,
        })
        .filter(|dir| plain(dir, true))
        .ok_or_else(|| Error::NotFound("Framework package folder is no longer available.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::{Install, Origin},
        engine::SystemProbe,
        net::Net,
    };
    use serde_json::json;
    use std::path::Path;
    use std::sync::Arc;
    const VISE: &str = "https://github.com/letilav0/VISE";
    const NAME: &str = "VISE-Runner-Bundle-0.9.1-windows-x64";

    #[test]
    fn recognizes_only_the_exact_release_and_runner_build() {
        let project = "https://github.com/ACDevkit/Kerosene";
        let repo = Repo::source_page(project).unwrap();
        let name = "Kerosene-1.2.0-larp.zip";
        let mut info: PackageInfo = serde_json::from_value(json!({
            "id":"test","key":"test","name":"Kerosene","project":project,
            "version":"v1.2.0","url":format!("{project}/releases/download/v1.2.0/{name}"),
            "filename":name,"status":"downloaded","downloads":true,"digest":"test",
            "method":"unknown","files":[],"downloaded_at":"2026-01-01"
        }))
        .unwrap();
        assert!(matches_release(&info, &repo, "vodka"));
        assert!(!matches_release(&info, &repo, "victory"));
        assert!(!matches_release(&info, &repo, "unknown"));
        info.url = info.url.replace("ACDevkit", "impostor");
        assert!(!matches_release(&info, &repo, "vodka"));
    }

    #[test]
    #[ignore = "Explicit read-only scan of the current profile's framework packages"]
    fn local_framework_packages() {
        use crate::{
            engine::Engine,
            paths::{DataDirs, data_home},
        };
        let dirs = DataDirs::new(data_home());
        let config = serde_json::from_slice(&fs::read(dirs.config_file()).unwrap()).unwrap();
        let engine = Engine::new(
            dirs.clone(),
            Arc::new(Net::new().unwrap()),
            Arc::new(SystemProbe),
        );
        let s = Session {
            dirs,
            config,
            engine,
        };
        let rows = list(&s).unwrap();
        for item in &rows {
            println!("{}", serde_json::to_string(item).unwrap());
            if item.staged {
                let parent = folder(&s, &item.id, Folder::Staging).unwrap();
                println!(
                    "Installer folder: {}",
                    parent.file_name().unwrap().to_string_lossy()
                );
                if let Some(name) = item.installers.first() {
                    assert!(plain(
                        &parent.join(Path::new(name).file_name().unwrap()),
                        false
                    ));
                }
            }
            if item.downloaded {
                assert!(folder(&s, &item.id, Folder::Downloads).is_ok());
            }
        }
    }
    fn fixture(root: &Path) -> Session {
        let mut s = Session::open_at(
            root.join("home"),
            Arc::new(Net::new().unwrap()),
            Arc::new(SystemProbe),
        )
        .unwrap();
        let exe = root.join("game/vodka.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"runner").unwrap();
        s.config.upsert_install(Install {
            id: Install::id_for(&exe),
            build_id: "vodka".into(),
            exe,
            label: "Test".into(),
            origin: Origin::Manual,
            mods_dir: None,
            version: None,
        });
        s
    }
    #[test]
    fn tracked_runner_opens_only_its_windows_installer_directory() {
        let t = tempfile::tempdir().unwrap();
        let s = fixture(t.path());
        let id = "a".repeat(64);
        let download = s.storage_path(Folder::Downloads).join("VIsta-download");
        let stage = s.storage_path(Folder::Staging).join("VIsta-stage");
        let wrapper = stage.join(NAME);
        let receipts = s.dirs.home.join("packages");
        for dir in [&download, &wrapper, &receipts] {
            fs::create_dir_all(dir).unwrap();
        }
        let file = format!("{NAME}.zip");
        fs::write(download.join(&file), b"zip").unwrap();
        let files = [
            "Install-VISE.cmd",
            "Install-VISE.sh",
            "tools/install.cmd",
            "uninstall.exe",
            "helper.exe",
        ];
        let files = files
            .iter()
            .map(|name| format!("{NAME}/{name}"))
            .collect::<Vec<_>>();
        for f in &files {
            let path = stage.join(f);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"x").unwrap();
        }
        let mut record = json!({"info":{"id":id,"key":"test","project":VISE,"name":"VISE","version":"v0.9.1",
            "url":format!("{VISE}/releases/download/v0.9.1/{file}"),"status":"staged","downloads":true,"filename":file,
            "digest":"test","method":"mixed","files":files,"downloaded_at":"2026-01-01"},
            "download":download,"size":3,"stage":stage,"payloads":{},
            "entries":files.iter().map(|path|json!({"path":path,"size":1})).collect::<Vec<_>>()});
        let receipt = receipts.join(format!("{id}.json"));
        fs::write(&receipt, record.to_string()).unwrap();
        let rows = list(&s).unwrap();
        assert_eq!(rows.len(), 1);
        let item = &rows[0];
        assert!(item.staged && item.downloaded && item.tracked);
        assert_eq!(item.installers, vec![format!("{NAME}/Install-VISE.cmd")]);
        assert_eq!(folder(&s, &id, Folder::Staging).unwrap(), wrapper);
        assert_eq!(folder(&s, &id, Folder::Downloads).unwrap(), download);
        fs::remove_file(wrapper.join("Install-VISE.cmd")).unwrap();
        assert!(folder(&s, &id, Folder::Staging).is_err());
        let row = &list(&s).unwrap()[0];
        assert!(!row.staged && row.downloaded && row.installers.is_empty());
        record["info"]["project"] = json!("https://github.com/other/VISE");
        fs::write(&receipt, record.to_string()).unwrap();
        assert!(list(&s).unwrap().is_empty());
    }

    #[test]
    fn manual_runner_requires_consistent_manifest_and_rechecks_folder() {
        let t = tempfile::tempdir().unwrap();
        let s = fixture(t.path());
        let dir = s.storage_path(Folder::Staging).join(NAME);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Install-VISE.cmd"), b"cmd").unwrap();
        fs::write(dir.join("vise_core.dll"), b"core").unwrap();
        let manifest = dir.join("vise-bundle.json");
        let mut data = json!({"schema":"vise.bundle_manifest.v1","platform":"windows-x64",
                "version":"0.9.0","core_library":"vise_core.dll","target_build":"1.0.2.1"});
        fs::write(&manifest, data.to_string()).unwrap();
        assert!(list(&s).unwrap().is_empty());
        data["version"] = json!("0.9.1");
        fs::write(&manifest, data.to_string()).unwrap();
        let row = &list(&s).unwrap()[0];
        assert!(row.staged && !row.tracked && !row.downloaded);
        assert_eq!(row.installers, ["Install-VISE.cmd"]);
        assert!(folder(&s, "../", Folder::Staging).is_err());
        assert!(folder(&s, &row.id, Folder::Downloads).is_err());
        assert_eq!(folder(&s, &row.id, Folder::Staging).unwrap(), dir);
        fs::remove_file(manifest).unwrap();
        assert!(folder(&s, &row.id, Folder::Staging).is_err());
    }
}
