use super::*;

#[derive(Deserialize)]
struct Report {
    schema: String,
    build: String,
    passed: bool,
    strict: bool,
    summary: Counts,
    files: Vec<String>,
    diagnostics: Vec<Diagnostic>,
}

#[derive(Deserialize)]
struct Counts {
    #[serde(flatten)]
    counts: Summary,
    files_scanned: usize,
}

#[derive(Deserialize)]
struct Diagnostic {
    file: String,
    line: usize,
    column: usize,
    severity: String,
    rule: String,
    message: String,
    native: Option<String>,
    hash: Option<String>,
}

// A substring alone cannot resolve a dynamic native. Accept a quoted prefix,
// one variable and a quoted suffix, then look up actual literal alternatives
// used by this script. Do not certify that the expression will evaluate to one.
fn dynamic_names(
    prefix: &str,
    line: &str,
    literals: &BTreeSet<&str>,
    names: &BTreeSet<String>,
) -> Vec<String> {
    let line = line.replace('\'', "\"");
    let Some((_, expr)) = line.split_once(&format!("\"{prefix}\"")) else {
        return vec![];
    };
    let Some((variable, suffix)) = expr
        .trim_start()
        .strip_prefix("..")
        .and_then(|s| s.split_once(".."))
    else {
        return vec![];
    };
    let var = variable.trim();
    if var.is_empty() || !var.chars().all(|c| c == '_' || c.is_ascii_alphanumeric()) {
        return vec![];
    }
    let Some((suffix, _)) = suffix
        .trim_start()
        .strip_prefix('"')
        .and_then(|s| s.split_once('"'))
    else {
        return vec![];
    };
    names
        .range(prefix.to_owned()..)
        .take_while(|n| n.starts_with(prefix))
        .filter(|n| {
            n[prefix.len()..]
                .strip_suffix(suffix)
                .is_some_and(|arg| literals.contains(arg))
        })
        .take(4)
        .cloned()
        .collect()
}

fn native_names(root: &Path) -> BTreeSet<String> {
    #[derive(Deserialize)]
    struct Map {
        schema: String,
        build: String,
        natives: Vec<Native>,
    }
    #[derive(Deserialize)]
    struct Native {
        name: String,
    }
    bounded(&root.join("profiles/natives.1.0.2.1.json"), 4 << 20)
        .and_then(|v| serde_json::from_slice::<Map>(&v).ok())
        .filter(|m| m.schema == "vise.native_map.v1" && m.build == GAME_BUILD)
        .map(|m| {
            m.natives
                .into_iter()
                .map(|n| n.name)
                .filter(|name| {
                    name.len() <= 160
                        && name
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b':')
                })
                .collect()
        })
        .unwrap_or_default()
}

fn classify(
    d: &Diagnostic,
    line: &str,
    lines: &[&str],
    literals: &BTreeSet<&str>,
    catalog: &BTreeSet<String>,
) -> Finding {
    let key: String = line
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '\'' { '"' } else { c })
        .collect();
    let (kind, severity, title, detail, action) = match d.rule.as_str() {
        "sandbox-missing-library"
            if key.contains("os.clock")
                && key.contains("type(os)==\"table\"andtype(os.clock)==\"function\"") =>
        {
            (
                "guarded",
                "info",
                "Guarded clock access",
                "This expression checks for the OS library and clock before using them.",
                "Keep the guard in place. No timer failure was established.",
            )
        }
        "sandbox-missing-library"
            if key.contains("os.clock(")
                && lines[d.line.saturating_sub(10)..d.line - 1]
                    .iter()
                    .any(|s| s.contains("uptime_ms")) =>
        {
            (
                "fallback",
                "review",
                "Fallback timer unavailable",
                "The usual path uses VISE uptime. The fallback clock is unavailable if that value is missing.",
                "If timing fails, ask the author to handle missing uptime without the OS library.",
            )
        }
        "unknown-native-name" if line.contains("..") => {
            let alternatives = d
                .native
                .as_deref()
                .filter(|p| !p.is_empty())
                .map(|prefix| dynamic_names(prefix, line, literals, catalog))
                .unwrap_or_default();
            return Finding {
                id: if alternatives.is_empty() {
                    "unresolved"
                } else {
                    "dynamic"
                }
                .into(),
                severity: if alternatives.is_empty() {
                    "review"
                } else {
                    "info"
                }
                .into(),
                title: "Dynamically constructed function name".into(),
                detail: if alternatives.is_empty() {
                    "This expression combines strings. The complete name could not be verified."
                        .into()
                } else {
                    format!(
                        "The checker saw only part of a name. Possible matches in the game catalog include {}.",
                        alternatives.join(", ")
                    )
                },
                action: "Check the value used at runtime if this feature fails.".into(),
                ..Default::default()
            };
        }
        "unknown-native-hash"
            if key.split_once('=').is_some_and(|(lhs, rhs)| {
                lhs.to_ascii_uppercase().contains("MODEL")
                    && d.hash.as_deref().is_some_and(|h| {
                        h.len() == 18
                            && rhs.to_ascii_lowercase().contains(&h.to_ascii_lowercase())
                            && !rhs.contains('(')
                    })
            }) =>
        {
            (
                "model",
                "info",
                "Likely model identifier",
                "This value is assigned as model data. The checker interpreted it as a game function.",
                "Only check it against the function catalog if it is used to call a native.",
            )
        }
        "missing-require-module" if d.severity == "error" && !key.contains("pcall(") => (
            "missing",
            "error",
            "Required library missing",
            "The named module was not found in the scripts library.",
            "Review the mod’s dependencies and the files under scripts/lib.",
        ),
        "unknown-vise-api"
            if d.severity == "error" && key.starts_with("vise.") && key.contains('(') =>
        {
            (
                "api",
                "error",
                "Unknown VISE function",
                "The selected VISE SDK does not declare this direct call.",
                "Check which VISE version the script targets.",
            )
        }
        _ => (
            "check",
            "review",
            "Review script finding",
            "The static checker flagged this expression. Check the surrounding code before making changes.",
            "Review the author’s requirements and compare with the latest runtime log.",
        ),
    };
    Finding {
        id: kind.into(),
        severity: severity.into(),
        title: title.into(),
        detail: detail.into(),
        action: action.into(),
        ..Default::default()
    }
}

pub(in crate::diagnostics) fn validate(
    data: &[u8],
    exit: i32,
    root: &Path,
    files: &[(String, String)],
    checked_at: &str,
) -> Result<Vec<ScriptCheck>> {
    let report: Report = serde_json::from_slice(data).map_err(|_| invalid())?;
    let errors = report
        .diagnostics
        .iter()
        .filter(|d| d.severity == "error")
        .count();
    if report.schema != "vise.luau-validator.v1"
        || report.build != GAME_BUILD
        || report.strict
        || report.passed != (errors == 0)
        || !report
            .summary
            .counts
            .matches(report.diagnostics.len() - errors, errors, exit)
        || report.summary.files_scanned != files.len()
        || report.files.len() != files.len()
        || files.is_empty()
        || report.diagnostics.len() > 4096
    {
        return Err(invalid());
    }

    // Match *all* file labels to inventory tokens. A zero-file result, duplicate
    // entry or a different file with a matching basename is never a pass.
    let mut index = BTreeMap::new();
    let mut results = Vec::new();
    let mut lines = Vec::new();
    for (i, (path, source)) in files.iter().enumerate() {
        let rel = path.strip_prefix("{exe}/").ok_or_else(invalid)?;
        let name = rel.strip_prefix("scripts/").ok_or_else(invalid)?;
        if name.contains('/')
            || check_relative(name).is_err()
            || !name.to_ascii_lowercase().ends_with(".luau")
            || index.insert(rel.to_lowercase(), i).is_some()
        {
            return Err(invalid());
        }
        results.push(ScriptCheck {
            path: path.clone(),
            checked_at: checked_at.into(),
            status: "passed".into(),
            ..Default::default()
        });
        lines.push(source.split('\n').collect::<Vec<_>>());
    }
    let file_index = |label: &str| {
        relative(root, label)
            .and_then(|p| index.get(&p.to_lowercase()).copied())
            .ok_or_else(invalid)
    };
    let mut seen = BTreeSet::new();
    for file in &report.files {
        if !seen.insert(file_index(file)?) {
            return Err(invalid());
        }
    }
    let mut catalog = BTreeSet::new();
    let mut literals = vec![BTreeSet::new(); files.len()];
    if report
        .diagnostics
        .iter()
        .any(|d| d.rule == "unknown-native-name")
    {
        catalog = native_names(root);
        for (i, (_, src)) in files.iter().enumerate() {
            for quote in ['\'', '"'] {
                literals[i].extend(
                    src.lines()
                        .flat_map(|line| line.split(quote).skip(1).step_by(2))
                        .filter(|s| {
                            !s.is_empty()
                                && s.len() <= 96
                                && s.bytes().all(|b| {
                                    b.is_ascii_uppercase() || b == b'_' || b.is_ascii_digit()
                                })
                        }),
                );
            }
        }
    }
    for d in report.diagnostics {
        let i = file_index(&d.file)?;
        let result = &mut results[i];
        let line = lines[i].get(d.line.wrapping_sub(1)).ok_or_else(invalid)?;
        if d.column == 0
            || d.column > line.chars().count() + 1
            || d.message.trim().is_empty()
            || !matches!(d.severity.as_str(), "error" | "warning")
            || d.rule.is_empty()
            || d.rule.len() > 100
            || !d
                .rule
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(invalid());
        }
        // Pathological single-line sources are still reviewable without doing
        // potentially expensive repeated expression analysis.
        let context = if line.len() <= 8192 { *line } else { "" };
        let mut finding = classify(&d, context, &lines[i], &literals[i], &catalog);
        finding.id = format!(
            "{}:{}:{}:{}:{}",
            d.rule,
            finding.id,
            result.path.to_lowercase(),
            d.line,
            d.column
        );
        finding.category = "scripts".into();
        finding.component = Some("vise-luau".into());
        finding.path = Some(result.path.clone());
        finding.count = 1;
        finding.line = Some(d.line);
        finding.column = Some(d.column);
        finding.evidence = vec![format!(
            "{} · {} · {}",
            d.severity,
            d.rule,
            note(root, &d.message)
        )];
        if finding.severity == "error" {
            result.status = "error".into();
        } else if result.status == "passed" {
            result.status = "review".into();
        }
        result.findings.push(finding);
    }
    Ok(results)
}
