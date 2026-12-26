//! Project matching for an existing VODKA installation. All game files, sources
//! and catalog metadata are fixtures. Even an attempted HTTP request fails a test.
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use aviary_core::Result;
use aviary_core::catalog::{Catalog, CatalogMod, Trust, default_builds, source_from_url};
use aviary_core::config::{Install, Origin};
use aviary_core::crypto::{sha256_bytes, sha256_file};
use aviary_core::engine::ProcessProbe;
use aviary_core::manage::{ManagedItem, Method, ModLink, ProjectFile};
use aviary_core::net::{Fetched, Http, Progress};
use aviary_core::session::Session;
use serde_json::json;
use tempfile::TempDir;

const PROJECT: &str = "https://git.gtahub.st/seven/homestead";
const INSTALLER: &str = "https://git.gtahub.st/seven/homestead-installer/releases";
const DLL: &[u8] = b"fixture DLL";

struct Offline;

impl Http for Offline {
    fn get(&self, _: &str, _: &[(&str, &str)], _: Option<&str>) -> Result<Fetched> {
        panic!("matching must not search online")
    }

    fn download(&self, _: &str, _: &[(&str, &str)], _: &Path, _: u64, _: Progress) -> Result<()> {
        panic!("matching must not download files")
    }
}

impl ProcessProbe for Offline {
    fn running(&self, _: &[String]) -> Vec<String> {
        vec![]
    }
}

fn open(root: &Path) -> Session {
    Session::open_at(root.join("profile"), Arc::new(Offline), Arc::new(Offline)).unwrap()
}

fn add_game(session: &mut Session, bin: &Path) -> String {
    let exe = bin.join("vodka.exe");
    fs::create_dir_all(bin.join("mods/Homestead")).unwrap();
    fs::write(&exe, b"fake game").unwrap();
    fs::write(bin.join("mods/homestead.dll"), DLL).unwrap();
    session.config.upsert_install(Install {
        id: Install::id_for(&exe),
        build_id: "vodka".into(),
        exe,
        label: "VODKA".into(),
        origin: Origin::AmericasLauncher,
        mods_dir: Some(bin.join("mods")),
        version: None,
    })
}

fn catalog() -> Catalog {
    let entry = serde_json::from_value(json!({
        "schema": 1, "id": "homestead", "name": "Homestead", "author": "fixture",
        "homepage": PROJECT, "summary": {"en":"Test mod"},
        "versions": [{
            "version": "v0.2.0-rc.23", "install": [],
            "asset": {"url": format!("{PROJECT}/releases/download/latest/Homestead.zip"),
                      "sha256": sha256_bytes(b"archive"), "size": 7},
            "changelog": {"en": format!("Separate [Windows installer]({INSTALLER}/latest).")}
        }]
    }))
    .unwrap();
    Catalog {
        builds: default_builds(),
        mods: vec![CatalogMod {
            key: "homestead".into(),
            source_id: "official".into(),
            source_name: "Fixture".into(),
            trust: Trust::Checked,
            entry,
            fit: Default::default(),
        }],
        problems: vec![],
        offline: true,
        generated: None,
    }
}

fn choice() -> ModLink {
    ModLink {
        url: format!("{PROJECT}/releases"),
        installer_url: Some(format!("{INSTALLER}/latest")),
        method: Method::Exe,
        version: Some("v0.2.0-rc.22".into()),
    }
}

fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Option<String>> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .map(|e| {
            let e = e.unwrap();
            let hash = e
                .file_type()
                .is_file()
                .then(|| sha256_file(e.path()).unwrap());
            (e.into_path(), hash)
        })
        .collect()
}

struct World {
    root: TempDir,
    bin: PathBuf,
    session: Session,
    id: String,
    catalog: Catalog,
}

impl World {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("game/target/release");
        let mut session = open(root.path());
        let id = add_game(&mut session, &bin);
        session
            .config
            .sources
            .push(source_from_url(PROJECT, None).unwrap());
        session.save().unwrap();
        Self {
            root,
            bin,
            session,
            id,
            catalog: catalog(),
        }
    }

    fn scan(&self) -> Vec<ManagedItem> {
        let target = self.session.target(&self.catalog.builds, None).unwrap();
        self.session.manage_scan(target, &self.catalog).unwrap()
    }

    fn homestead(&self) -> ManagedItem {
        self.scan()
            .into_iter()
            .find(|item| item.path == "{mods}/homestead.dll")
            .unwrap()
    }

    fn save(&self, row: &ManagedItem, choice: Option<ModLink>) -> Result<()> {
        self.session
            .save_match(&self.id, &row.path, row.sha256.as_deref().unwrap(), choice)
    }

    fn project_files(&self) -> Vec<ProjectFile> {
        self.scan()
            .into_iter()
            .map(|item| ProjectFile {
                path: item.path,
                sha256: item.sha256.unwrap(),
            })
            .collect()
    }

    fn version(&self, row: &ManagedItem, value: Option<&str>) -> Result<()> {
        self.session.save_version(
            &self.id,
            &row.path,
            row.sha256.as_deref().unwrap(),
            value.map(str::to_owned),
        )
    }

    fn manifest(&self) {
        let manifest = format!(
            "\u{feff}Homestead v0.2.0-rc.22 | Windows\r\n{} {} homestead.dll\r\n",
            sha256_bytes(DLL),
            DLL.len()
        );
        fs::write(self.bin.join("mods/Homestead/MANIFEST.txt"), manifest).unwrap();
    }
}

#[test]
fn moved_asi_preserves_individual_and_group_reviews_without_writing_on_scan() {
    let w = World::new();
    fs::create_dir(w.bin.join("plugins")).unwrap();
    let old = w.bin.join("mods/Menu.asi");
    let new = w.bin.join("plugins/Menu.asi");
    fs::write(&old, b"menu").unwrap();
    let menu = || w.scan().into_iter().find(|i| i.name == "Menu.asi").unwrap();
    w.save(&menu(), Some(choice())).unwrap();
    w.version(&menu(), Some("2.1.3")).unwrap();
    let original = w.project_files();
    w.session
        .save_project_match(
            &w.id,
            PROJECT,
            &original,
            Some(ModLink {
                method: Method::Unknown,
                version: Some("3.0.0".into()),
                ..choice()
            }),
        )
        .unwrap();
    fs::rename(&old, &new).unwrap();
    let before = snapshot(w.root.path());
    let moved = menu();
    assert_eq!(moved.path, "{exe}/plugins/Menu.asi");
    assert_eq!(moved.installed_version.as_deref(), Some("2.1.3"));
    assert_eq!(moved.link.unwrap().url, PROJECT);
    let group = moved.project_link.unwrap();
    assert!(matches!(group.method, Method::Unknown));
    assert_eq!(group.version.as_deref(), Some("3.0.0"));
    assert!(w.homestead().project_link.is_some());
    assert!(
        w.session
            .save_project_match(&w.id, PROJECT, &original, None)
            .is_err()
    );
    assert_eq!(snapshot(w.root.path()), before);

    let reviewed = w.project_files();
    w.session
        .save_project_match(&w.id, PROJECT, &reviewed, None)
        .unwrap();
    assert!(menu().project_link.is_none());
    assert_eq!(menu().installed_version.as_deref(), Some("2.1.3"));
    fs::rename(&new, &old).unwrap();
    w.save(&menu(), None).unwrap();
    assert!(menu().link.is_none());
    assert_eq!(menu().installed_version.as_deref(), Some("2.1.3"));
    w.version(&menu(), None).unwrap();
    assert!(menu().installed_version.is_none());
}

#[test]
fn moved_asi_requires_one_unambiguous_hash_and_no_original_or_explicit_destination() {
    let w = World::new();
    fs::create_dir(w.bin.join("plugins")).unwrap();
    let old = w.bin.join("mods/Tool.asi");
    let new = w.bin.join("plugins/Tool.asi");
    let copy = w.bin.join("plugins/Extra.asi");
    fs::write(&old, b"known").unwrap();
    let tool = || {
        w.scan()
            .into_iter()
            .find(|i| i.path == "{exe}/plugins/Tool.asi")
            .unwrap()
    };
    let original = w.scan().into_iter().find(|i| i.name == "Tool.asi").unwrap();
    w.save(&original, Some(choice())).unwrap();
    fs::write(&new, b"known").unwrap();
    assert!(tool().link.is_none());
    fs::rename(&old, &copy).unwrap();
    assert!(tool().link.is_none());
    fs::write(&copy, b"other").unwrap();
    assert!(tool().link.is_some());
    fs::write(&new, b"updated").unwrap();
    assert!(tool().link.is_none());
    w.save(
        &tool(),
        Some(ModLink {
            url: "https://github.com/other/tool".into(),
            ..choice()
        }),
    )
    .unwrap();
    fs::write(&new, b"known").unwrap();
    assert!(tool().changed);
    assert_eq!(tool().link.unwrap().url, "https://github.com/other/tool");
}

#[test]
fn one_project_record_survives_reopen_and_clear_restores_individual_details() {
    let mut w = World::new();
    fs::create_dir(w.bin.join("plugins")).unwrap();
    fs::write(w.bin.join("plugins/menu.asi"), b"menu").unwrap();
    fs::write(w.bin.join("plugins/optional.asi.off"), b"off").unwrap();
    fs::write(w.bin.join("mods/library.dll"), b"lib").unwrap();
    let before = snapshot(&w.bin);
    w.save(&w.homestead(), Some(choice())).unwrap();
    let library = w
        .scan()
        .into_iter()
        .find(|i| i.name == "library.dll")
        .unwrap();
    w.version(&library, Some("1.0.0")).unwrap();
    let sidecar = w
        .root
        .path()
        .join("profile/matches")
        .join(format!("{}.json", w.id));
    let legacy = fs::read(&sidecar).unwrap();
    assert!(!String::from_utf8_lossy(&legacy).contains("projects"));
    let files = w.project_files();
    let profile = ModLink {
        method: Method::Bat,
        version: Some("  v3.2  ".into()),
        ..choice()
    };
    w.session
        .save_project_match(&w.id, PROJECT, &files, Some(profile))
        .unwrap();
    w.session = open(w.root.path());
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&sidecar).unwrap()).unwrap();
    assert_eq!(saved["projects"].as_array().unwrap().len(), 1);
    assert_eq!(saved["projects"][0]["files"].as_object().unwrap().len(), 4);
    let rows = w.scan();
    assert_eq!(rows.len(), 4);
    for row in &rows {
        let project = row.project_link.as_ref().unwrap();
        assert_eq!(project.url, PROJECT);
        assert_eq!(project.installer_url.as_deref(), Some(INSTALLER));
        assert!(matches!(project.method, Method::Bat));
        assert_eq!(project.version.as_deref(), Some("v3.2"));
        if row.name == "homestead.dll" {
            assert!(matches!(row.link.as_ref().unwrap().method, Method::Exe));
            assert_eq!(row.installed_version.as_deref(), Some("v0.2.0-rc.22"));
        } else if row.name == "library.dll" {
            assert_eq!(row.installed_version.as_deref(), Some("1.0.0"));
        } else {
            assert!(row.link.is_none() && row.installed_version.is_none());
        }
    }
    w.session
        .save_project_match(&w.id, PROJECT, &files, None)
        .unwrap();
    assert_eq!(fs::read(sidecar).unwrap(), legacy);
    assert!(w.scan().iter().all(|i| i.project_link.is_none()));
    assert_eq!(snapshot(&w.bin), before);
}

#[test]
fn changing_or_removing_one_file_suppresses_the_release_and_rejects_stale_group_edits() {
    let w = World::new();
    let other = w.bin.join("mods/library.dll");
    fs::write(&other, b"lib").unwrap();
    let files = w.project_files();
    let save = |link| w.session.save_project_match(&w.id, PROJECT, &files, link);
    save(Some(choice())).unwrap();
    fs::write(&other, b"new bytes").unwrap();
    let before = snapshot(w.root.path());
    assert!(w.scan().iter().all(|i| i.project_link.is_none()));
    assert!(save(Some(choice())).is_err());
    assert!(save(None).is_err());
    assert_eq!(before, snapshot(w.root.path()));
    fs::remove_file(&other).unwrap();
    assert!(w.homestead().project_link.is_none());
    assert!(save(Some(choice())).is_err());
    fs::write(&other, b"lib").unwrap();
    assert!(w.scan().iter().all(|i| i.project_link.is_some()));
}

#[test]
fn reviewing_updated_files_as_a_project_preserves_the_older_file_annotations() {
    let w = World::new();
    let library = w.bin.join("mods/library.dll");
    fs::write(&library, b"library").unwrap();
    for row in w.scan() {
        w.save(&row, Some(choice())).unwrap();
    }
    let sidecar = w
        .root
        .path()
        .join("profile/matches")
        .join(format!("{}.json", w.id));
    let initial = fs::read(&sidecar).unwrap();
    let old = w.project_files();
    fs::write(w.bin.join("mods/homestead.dll"), b"updated").unwrap();
    fs::write(&library, b"updated library").unwrap();
    let files = w.project_files();
    assert!(w.scan().iter().all(|i| i.changed));
    let save = |url, files: &[ProjectFile]| {
        w.session.save_project_match(
            &w.id,
            url,
            files,
            Some(ModLink {
                version: Some("v2".into()),
                ..choice()
            }),
        )
    };
    assert!(save(PROJECT, &old).is_err());
    assert!(save("https://github.com/another/project", &files).is_err());
    assert_eq!(fs::read(&sidecar).unwrap(), initial);
    save("https://github.com/svnvs/homestead", &files).unwrap();
    for row in w.scan() {
        assert!(!row.changed);
        assert_eq!(row.project_link.unwrap().version.as_deref(), Some("v2"));
        assert!(row.link.unwrap().version.is_none());
        assert!(row.installed_version.is_none());
    }
    fs::write(&library, b"another update").unwrap();
    assert!(w.homestead().changed);
    fs::write(&library, b"updated library").unwrap();
    assert!(!w.homestead().changed);
    w.session
        .save_project_match(&w.id, PROJECT, &files, None)
        .unwrap();
    assert!(w.scan().iter().all(|i| i.changed));
    assert_eq!(fs::read(sidecar).unwrap(), initial);
}

#[test]
fn a_project_can_be_renamed_then_a_file_can_be_linked_elsewhere() {
    let w = World::new();
    fs::write(w.bin.join("mods/library.dll"), b"lib").unwrap();
    let files = w.project_files();
    let target = "https://github.com/author/new";
    let updated = || ModLink {
        url: target.into(),
        ..choice()
    };
    w.save(&w.homestead(), Some(choice())).unwrap();
    let fallback = "https://github.com/svnvs/homestead";
    w.session
        .save_project_match(&w.id, fallback, &files, Some(choice()))
        .unwrap();
    w.session
        .save_project_match(&w.id, PROJECT, &files, Some(updated()))
        .unwrap();
    w.session
        .save_project_match(&w.id, target, &files, Some(updated()))
        .unwrap();
    assert!(
        w.scan()
            .iter()
            .all(|i| i.project_link.as_ref().unwrap().url == target)
    );
    w.save(&w.homestead(), Some(choice())).unwrap();
    assert!(w.homestead().project_link.is_none());
    let rows = w.scan();
    let library = rows.iter().find(|i| i.name == "library.dll").unwrap();
    assert_eq!(library.project_link.as_ref().unwrap().url, target);
    assert!(
        w.session
            .save_project_match(&w.id, target, &files, Some(updated()))
            .is_err()
    );
    w.save(library, None).unwrap();
    assert!(w.scan().iter().all(|i| i.project_link.is_none()));
}

#[test]
fn a_renamed_project_can_be_cleared_and_saved_again_after_file_changes() {
    let w = World::new();
    let library = w.bin.join("mods/library.dll");
    fs::write(&library, b"library").unwrap();
    fs::write(w.bin.join("mods/menu.asi"), b"menu").unwrap();
    w.save(&w.homestead(), Some(choice())).unwrap();
    let target = "https://github.com/author/renamed";
    let update = || {
        w.session.save_project_match(
            &w.id,
            PROJECT,
            &w.project_files(),
            Some(ModLink {
                url: target.into(),
                ..choice()
            }),
        )
    };
    update().unwrap();
    assert!(update().is_err(), "The renamed project is still active");
    w.session
        .save_project_match(&w.id, target, &w.project_files(), None)
        .unwrap();
    assert!(w.homestead().project_link.is_none());
    assert_eq!(w.homestead().link.unwrap().url, PROJECT);
    update().unwrap();
    fs::write(&library, b"new bytes").unwrap();
    assert!(w.homestead().project_link.is_none());
    update().unwrap();
    assert_eq!(w.homestead().project_link.unwrap().url, target);
    fs::remove_file(&library).unwrap();
    assert!(w.homestead().project_link.is_none());
    w.session
        .save_project_match(&w.id, PROJECT, &w.project_files(), Some(choice()))
        .unwrap();
    assert_eq!(w.homestead().project_link.unwrap().url, PROJECT);
    fs::write(&library, b"new bytes").unwrap();
    assert!(
        w.scan()
            .iter()
            .any(|i| i.name == "library.dll" && i.project_link.is_none())
    );
}

#[test]
fn invalid_or_competing_projects_do_not_partially_overwrite_existing_links() {
    let w = World::new();
    fs::write(w.bin.join("mods/library.dll"), b"lib").unwrap();
    let files = w.project_files();
    let save = |id, url, files: &[ProjectFile], link| {
        w.session.save_project_match(id, url, files, Some(link))
    };
    save(&w.id, PROJECT, &files, choice()).unwrap();
    let before = snapshot(w.root.path());
    let other = "https://github.com/author/different";
    assert!(save("not-the-active-game", PROJECT, &files, choice()).is_err());
    assert!(save(&w.id, "https://example.org/repo", &files, choice()).is_err());
    assert!(save(&w.id, PROJECT, &[], choice()).is_err());
    assert!(
        save(
            &w.id,
            PROJECT,
            &[files[0].clone(), files[0].clone()],
            choice()
        )
        .is_err()
    );
    let mut outside = files.clone();
    outside[1].path = "{mods}/../vodka.exe".into();
    assert!(save(&w.id, PROJECT, &outside, choice()).is_err());
    for invalid in [
        ModLink {
            url: "file:///invalid".into(),
            ..choice()
        },
        ModLink {
            version: Some("two\nlines".into()),
            ..choice()
        },
        ModLink {
            installer_url: Some("file:///installer".into()),
            ..choice()
        },
    ] {
        assert!(save(&w.id, PROJECT, &files, invalid).is_err());
    }
    assert!(
        save(
            &w.id,
            other,
            &files,
            ModLink {
                url: other.into(),
                ..choice()
            }
        )
        .is_err()
    );
    assert_eq!(before, snapshot(w.root.path()));
}

#[test]
fn package_versions_require_the_active_game_and_a_downloaded_package() {
    let mut w = World::new();
    let other = add_game(&mut w.session, &w.root.path().join("other"));
    let row = w.homestead();
    w.save(&row, Some(choice())).unwrap();
    let before = snapshot(w.root.path());
    assert!(w.session.package_versions(&w.id).unwrap().is_empty());
    assert!(w.session.package_versions(&other).is_err());
    // Being visible in Discover or linked to a file is insufficient.
    for id in [&other, &w.id] {
        assert!(
            w.session
                .save_package_version(id, "homestead", Some("1.0".into()))
                .is_err()
        );
        assert!(
            w.session
                .save_package_version(id, "homestead", None)
                .is_err()
        );
    }
    assert!(
        w.session
            .save_package_version(&w.id, "homestead", Some("1\n2".into()))
            .is_err()
    );
    assert_eq!(snapshot(w.root.path()), before);
    assert!(w.homestead().link.is_some());
}

#[test]
fn standalone_versions_are_scoped_to_game_path_and_exact_bytes() {
    let mut w = World::new();
    w.catalog.mods.clear();
    w.session.config.sources.clear();
    let second = add_game(&mut w.session, &w.root.path().join("other"));
    w.session.save().unwrap();
    fs::create_dir(w.bin.join("scripts")).unwrap();
    let script = w.bin.join("scripts/example.luau.off");
    fs::write(&script, DLL).unwrap();
    let before = snapshot(&w.bin);
    w.version(&w.homestead(), Some(" 1.2-rc.4 ")).unwrap();
    w.session = open(w.root.path());
    let row = w.homestead();
    assert_eq!(row.installed_version.as_deref(), Some("1.2-rc.4"));
    assert_eq!(row.evidence, Some("recorded"));
    assert!(row.link.is_none() && row.candidates.is_empty());
    let disabled = w.scan().into_iter().find(|r| !r.enabled).unwrap();
    assert!(disabled.installed_version.is_none());
    w.version(&disabled, Some("3.0")).unwrap();
    assert_eq!(snapshot(&w.bin), before);
    let target = w.session.target(&w.catalog.builds, None).unwrap();
    assert!(w.session.engine.state(target).unwrap().mods.is_empty());
    w.session.config.active = Some(second);
    assert!(w.homestead().installed_version.is_none());
    assert!(w.version(&row, None).is_err());
    w.session.config.active = Some(w.id.clone());
    let file = w.bin.join("mods/homestead.dll");
    fs::write(&file, b"replacement").unwrap();
    assert!(w.version(&row, Some("4")).is_err());
    let replacement = w.homestead();
    assert!(replacement.installed_version.is_none());
    w.version(&replacement, Some("2")).unwrap();
    assert_eq!(w.homestead().installed_version.as_deref(), Some("2"));
    w.version(&replacement, None).unwrap();
    assert!(w.homestead().installed_version.is_none());
    fs::write(file, DLL).unwrap();
    assert_eq!(w.homestead().installed_version, row.installed_version);
    w.version(&row, Some(" ")).unwrap();
    assert!(w.homestead().installed_version.is_none());
    fs::rename(&script, w.bin.join("scripts/example.luau")).unwrap();
    let script = w
        .scan()
        .into_iter()
        .find(|r| r.name == "example.luau")
        .unwrap();
    assert_eq!(script.installed_version.as_deref(), Some("3.0"));
}

#[test]
fn standalone_version_survives_unlink_and_clears_without_breaking_the_link() {
    let w = World::new();
    let row = w.homestead();
    w.version(&row, Some("1.0")).unwrap();
    w.save(
        &row,
        Some(ModLink {
            version: None,
            ..choice()
        }),
    )
    .unwrap();
    assert_eq!(w.homestead().link.unwrap().version.as_deref(), Some("1.0"));
    w.version(&row, Some("2.0")).unwrap();
    let link = w.homestead().link.unwrap();
    assert_eq!(link.version.as_deref(), Some("2.0"));
    assert_eq!(link.installer_url.as_deref(), Some(INSTALLER));
    w.save(&row, None).unwrap();
    assert_eq!(w.homestead().installed_version.as_deref(), Some("2.0"));
    w.save(&row, Some(choice())).unwrap();
    w.version(&row, None).unwrap();
    let row = w.homestead();
    assert!(row.installed_version.is_none() && row.link.unwrap().version.is_none());
}

#[test]
fn version_edits_cannot_confirm_stale_links_or_override_verified_bytes() {
    let w = World::new();
    w.manifest();
    let row = w.homestead();
    let before = snapshot(w.root.path());
    assert!(w.version(&row, Some("8.0")).is_err());
    assert_eq!(snapshot(w.root.path()), before);
    w.save(&row, Some(choice())).unwrap();
    fs::write(w.bin.join("mods/homestead.dll"), b"new").unwrap();
    let current = w.homestead();
    assert!(current.changed);
    w.version(&current, Some("3.0")).unwrap();
    let updated = w.homestead();
    assert!(updated.changed && updated.link.unwrap().version.is_none());
    assert_eq!(updated.installed_version.as_deref(), Some("3.0"));
    assert_eq!(updated.evidence, Some("manifest_mismatch"));
    w.save(&current, None).unwrap();
    assert_eq!(w.homestead().installed_version.as_deref(), Some("3.0"));
}

#[test]
fn standalone_version_rejects_invalid_input_or_unlisted_files_without_writes() {
    let w = World::new();
    let row = w.homestead();
    let before = snapshot(w.root.path());
    for bad in ["v1\n2", &"x".repeat(101)] {
        assert!(w.version(&row, Some(bad)).is_err());
    }
    assert!(
        w.session
            .save_version(
                &w.id,
                "{mods}/../vodka.exe",
                row.sha256.as_deref().unwrap(),
                Some("9".into())
            )
            .is_err()
    );
    assert_eq!(snapshot(w.root.path()), before);
}

#[test]
fn duplicate_or_oversized_homestead_manifests_cannot_supply_a_release() {
    let w = World::new();
    w.manifest();
    let path = w.bin.join("mods/Homestead/MANIFEST.txt");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(
        &path,
        format!("{text}{} 12 Homestead.DLL", sha256_bytes(DLL)),
    )
    .unwrap();
    assert_eq!(w.homestead().evidence, Some("manifest_mismatch"));
    assert!(w.homestead().installed_version.is_none());
    fs::write(&path, format!("{text}{}", "x".repeat(1024 * 1024))).unwrap();
    assert!(w.homestead().installed_version.is_none());
}

#[test]
fn exact_file_hashes_keep_installed_latest_and_manifest_versions_distinct() {
    let mut w = World::new();
    let mut old = w.catalog.mods[0].entry.versions[0].clone();
    old.version = "v0.2.0-rc.19".into();
    old.asset.url = format!("{PROJECT}/releases/download/old/Homestead.dll");
    old.asset.sha256 = sha256_bytes(DLL);
    w.catalog.mods[0].entry.versions.push(old.clone());
    let row = w.homestead();
    assert!(row.link.is_none());
    assert_eq!(row.evidence, Some("hash"));
    assert_eq!(row.installed_version.as_deref(), Some("v0.2.0-rc.19"));
    assert_eq!(row.candidates[0].version.as_deref(), Some("v0.2.0-rc.23"));

    old.version = "v0.2.0-rc.20".into();
    w.catalog.mods[0].entry.versions.push(old);
    assert!(w.homestead().installed_version.is_none());
    w.catalog.mods[0].entry.versions.pop();
    w.manifest();
    let verified = w.homestead();
    assert_eq!(verified.evidence, Some("manifest"));
    assert_eq!(verified.installed_version.as_deref(), Some("v0.2.0-rc.22"));
}

#[test]
fn scan_is_read_only_and_distinguishes_verified_local_version_from_latest_release() {
    let w = World::new();
    w.manifest();
    let before = snapshot(w.root.path());
    let item = w.homestead();
    assert_eq!(snapshot(w.root.path()), before);
    assert!(item.enabled && !item.changed && item.link.is_none());
    assert_eq!(item.evidence, Some("manifest"));
    assert_eq!(item.installed_version.as_deref(), Some("v0.2.0-rc.22"));
    assert_eq!(item.sha256, Some(sha256_bytes(DLL)));
    assert_eq!(item.candidates.len(), 1, "deduplicate catalog and source");
    let candidate = &item.candidates[0];
    assert_eq!(candidate.url, PROJECT);
    assert_eq!(candidate.version.as_deref(), Some("v0.2.0-rc.23"));
    assert_eq!(candidate.installer_url.as_deref(), Some(INSTALLER));
}

#[test]
fn confirmation_and_forgetting_only_affect_one_install_without_claiming_its_files() {
    let mut w = World::new();
    let second = add_game(&mut w.session, &w.root.path().join("second"));
    w.session.save().unwrap();
    let before = snapshot(&w.bin);
    let row = w.homestead();
    assert!(row.installed_version.is_none());
    w.save(&row, Some(choice())).unwrap();
    w.session = open(w.root.path());
    let saved = w.homestead();
    let link = saved.link.as_ref().unwrap();
    assert_eq!(link.url, PROJECT);
    assert_eq!(link.installer_url.as_deref(), Some(INSTALLER));
    assert!(matches!(link.method, Method::Exe));
    assert_eq!(saved.installed_version.as_deref(), Some("v0.2.0-rc.22"));
    assert_eq!(saved.evidence, Some("recorded"));
    let target = w.session.target(&w.catalog.builds, None).unwrap();
    assert!(w.session.engine.state(target).unwrap().mods.is_empty());
    assert_eq!(w.session.engine.foreign(target).unwrap().len(), 1);

    // Both installations have the same token path and identical DLL bytes.
    w.session.config.active = Some(second);
    assert!(w.homestead().link.is_none());
    assert!(w.save(&saved, None).is_err());
    assert!(w.save(&saved, Some(choice())).is_err());
    w.session.config.active = Some(w.id.clone());
    assert!(w.homestead().link.is_some());
    w.save(&saved, None).unwrap();
    w.session = open(w.root.path());
    let forgotten = w.homestead();
    assert!(forgotten.link.is_none() && forgotten.installed_version.is_none());
    assert_eq!(snapshot(&w.bin), before);
}

#[test]
fn replaced_dll_invalidates_version_and_prevents_stale_link_edits() {
    let w = World::new();
    w.manifest();
    let old = w.homestead();
    w.save(&old, Some(choice())).unwrap();
    fs::write(w.bin.join("mods/homestead.dll"), b"new bytes").unwrap();
    let before = snapshot(w.root.path());
    assert!(w.save(&old, None).is_err());
    assert!(w.save(&old, Some(choice())).is_err());
    let new = w.homestead();
    assert!(new.changed);
    assert_eq!(new.evidence, Some("manifest_mismatch"));
    assert!(new.installed_version.is_none());
    assert!(new.link.as_ref().unwrap().version.is_none());
    assert_eq!(snapshot(w.root.path()), before);
    w.save(&new, Some(choice())).unwrap();
    let corrected = w.homestead();
    assert!(!corrected.changed);
    assert_eq!(corrected.evidence, Some("manifest_mismatch"));
    assert_eq!(corrected.installed_version.as_deref(), Some("v0.2.0-rc.22"));
    w.save(&new, None).unwrap();
    assert!(w.homestead().link.is_none());
}

#[cfg(windows)]
#[test]
fn locked_mod_does_not_block_other_files_and_cannot_be_confirmed() {
    use std::os::windows::fs::OpenOptionsExt;
    let w = World::new();
    let other = w.bin.join("mods/other.asi");
    fs::write(&other, b"other").unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(other)
        .unwrap();
    let results = w.scan();
    assert_eq!(results.len(), 2);
    assert!(w.homestead().sha256.is_some());
    let locked = results.iter().find(|f| f.name == "other.asi").unwrap();
    assert!(locked.sha256.is_none() && locked.candidates.is_empty());
    drop(lock);
    assert!(
        w.session
            .save_match(&w.id, &locked.path, "", Some(choice()))
            .is_err()
    );
    assert!(w.scan().iter().all(|f| f.sha256.is_some()));
}

#[test]
fn disabled_plugin_is_linked_by_its_own_path_and_never_enabled_by_matching() {
    let w = World::new();
    fs::create_dir(w.bin.join("plugins")).unwrap();
    fs::write(w.bin.join("plugins/homestead.dll.off"), DLL).unwrap();
    let before = snapshot(&w.bin);
    let plugin = || {
        w.scan()
            .into_iter()
            .find(|r| r.path == "{exe}/plugins/homestead.dll")
            .unwrap()
    };
    let row = plugin();
    assert!(!row.enabled);
    assert_eq!(row.sha256, Some(sha256_bytes(DLL)));
    w.save(&row, Some(choice())).unwrap();
    assert!(plugin().link.is_some());
    assert!(w.homestead().link.is_none());
    assert_eq!(snapshot(&w.bin), before);
}

#[test]
fn unsupported_project_installer_and_unlisted_paths_are_rejected_without_writes() {
    let w = World::new();
    let row = w.homestead();
    let before = snapshot(w.root.path());
    for bad in [
        ModLink {
            url: "https://github.com.evil.example/o/r".into(),
            ..choice()
        },
        ModLink {
            installer_url: Some("file:///C:/setup.exe".into()),
            ..choice()
        },
        ModLink {
            version: Some("1\n2".into()),
            ..choice()
        },
    ] {
        assert!(w.save(&row, Some(bad)).is_err());
    }
    assert!(
        w.session
            .save_match(
                &w.id,
                "{mods}/../vodka.exe",
                row.sha256.as_deref().unwrap(),
                Some(choice())
            )
            .is_err()
    );
    assert_eq!(snapshot(w.root.path()), before);
}

#[test]
fn similarly_named_sources_offer_choices_without_assigning_a_project_or_version() {
    let mut w = World::new();
    w.catalog.mods.clear();
    let other = "https://github.com/other/home-stead";
    w.session
        .config
        .sources
        .push(source_from_url(other, None).unwrap());
    let mut disabled = source_from_url("https://github.com/hidden/homestead", None).unwrap();
    disabled.enabled = false;
    w.session.config.sources.push(disabled);
    w.session.save().unwrap();
    w.session = open(w.root.path());
    let row = w.homestead();
    assert!(row.link.is_none() && row.installed_version.is_none());
    assert_eq!(row.candidates.len(), 2);
    for url in [PROJECT, other] {
        assert!(
            row.candidates
                .iter()
                .any(|c| c.url == url && c.reason == "name")
        );
    }
}
