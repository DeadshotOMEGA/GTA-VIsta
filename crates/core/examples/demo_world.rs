//! Builds a self-contained test world: a fake game build, a locally signed mod list and a GTAVISTA_HOME
//! that points at it. Nothing outside `<dir>` is touched.
//!
//! ```text
//! cargo run -p aviary-core --example demo_world -- <dir> [--fresh] [--index <index.json>]
//! ```
//! Choose a new directory under an existing, disposable test folder. Start a debug build of the
//! app with the three printed `GTAVISTA_*` variables to isolate its data, discovery and registry.
//! `--fresh` leaves the game unregistered so the first-run wizard shows. `--index` signs a copy of a
//! real mod list (such as the published one) instead of the small made-up list, for screenshots.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use aviary_core::config::{AppConfig, Install, Origin};
use aviary_core::crypto;
use aviary_core::model::*;
use aviary_core::net::file_url;

fn zip(path: &Path, files: &[(&str, &[u8])]) {
    let mut z = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (n, d) in files {
        z.start_file(*n, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(d).unwrap();
    }
    z.finish().unwrap();
}

fn text(en: &str, nl: &str) -> Text {
    BTreeMap::from([
        ("en".to_string(), en.to_string()),
        ("nl".to_string(), nl.to_string()),
    ])
}

struct M<'a> {
    id: &'a str,
    name: &'a str,
    author: &'a str,
    kind: ModKind,
    category: &'a [&'a str],
    summary: (&'a str, &'a str),
    how: (&'a str, &'a str),
    files: &'a [(&'a str, &'a [u8])],
    install: &'a [(&'a str, &'a str)],
    requires: &'a [&'a str],
    claims: &'a [&'a str],
    status: BuildStatus,
    versions: &'a [&'a str],
    downloads: u64,
}

fn entry(dir: &Path, m: &M) -> ModEntry {
    let versions = m
        .versions
        .iter()
        .map(|v| {
            let zp = dir.join(format!("{}-{v}.zip", m.id));
            let files: Vec<(String, Vec<u8>)> = m
                .files
                .iter()
                .map(|(n, d)| (n.to_string(), [*d, format!("\n// {v}").as_bytes()].concat()))
                .collect();
            let refs: Vec<(&str, &[u8])> = files
                .iter()
                .map(|(n, d)| (n.as_str(), d.as_slice()))
                .collect();
            zip(&zp, &refs);
            ModVersion {
                identity: None,
                version: v.to_string(),
                released: format!(
                    "2026-12-0{}T12:00:00Z",
                    1 + m.versions.iter().position(|x| x == v).unwrap()
                ),
                asset: Asset {
                    url: file_url(&zp),
                    sha256: crypto::sha256_file(&zp).unwrap(),
                    size: fs::metadata(&zp).unwrap().len(),
                },
                builds: BTreeMap::from([("larpcity".to_string(), m.status)]),
                install: m
                    .install
                    .iter()
                    .map(|(f, t)| InstallRule {
                        from: f.to_string(),
                        to: t.to_string(),
                        program: false,
                    })
                    .collect(),
                keep_on_update: vec![],
                launch: vec![],
                installer: None,
                ini: vec![],
                extras: vec![],
                reviewed: Some(Review {
                    by: "demo".into(),
                    on: "2026-12-10".into(),
                    notes: String::new(),
                }),
                changelog: Some(text(
                    &format!("Version {v}: small fixes."),
                    &format!("Versie {v}: kleine fixes."),
                )),
                provides: vec![],
                available: true,
            }
        })
        .collect();
    ModEntry {
        schema: 1,
        id: m.id.into(),
        name: m.name.into(),
        author: m.author.into(),
        homepage: format!("https://github.com/{}/{}", m.author, m.id),
        license: "MIT".into(),
        kind: m.kind,
        category: m.category.iter().map(|s| s.to_string()).collect(),
        summary: text(m.summary.0, m.summary.1),
        description: Text::new(),
        how_to_use: text(m.how.0, m.how.1),
        images: vec![],
        claims: Claims {
            files: m.claims.iter().map(|s| s.to_string()).collect(),
            hotkeys: vec![],
        },
        requires: m
            .requires
            .iter()
            .map(|r| Requirement {
                id: r.to_string(),
                min: None,
            })
            .collect(),
        conflicts: vec![],
        versions,
        downloads: Some(m.downloads),
        repo_created: Some("2026-11-20T00:00:00Z".into()),
        stars: None,
        forks: None,
        external_stats: None,
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(
        args.next()
            .expect("usage: demo_world <dir> [--fresh] [--index <file>]"),
    );
    let rest: Vec<String> = args.collect();
    let fresh = rest.iter().any(|a| a == "--fresh");
    let real_index = rest
        .iter()
        .position(|a| a == "--index")
        .and_then(|i| rest.get(i + 1))
        .map(|f| fs::read_to_string(f).expect("read --index file"));
    // Reserve a new folder atomically. A typo must never clear or reuse an existing directory.
    if let Err(err) = fs::create_dir(&root) {
        eprintln!(
            "Choose a new demo directory. Could not create {} ({err})",
            root.display()
        );
        std::process::exit(1);
    }
    let root = std::path::absolute(root).unwrap();
    let assets = root.join("assets");
    fs::create_dir_all(&assets).unwrap();

    // A fake game build: just enough for detection. Never a real game file.
    let build = root.join("games").join("LarpDemo");
    fs::create_dir_all(build.join("bin")).unwrap();
    fs::write(build.join("bin/larp.exe"), b"not a real game").unwrap();
    fs::create_dir_all(build.join("bin/mods")).unwrap();
    fs::write(build.join("bin/mods/my_own_script.asi"), b"placed by hand").unwrap();

    let mods = [
        M {
            id: "vise",
            name: "VISE",
            author: "demo-authors",
            kind: ModKind::Framework,
            category: &["tools"],
            summary: (
                "Script loader other mods need.",
                "Scriptlader die andere mods nodig hebben.",
            ),
            how: (
                "Nothing to do: it starts with the game.",
                "Niets te doen: het start met het spel.",
            ),
            files: &[("xinput1_4.dll", b"vise loader"), ("vise.ini", b"[vise]")],
            install: &[
                ("xinput1_4.dll", "{exe}/xinput1_4.dll"),
                ("vise.ini", "{exe}/vise.ini"),
            ],
            requires: &[],
            claims: &["{exe}/xinput1_4.dll"],
            status: BuildStatus::Works,
            versions: &["1.0.0", "1.1.0"],
            downloads: 5200,
        },
        M {
            id: "first-person",
            name: "First Person Camera",
            author: "demo-authors",
            kind: ModKind::Mod,
            category: &["camera"],
            summary: (
                "Play the whole game in first person.",
                "Speel het hele spel in eerste persoon.",
            ),
            how: (
                "Press V to switch the camera.",
                "Druk op V om van camera te wisselen.",
            ),
            files: &[
                ("FirstPerson/first_person.asi", b"fp"),
                ("FirstPerson/first_person.json", b"{}"),
            ],
            install: &[("FirstPerson/**", "{mods}/")],
            requires: &["vise"],
            claims: &[],
            status: BuildStatus::Works,
            versions: &["2.0.0"],
            downloads: 3100,
        },
        M {
            id: "radio-plus",
            name: "Radio Plus",
            author: "demo-radio",
            kind: ModKind::Mod,
            category: &["music"],
            summary: (
                "Add your own songs to the car radio.",
                "Zet je eigen liedjes op de autoradio.",
            ),
            how: (
                "Put mp3 files in the RadioPlus folder.",
                "Zet mp3-bestanden in de map RadioPlus.",
            ),
            files: &[("radio_plus.asi", b"radio")],
            install: &[("radio_plus.asi", "{mods}/radio_plus.asi")],
            requires: &[],
            claims: &[],
            status: BuildStatus::Untested,
            versions: &["0.9.0", "1.0.0"],
            downloads: 900,
        },
        M {
            id: "vicehook",
            name: "ViceHook",
            author: "demo-hook",
            kind: ModKind::Framework,
            category: &["tools"],
            summary: (
                "Another loader. Uses the same spot as VISE.",
                "Een andere lader. Gebruikt dezelfde plek als VISE.",
            ),
            how: ("Nothing to do.", "Niets te doen."),
            files: &[("xinput1_4.dll", b"vicehook"), ("vicehook.ini", b"[hook]")],
            install: &[
                ("xinput1_4.dll", "{exe}/xinput1_4.dll"),
                ("vicehook.ini", "{exe}/vicehook.ini"),
            ],
            requires: &[],
            claims: &["{exe}/xinput1_4.dll"],
            status: BuildStatus::Works,
            versions: &["3.0.0"],
            downloads: 1500,
        },
    ];
    let entries: Vec<ModEntry> = mods.iter().map(|m| entry(&assets, m)).collect();

    let (sk, pk) = crypto::generate_keypair();
    let index = match real_index {
        Some(json) => serde_json::from_str::<Index>(&json).expect("--index is not a mod list"),
        None => Index {
            schema: 1,
            generated: "2026-12-12T00:00:00Z".into(),
            builds: aviary_core::catalog::default_builds(),
            mods: entries,
            framework_rules: None,
        },
    };
    aviary_core::catalog::write_signed_index(&index, &sk, &root.join("registry")).unwrap();

    let home = root.join("home");
    let exe = build.join("bin/larp.exe");
    let mut cfg = AppConfig {
        official_index_url: Some(file_url(&root.join("registry/index.json"))),
        ..Default::default()
    };
    if !fresh {
        cfg.upsert_install(Install {
            id: Install::id_for(&exe),
            build_id: "larpcity".into(),
            exe,
            label: "LarpDemo (LarpCity)".into(),
            origin: Origin::Manual,
            mods_dir: None,
            version: None,
        });
        cfg.first_run_done = true;
    }
    cfg.save(&home.join("config.json")).unwrap();

    println!("GTAVISTA_HOME={}", home.display());
    println!("GTAVISTA_LOCALAPPDATA={}", root.display());
    println!("GTAVISTA_OFFICIAL_KEY={pk}");
    println!("GAME={}", build.display());
}
