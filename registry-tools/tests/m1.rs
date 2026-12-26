//! Registry tool acceptance tests (handoff M1), on fake zips only.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::Command;

use aviary_core::model::ModEntry;

const BIN: &str = env!("CARGO_BIN_EXE_registry-tools");

fn zip(path: &Path, files: &[(&str, &[u8])]) {
    let f = fs::File::create(path).unwrap();
    let mut z = zip::ZipWriter::new(f);
    for (n, d) in files {
        z.start_file(*n, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(d).unwrap();
    }
    z.finish().unwrap();
}

fn entry_json(id: &str, sha: &str, size: u64, install_to: &str) -> String {
    format!(
        r#"{{
  "schema": 1, "id": "{id}", "name": "Test {id}", "author": "tester",
  "homepage": "https://github.com/tester/{id}", "license": "MIT",
  "summary": {{ "en": "A test mod.", "nl": "Een testmod." }},
  "how_to_use": {{ "en": "Press F4." }},
  "versions": [{{
    "version": "1.0.0", "released": "2026-12-12",
    "asset": {{ "url": "https://github.com/tester/{id}/releases/download/v1.0.0/{id}.zip", "sha256": "{sha}", "size": {size} }},
    "builds": {{ "larpcity": "works" }},
    "install": [{{ "from": "{id}.asi", "to": "{install_to}" }}]
  }}]
}}"#
    )
}

fn registry(dir: &Path) {
    fs::create_dir_all(dir.join("mods")).unwrap();
    fs::write(dir.join("builds.json"), aviary_core::DEFAULT_BUILDS).unwrap();
}

fn run(args: &[&str], cwd: &Path) -> (bool, String) {
    let out = Command::new(BIN)
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap();
    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

#[test]
fn reviewed_rules_pass_through_the_index_without_adding_mods() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    registry(root);
    let mut builds: serde_json::Value = serde_json::from_str(aviary_core::DEFAULT_BUILDS).unwrap();
    builds["framework_rules"] = serde_json::json!({
        "revision": 1,
        "frameworks": [{
            "id": "vise", "name": "VISE", "files": ["vise_core.dll"],
            "sources": ["https://github.com/letilav0/VISE"], "requires": []
        }],
        "mods": [{
            "id": "vanity", "name": "VanIty", "files": ["VanIty.asi"],
            "sources": ["https://github.com/properrrr/VanIty"],
            "requires": [{"any_of": ["vise"], "optional": false}]
        }]
    });
    let path = root.join("builds.json");
    fs::write(&path, builds.to_string()).unwrap();
    for command in ["validate", "build-index"] {
        let (ok, out) = run(&[command, "."], root);
        assert!(ok, "{out}");
    }
    let built: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("dist/index.json")).unwrap()).unwrap();
    assert_eq!(built["framework_rules"], builds["framework_rules"]);
    assert_eq!(built["mods"], serde_json::json!([]));
    builds["framework_rules"]["mods"][0]["requires"][0]["any_of"][0] = "typo".into();
    fs::write(&path, builds.to_string()).unwrap();
    for command in ["validate", "build-index"] {
        assert!(!run(&[command, "."], root).0);
    }
}

#[test]
fn invalid_entries_are_rejected_with_clear_messages() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    registry(r);
    fs::write(
        r.join("mods/escape.json"),
        entry_json("escape", &"a".repeat(64), 10, "{exe}/../evil.dll"),
    )
    .unwrap();
    fs::write(
        r.join("mods/badhash.json"),
        entry_json("badhash", "XYZ", 10, "{mods}/"),
    )
    .unwrap();
    fs::write(
        r.join("mods/wrongname.json"),
        entry_json("other-id", &"a".repeat(64), 10, "{mods}/"),
    )
    .unwrap();
    let (ok, out) = run(&["validate", "."], r);
    assert!(!ok);
    assert!(
        out.contains("mods/escape.json") && out.contains("'..'"),
        "{out}"
    );
    assert!(out.contains("sha256 must be 64 lower-case hex"), "{out}");
    assert!(out.contains("must match the id"), "{out}");
}

#[test]
fn archive_checks_catch_hash_missing_file_and_zip_slip() {
    let t = tempfile::tempdir().unwrap();
    let good = t.path().join("good.zip");
    zip(&good, &[("camera.asi", b"cam")]);
    let sha = aviary_core::crypto::sha256_file(&good).unwrap();
    let size = fs::metadata(&good).unwrap().len();

    let ok: ModEntry = serde_json::from_str(&entry_json("camera", &sha, size, "{mods}/")).unwrap();
    assert!(aviary_core::validate::check_asset(&ok, "1.0.0", &good).is_empty());

    let wrong: ModEntry =
        serde_json::from_str(&entry_json("camera", &"0".repeat(64), size, "{mods}/")).unwrap();
    let p = aviary_core::validate::check_asset(&wrong, "1.0.0", &good);
    assert!(p.iter().any(|x| x.contains("sha256 is")), "{p:?}");

    let missing: ModEntry =
        serde_json::from_str(&entry_json("other", &sha, size, "{mods}/")).unwrap();
    let p = aviary_core::validate::check_asset(&missing, "1.0.0", &good);
    assert!(p.iter().any(|x| x.contains("not in the archive")), "{p:?}");

    let slip = t.path().join("slip.zip");
    zip(&slip, &[("../../camera.asi", b"evil")]);
    let slip_entry: ModEntry = serde_json::from_str(&entry_json(
        "camera",
        &aviary_core::crypto::sha256_file(&slip).unwrap(),
        fs::metadata(&slip).unwrap().len(),
        "{mods}/",
    ))
    .unwrap();
    let p = aviary_core::validate::check_asset(&slip_entry, "1.0.0", &slip);
    assert!(p.iter().any(|x| x.contains("unsafe archive")), "{p:?}");
}

#[test]
fn signed_index_and_one_changed_byte() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    registry(r);
    fs::write(
        r.join("mods/camera.json"),
        entry_json("camera", &"a".repeat(64), 10, "{mods}/"),
    )
    .unwrap();
    let (ok, out) = run(&["validate", "."], r);
    assert!(ok, "{out}");
    let (ok, out) = run(&["build-index", ".", "--out", "dist"], r);
    assert!(ok, "{out}");
    let (ok, out) = run(&["keygen", "--secret-out", "secret.key"], r);
    assert!(ok, "{out}");
    let pk = out
        .lines()
        .find_map(|l| l.strip_prefix("public key: "))
        .unwrap()
        .trim()
        .to_string();
    let (ok, out) = run(&["sign", "dist/index.json", "--key-file", "secret.key"], r);
    assert!(ok, "{out}");
    let (ok, out) = run(&["verify", "dist/index.json", "--public-key", &pk], r);
    assert!(ok, "{out}");

    let idx = r.join("dist/index.json");
    let mut bytes = fs::read(&idx).unwrap();
    let pos = bytes.iter().position(|b| *b == b'c').unwrap();
    bytes[pos] = b'C';
    fs::write(&idx, bytes).unwrap();
    let (ok, out) = run(&["verify", "dist/index.json", "--public-key", &pk], r);
    assert!(!ok && out.contains("does NOT match"), "{out}");
}

#[test]
fn draft_guesses_placement_from_a_release_zip() {
    let t = tempfile::tempdir().unwrap();
    let z = t.path().join("Kerosene-1.0-larp.zip");
    zip(
        &z,
        &[
            ("bin/xinput1_4.dll", b"x"),
            ("mods/Kerosene/k.asi", b"k"),
            ("install.bat", b"echo"),
        ],
    );
    let out_file = t.path().join("kerosene.json");
    let (ok, out) = run(
        &[
            "draft",
            "--repo",
            "ACDevkit/Kerosene",
            "--tag",
            "1.0",
            "--zip",
            z.to_str().unwrap(),
            "--url",
            "https://github.com/ACDevkit/Kerosene/releases/download/v1.0/Kerosene-1.0-larp.zip",
            "--out",
            out_file.to_str().unwrap(),
        ],
        t.path(),
    );
    assert!(ok, "{out}");
    let e: ModEntry = serde_json::from_slice(&fs::read(&out_file).unwrap()).unwrap();
    let v = &e.versions[0];
    assert!(
        v.install
            .iter()
            .any(|r| r.from == "bin/xinput1_4.dll" && r.to == "{exe}/xinput1_4.dll")
    );
    assert!(
        v.install
            .iter()
            .any(|r| r.from == "mods/**" && r.to == "{mods}/")
    );
    assert_eq!(e.claims.files, vec!["{exe}/xinput1_4.dll"]);
    assert_eq!(
        v.asset.sha256,
        aviary_core::crypto::sha256_file(&z).unwrap()
    );
    assert!(
        out.contains("install.bat") && out.contains("not installed"),
        "{out}"
    );
}

#[test]
fn watch_diffs_two_versions() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("a.zip");
    let b = t.path().join("b.zip");
    zip(&a, &[("mods/K/k.asi", b"1"), ("mods/K/old.dat", b"x")]);
    zip(&b, &[("mods/K/k.asi", b"22"), ("mods/K/new.dat", b"y")]);
    let (ok, out) = run(
        &["watch", "--diff", a.to_str().unwrap(), b.to_str().unwrap()],
        t.path(),
    );
    assert!(ok, "{out}");
    assert!(
        out.contains("**Added** (1)") && out.contains("mods/K/new.dat"),
        "{out}"
    );
    assert!(
        out.contains("**Removed** (1)") && out.contains("mods/K/old.dat"),
        "{out}"
    );
    assert!(out.contains("mods/K/k.asi (1 -> 2 bytes)"), "{out}");
}
