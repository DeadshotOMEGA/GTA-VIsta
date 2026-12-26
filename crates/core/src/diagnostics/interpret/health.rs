use super::*;
use crate::framework_rules::{FrameworkRules, ModRule};
use integrity::Audit;

#[derive(Deserialize)]
struct Report {
    schema: String,
    platform: String,
    target: String,
    requested_target: String,
    redirected: bool,
    status: String,
    summary: Counts,
    checks: Vec<Check>,
    manifest: Option<integrity::Coverage>,
    profiles: Option<Profiles>,
}

#[derive(Deserialize)]
struct Counts {
    ok: usize,
    #[serde(flatten)]
    counts: Summary,
}

#[derive(Deserialize)]
struct Profiles {
    // VISE can omit the parsed profile when reporting a damaged installation.
    build_profile: Option<Build>,
    natives_catalog: Option<Build>,
}

#[derive(Deserialize)]
struct Build {
    build: Option<String>,
}

#[derive(Deserialize)]
struct Check {
    id: String,
    status: String,
    severity: String,
    message: String,
    path: Option<String>,
    // Never display or act on the upstream CLI's suggested shell commands.
}

fn category(id: &str) -> &'static str {
    match id.split('.').next().unwrap_or_default() {
        "config" => "configuration",
        "compat" => "compatibility",
        "plugin" | "plugins" => "plugins",
        "script" | "scripts" | "lib_module" => "scripts",
        "manifest" => "integrity",
        "log" | "runtime" => "runtime",
        _ => "installation",
    }
}

fn group(groups: &mut BTreeMap<String, Finding>, mut finding: Finding, text: String) {
    let f = groups.entry(finding.id.clone()).or_insert_with(|| {
        finding.count = 0;
        finding
    });
    f.count += 1;
    if f.evidence.len() < 10 && !f.evidence.contains(&text) {
        f.evidence.push(text);
    }
}

fn runtime(c: &Check, resume: Option<usize>) -> Finding {
    let (line, text) = c
        .message
        .strip_prefix("vise.log:")
        .and_then(|s| s.split_once(':'))
        .and_then(|(n, s)| Some((n.parse::<usize>().ok()?, s.trim())))
        .unwrap_or((0, ""));
    let (kind, title, detail, level) = if text.starts_with("game ui picture:")
        || text.starts_with("game ui atlas:")
        || text.starts_with("game ui phone:")
    {
        (
            "interface",
            "Interface activity",
            "The log includes interface rendering, asset or phone events. Check the display if something looks wrong.",
            "info",
        )
    } else if text.starts_with("perf hitch:") {
        (
            "performance",
            "Performance hitches",
            "VISE observed long frames. A busy frame does not identify a failing mod.",
            "review",
        )
    } else if text.starts_with("script ticks paused:")
        && line > 0
        && resume.is_some_and(|n| n > line)
    {
        (
            "recovered",
            "Script updates resumed",
            "VISE recorded a pause followed by a recovery.",
            "info",
        )
    } else if text.starts_with("native watch skipped:") {
        (
            "watch",
            "Native watch skipped",
            "A monitoring hook could not attach. A mod may already be observing this function. This does not establish a gameplay failure.",
            "review",
        )
    } else {
        (
            "other",
            if c.id == "log.error" {
                "Logged errors"
            } else {
                "Logged warnings"
            },
            "These are historical observations. Check the most recent game session before attributing them to a current mod.",
            "review",
        )
    };
    Finding {
        id: format!("{}:{kind}", c.id),
        category: "runtime".into(),
        severity: level.into(),
        title: title.into(),
        detail: detail.into(),
        action: "Open runtime logs to review the original lines and surrounding events.".into(),
        component: Some("vise".into()),
        ..Default::default()
    }
}

// A plain ASI can register with ViceHook instead of exporting VISE's entry point.
// Match the signed requirement, the exact plugin file and its own startup marker.
fn vicehook_plugin<'a>(rules: &'a FrameworkRules, c: &Check, root: &Path) -> Option<&'a ModRule> {
    if c.status != "warn" || !c.message.contains("without 'vise_plugin_init'") {
        return None;
    }
    let name = c.id.strip_prefix("plugin.")?;
    let path = relative(root, c.path.as_deref()?)?;
    if !path.eq_ignore_ascii_case(&format!("plugins/{name}")) {
        return None;
    }
    rules.mods.iter().find(|r| {
        r.files.iter().any(|f| f.eq_ignore_ascii_case(name))
            && (r.builds.is_empty() || r.builds.iter().any(|b| b == GAME_BUILD))
            && r.requires
                .iter()
                .any(|need| !need.optional && need.any_of.iter().any(|p| p == "vicehook"))
    })
}

fn vicehook_evidence(
    rule: &ModRule,
    session: &str,
    root: &Path,
    id: &str,
) -> (&'static str, &'static str) {
    let prefix = match rule.id.as_str() {
        "hud-meters" => "[ViceHook notify] HUD Meters on",
        "persistent-cars" => "[ViceHook] Persistent Cars: started",
        "glove-compartment" => "[ViceHook] Gloves ",
        "too-much-baggage" => "[ViceHook] Stash Bag ",
        "wardrobe-studio" => "[ViceHook] WardrobeStudio: Wardrobe Studio ",
        _ => "",
    };
    if prefix.is_empty()
        || !session
            .lines()
            .any(|l| l.trim_start_matches("[INFO] ").starts_with(prefix))
    {
        return (
            "review",
            "The signed rule lists ViceHook. A VISE entry point may be unnecessary, but no matching startup was found in the last session.",
        );
    }
    let last = fs::metadata(root.join("vise.log"))
        .and_then(|m| m.modified())
        .ok();
    let current = |file: &Path| {
        plain(file, false)
            && fs::metadata(file)
                .and_then(|m| m.modified())
                .is_ok_and(|time| last.is_some_and(|t| time <= t))
    };
    if !current(&root.join("plugins").join(id.trim_start_matches("plugin."))) {
        return (
            "review",
            "The signed rule lists ViceHook. An older launch reported startup, but the current plugin file needs a new session to verify it.",
        );
    }
    if !current(&root.join("vise_core.dll")) || !current(&root.join("ViceHook.dll")) {
        return (
            "info",
            "The signed rule lists ViceHook, so a VISE entry point may be unnecessary. Startup was logged on an earlier setup. The current loader has not been verified in game.",
        );
    }
    (
        "info",
        "The signed rule lists ViceHook. The mod reported startup via ViceHook in the last session despite the missing VISE entry point.",
    )
}

// Only deterministic current-file failures become new sidebar issues. Doctor
// reads previous log sessions, ignores the native mod root, and uses different
// conventions for disabled files. All other reports stay local to Diagnostics.
fn interpret(
    c: &Check,
    root: &Path,
    audit: &Audit,
    session: &str,
    rules: &FrameworkRules,
) -> Finding {
    let cat = category(&c.id);
    let (mut title, mut action) = match cat {
        "configuration" => (
            "VISE configuration",
            "Compare this setting with the VISE documentation.",
        ),
        "compatibility" => (
            "Loader compatibility",
            "Review the selected provider in Frameworks.",
        ),
        "plugins" => (
            "Plugin check",
            "Review the installed file and its loader in Installations.",
        ),
        "scripts" => (
            "Script dependencies",
            "Check installed scripts and their libraries in Installations.",
        ),
        "integrity" => (
            "Installer record",
            "Review file changes before restoring or replacing anything.",
        ),
        "runtime" => (
            "Runtime observation",
            "Compare this with the latest runtime log.",
        ),
        _ => (
            "VISE installation",
            "Review the selected runner and VISE installation.",
        ),
    };
    let mut level = if c.status == "error"
        && (matches!(
            c.id.as_str(),
            "core.runtime"
                | "core.xinput_proxy"
                | "config.vise_ini"
                | "profiles.natives"
                | "profiles.build"
        ) || c.id.starts_with("plugins.zero_byte.")
            || c.id.starts_with("plugin."))
    {
        "error"
    } else {
        "review"
    };
    let mut message = note(root, &c.message);
    let via_vice = vicehook_plugin(rules, c, root);
    let plugin_title;
    if c.id == "manifest.integrity"
        && audit.excluded_assets > 0
        && c.message.contains("invalid file path at entry")
    {
        title = "Kerosene assets verified";
        message = format!(
            "Doctor rejected paths in this installer record. VIsta verified {} Kerosene asset files independently.",
            audit.excluded_assets
        );
        level = "info";
        action = "Keep the assets in place. The affected files match their recorded hashes.";
    } else if c.id == "manifest.modified" && audit.fishing {
        title = "Modified profile with fishing watches";
        message =
            "The build profile changed and includes fishing watches. Check for intentional edits."
                .into();
    } else if let Some(rule) = via_vice {
        plugin_title = format!("{} · ViceHook", rule.name);
        title = &plugin_title;
        let (severity, detail) = vicehook_evidence(rule, session, root, &c.id);
        message = detail.into();
        level = severity;
        action = "Review the ViceHook provider and check the next session after updates.";
    }
    let component = match cat {
        "compatibility" => "vise-vicehook",
        "scripts" => "vise-luau",
        "plugins" if via_vice.is_some() => "vise-vicehook",
        _ => "vise",
    };
    let path = c
        .path
        .as_deref()
        .and_then(|p| relative(root, p))
        .filter(|rel| {
            rel.split_once('/').is_some_and(|(dir, name)| {
                let lower = name.to_ascii_lowercase();
                !name.contains('/')
                    && ((dir == "scripts" && lower.ends_with(".luau"))
                        || (dir == "plugins"
                            && (lower.ends_with(".asi") || lower.ends_with(".dll"))))
            })
        })
        .map(|rel| format!("{{exe}}/{rel}"));
    Finding {
        id: format!(
            "{}:{}",
            c.id,
            path.as_deref().unwrap_or(component).to_lowercase()
        ),
        category: cat.into(),
        severity: level.into(),
        title: title.into(),
        detail: message,
        action: action.into(),
        path,
        component: Some(component.into()),
        ..Default::default()
    }
}

pub(in crate::diagnostics) fn doctor(
    data: &[u8],
    exit: i32,
    root: &Path,
    checked_at: &str,
) -> Result<Doctor> {
    let report: Report = serde_json::from_slice(data).map_err(|_| invalid())?;
    let target = normalized(root.to_str().ok_or_else(invalid)?);
    let errors = report.checks.iter().filter(|c| c.status == "error").count();
    let warnings = report.checks.iter().filter(|c| c.status == "warn").count();
    let ok = report.checks.len() - errors - warnings;
    let status = if errors != 0 {
        "unhealthy"
    } else if warnings != 0 {
        "warnings"
    } else {
        "healthy"
    };
    if report.schema != "vise.doctor.v1"
        || report.platform != "windows"
        || report.redirected
        || normalized(&report.target) != target
        || normalized(&report.requested_target) != target
        || report.checks.is_empty()
        || report.checks.len() > 8192
        || report.status != status
        || ok != report.summary.ok
        || !report.summary.counts.matches(warnings, errors, exit)
        || report.profiles.is_some_and(|p| {
            [p.build_profile, p.natives_catalog]
                .into_iter()
                .flatten()
                .any(|b| b.build.is_some_and(|s| s != GAME_BUILD))
        })
        || report.checks.iter().any(|c| {
            c.severity != c.status
                || !matches!(c.status.as_str(), "ok" | "warn" | "error")
                || c.message.trim().is_empty()
                || c.id.is_empty()
                || c.id.len() > 384
                || c.id.contains(['/', '\\', ':'])
                || c.id.chars().any(char::is_control)
        })
    {
        return Err(invalid());
    }
    let audit = integrity::inspect(root, report.manifest.as_ref());
    let log = bounded(&root.join("vise.log"), 8 << 20).unwrap_or_default();
    let log = String::from_utf8_lossy(&log);
    let session = log
        .rsplit_once("vise_core bootstrap started")
        .map_or("", |(_, s)| s);
    let rules = crate::framework_rules::bundled()?;
    let resume = log
        .lines()
        .enumerate()
        .filter_map(|(i, s)| s.contains("script ticks resumed:").then_some(i + 1))
        .last();
    let mut groups = BTreeMap::new();
    for c in &report.checks {
        let cat = category(&c.id);
        let evidence = format!("{} · {} · {}", c.status, c.id, note(root, &c.message));
        let finding = if c.status == "ok" {
            Finding {
                id: format!("ok:{cat}"),
                category: cat.into(),
                severity: "ok".into(),
                title: "Successful checks".into(),
                detail: "Doctor reported no problems in these checks.".into(),
                ..Default::default()
            }
        } else if matches!(c.id.as_str(), "log.warn" | "log.error") {
            runtime(c, resume)
        } else {
            interpret(c, root, &audit, session, &rules)
        };
        group(&mut groups, finding, evidence);
    }
    let mut findings: Vec<_> = groups.into_values().collect();
    findings.extend(audit.summary);
    findings.sort_by_key(|f| match f.severity.as_str() {
        "error" => 0,
        "warning" => 1,
        "review" => 2,
        "info" => 3,
        _ => 4,
    });
    Ok(Doctor {
        checked_at: checked_at.into(),
        ok,
        warnings,
        errors,
        findings,
        ..Default::default()
    })
}
