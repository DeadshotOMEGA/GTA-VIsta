use super::*;
use serde_json::{Value, json};
use tempfile::tempdir;

fn check(id: &str, state: &str, text: &str) -> Value {
    json!({"id":id,"status":state,"severity":state,"message":text,"fix":"run an unsafe command"})
}

fn health_report(root: &Path, checks: Vec<Value>) -> Value {
    let n = |s: &str| checks.iter().filter(|c| c["status"] == s).count();
    let status = if n("error") > 0 {
        "unhealthy"
    } else if n("warn") > 0 {
        "warnings"
    } else {
        "healthy"
    };
    json!({
        "schema":"vise.doctor.v1","platform":"windows","target":root,"requested_target":root,
        "redirected":false,"summary":{"warnings":n("warn"),"errors":n("error"),"ok":n("ok")},
        "status":status,"checks":checks
    })
}

fn probe(root: &Path, d: &Value, exit: i32) -> Result<Doctor> {
    doctor(d.to_string().as_bytes(), exit, root, "test")
}

#[test]
fn caller_and_tool_must_agree_on_target_build_summary_and_exit() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let d = health_report(
        root,
        vec![
            check(
                "core.runtime",
                "error",
                "Missing vise_core.dll core runtime",
            ),
            check("core.xinput_proxy", "ok", "Proxy present"),
        ],
    );
    let r = probe(root, &d, 1).unwrap();
    assert_eq!(r.findings[0].severity, "error");
    assert_eq!(r.findings[1].severity, "ok");
    assert!(probe(root, &d, 0).is_err());
    assert!(probe(root, &d, 2).is_err());
    assert!(doctor(b"{", 1, root, "test").is_err());
    for (key, value) in [
        ("schema", json!("other")),
        ("platform", json!("linux")),
        ("redirected", json!(true)),
        ("target", json!(root.join("bin"))),
        ("requested_target", json!(root.join("other"))),
        ("profiles", json!({"build_profile":{"build":"9.9.9.9"}})),
        ("summary", json!({"warnings":9,"errors":1,"ok":1})),
    ] {
        let mut invalid = d.clone();
        invalid[key] = value;
        assert!(probe(root, &invalid, 1).is_err(), "{key}");
    }
}

#[test]
fn doctor_groups_log_evidence_and_accounts_for_vicehook_entry_points() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join("plugins")).unwrap();
    fs::write(root.join("plugins/HudMeters.asi"), b"test").unwrap();
    fs::write(root.join("vise.log"),"vise_core bootstrap started\n[WARN] script ticks paused: waiting\n[INFO] script ticks resumed: ok\n[INFO] [ViceHook notify] HUD Meters on\n").unwrap();
    let mut hud = check(
        "plugin.HudMeters.asi",
        "warn",
        "Plugin valid without 'vise_plugin_init'",
    );
    hud["path"] = json!(root.join("plugins/HudMeters.asi"));
    let d = health_report(
        root,
        vec![
            check(
                "log.warn",
                "warn",
                "vise.log:2: script ticks paused: waiting",
            ),
            check("log.warn", "warn", "vise.log:8: perf hitch: first"),
            check("log.warn", "warn", "vise.log:9: perf hitch: second"),
            check(
                "log.warn",
                "warn",
                r"vise.log:10: game ui picture: C:\Users\Someone\private.png",
            ),
            check(
                "log.warn",
                "warn",
                "vise.log:11: native watch skipped: unknown",
            ),
            check("log.error", "error", "vise.log:12: old error"),
            hud,
        ],
    );
    let report = probe(root, &d, 1).unwrap();
    let find = |prefix: &str| {
        report
            .findings
            .iter()
            .find(|f| f.id.starts_with(prefix))
            .unwrap()
    };
    assert_eq!(report.warnings, 6);
    assert_eq!(find("log.warn:performance").count, 2);
    assert_eq!(find("log.warn:recovered").severity, "info");
    assert_eq!(find("log.warn:watch").severity, "review");
    assert_eq!(
        find("plugin.Hud").path.as_deref(),
        Some("{exe}/plugins/HudMeters.asi")
    );
    assert_eq!(find("plugin.Hud").severity, "info");
    for f in &report.findings {
        assert!(matches!(f.severity.as_str(), "review" | "info"));
        for text in &f.evidence {
            assert!(!text.contains("Someone") && !text.contains("unsafe command"));
        }
    }
}

#[test]
fn vicehook_requires_matching_rules_and_current_evidence() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join("plugins")).unwrap();
    let mut checks = vec![];
    for filename in ["PersistentCars.asi", "RealBrands_BySFXenzo.asi"] {
        let p = root.join("plugins").join(filename);
        fs::write(&p, b"test").unwrap();
        let mut c = check(
            &format!("plugin.{filename}"),
            "warn",
            "Plugin valid without 'vise_plugin_init'",
        );
        c["path"] = json!(p);
        checks.push(c);
    }
    let d = health_report(root, checks);
    let log = root.join("vise.log");
    let event =
        "vise_core bootstrap started\n[INFO] [ViceHook] Persistent Cars: started (details)\n";
    fs::write(&log, event).unwrap();
    let result = probe(root, &d, 0).unwrap();
    let cars = result
        .findings
        .iter()
        .find(|f| f.title.contains("Persistent Cars"))
        .unwrap();
    assert_eq!(cars.severity, "info");
    assert!(cars.detail.contains("earlier setup"));
    assert!(
        result
            .findings
            .iter()
            .any(|f| f.id.contains("RealBrands") && f.severity == "review")
    );
    let update = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    fs::File::options()
        .write(true)
        .open(root.join("plugins/PersistentCars.asi"))
        .unwrap()
        .set_modified(update)
        .unwrap();
    assert!(
        probe(root, &d, 0)
            .unwrap()
            .findings
            .iter()
            .all(|f| f.severity == "review")
    );
    fs::write(&log, format!("{event}vise_core bootstrap started\n")).unwrap();
    assert!(
        probe(root, &d, 0)
            .unwrap()
            .findings
            .iter()
            .any(|f| f.detail.contains("no matching startup"))
    );
}

#[test]
fn independent_verification_checks_kerosene_assets_and_reports_modified_watches() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let asset = "plugins/Kerosene/banner.png";
    let profile = "profiles/1.0.2.1.json";
    let manifest = ".vise-install-manifest.json";
    fs::create_dir_all(root.join("plugins/Kerosene")).unwrap();
    fs::create_dir_all(root.join("profiles")).unwrap();
    fs::write(root.join(asset), b"asset").unwrap();
    fs::write(
        root.join(profile),
        br#"{"hooks":{"native_watch":[{"name":"STATS::_STAT_FISH_CAUGHT"}]}}"#,
    )
    .unwrap();
    fs::write(root.join(manifest),json!({
        "schema":"vise.installer_manifest.v1","installed_files":[asset,profile],
        "file_hashes":{(profile):crate::crypto::sha256_bytes(b"original"),(asset):crate::crypto::sha256_bytes(b"asset")}
    }).to_string()).unwrap();
    let mut d = health_report(
        root,
        vec![
            check("manifest.integrity", "warn", "invalid file path at entry 1"),
            check("manifest.modified", "warn", "Modified profile"),
        ],
    );
    d["manifest"] = json!({"source":manifest,"checked":1});
    let r = probe(root, &d, 0).unwrap();
    assert!(
        r.findings
            .iter()
            .any(|f| f.title.contains("fishing watches"))
    );
    assert!(
        r.findings
            .iter()
            .any(|f| f.id.starts_with("manifest.integrity:") && f.severity == "info")
    );
    assert!(
        r.findings
            .iter()
            .any(|f| f.id.starts_with("manifest.check:") && f.detail.contains("1 of 2"))
    );
    fs::write(root.join(asset), b"changed").unwrap();
    assert!(
        probe(root, &d, 0)
            .unwrap()
            .findings
            .iter()
            .all(|f| f.severity == "review")
    );
    fs::write(root.join(manifest),json!({
        "schema":"vise.installer_manifest.v1","installed_files":["../out"],"file_hashes":{"../out":crate::crypto::sha256_bytes(b"x")}
    }).to_string()).unwrap();
    assert!(
        probe(root, &d, 0)
            .unwrap()
            .findings
            .iter()
            .any(|f| f.evidence.iter().any(|s| s.contains("Invalid record")))
    );
}

const FILE: &str = "scripts/sample.luau";

fn diagnostic(rule: &str, line: usize, column: usize) -> Value {
    json!({"file":FILE,"rule":rule,"line":line,"column":column,"severity":"error","message":"An original finding"})
}

fn script_report(rows: Vec<Value>) -> Value {
    json!({
        "schema":"vise.luau-validator.v1","build":GAME_BUILD,"files":[FILE],"strict":false,
        "summary":{"files_scanned":1,"errors":rows.len(),"warnings":0},
        "passed":rows.is_empty(),"diagnostics":rows
    })
}

fn script_probe(root: &Path, d: &Value, source: &str, exit: i32) -> Result<ScriptCheck> {
    let files = [(format!("{{exe}}/{FILE}"), source.into())];
    Ok(validate(d.to_string().as_bytes(), exit, root, &files, "test")?.remove(0))
}

#[test]
fn validator_rejects_wrong_paths_empty_scans_and_invalid_locations() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let mut d = script_report(vec![]);
    d["files"] = json!([root.join(FILE)]);
    assert_eq!(script_probe(root, &d, "ok", 0).unwrap().status, "passed");
    for files in [
        json!([]),
        json!(["other/sample.luau"]),
        json!(["scripts/../sample.luau"]),
        json!([FILE, FILE]),
    ] {
        d["files"] = files;
        assert!(script_probe(root, &d, "ok", 0).is_err());
    }
    for (line, col) in [(0, 1), (1, 0), (2, 1), (1, 80)] {
        let d = script_report(vec![diagnostic("test", line, col)]);
        assert!(script_probe(root, &d, "ok", 1).is_err());
    }
    let d = script_report(vec![diagnostic("unknown-vise-api", 1, 1)]);
    assert_eq!(
        script_probe(root, &d, "vise.missing()", 1).unwrap().status,
        "error"
    );
    assert!(script_probe(root, &d, "vise.missing()", 2).is_err());
    let mut warning = script_report(vec![diagnostic("new-rule", 1, 1)]);
    warning["passed"] = json!(true);
    warning["summary"] = json!({"files_scanned":1,"warnings":1,"errors":0});
    warning["diagnostics"][0]["severity"] = json!("warning");
    assert_eq!(
        script_probe(root, &warning, "ok", 0).unwrap().status,
        "review"
    );
}

#[test]
fn distinguish_guarded_timers_interpolation_model_data_and_an_unguarded_fallback() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join("profiles")).unwrap();
    fs::write(
        root.join("profiles/natives.1.0.2.1.json"),
        json!({
            "schema":"vise.native_map.v1","build":GAME_BUILD,
            "natives":[{"name":"ENTITY::GET_LEFT_HAND"},{"name":"ENTITY::GET_RIGHT_HAND"}]
        })
        .to_string(),
    )
    .unwrap();
    let source = r#"if type(os) == "table" and type(os.clock) == "function" then return os.clock() end
call("ENTITY::GET_" .. side .. "_HAND")
held("LEFT")
held("RIGHT")
local SHOP_MODEL = {"0xABCDEF0123456789"}
if stats.uptime_ms then return stats.uptime_ms end
return os.clock()"#;
    let mut dynamic = diagnostic("unknown-native-name", 2, 6);
    dynamic["native"] = json!("ENTITY::GET_");
    let mut model = diagnostic("unknown-native-hash", 5, 20);
    model["hash"] = json!("0xABCDEF0123456789");
    let d = script_report(vec![
        diagnostic("sandbox-missing-library", 1, 33),
        diagnostic("sandbox-missing-library", 1, 69),
        dynamic,
        model,
        diagnostic("sandbox-missing-library", 7, 8),
    ]);
    let report = script_probe(root, &d, source, 1).unwrap();
    assert_eq!(report.status, "review");
    assert_eq!(report.findings.len(), 5);
    let f = &report.findings;
    assert_ne!(f[0].id, f[1].id);
    assert!(f[2].detail.contains("GET_LEFT_HAND") && f[2].detail.contains("GET_RIGHT_HAND"));
    assert!(f[3].id.contains(":model:"));
    assert!(f[..4].iter().all(|f| f.severity == "info"));
    assert!(f[4].id.contains(":fallback:") && f[4].severity == "review");
    assert!(f.iter().all(|f| f.excerpt.is_none()));
}
