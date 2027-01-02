//! Narrow, read-only readers for settings outside the normal scan and files
//! chosen explicitly by the player. Never execute Lua or open a directory tree.
use super::*;
use regex::Regex;
use std::sync::LazyLock;

#[derive(Serialize)]
pub struct Inspection {
    file: String,
    owner: Option<String>,
    rows: Vec<(String, String)>,
}

pub fn inspect_config(c: &Context, path: &Path) -> Result<Inspection> {
    let invalid = || workspace::problem("keyBindings.invalidConfig");
    let file = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(invalid)?;
    let name = file.to_lowercase();
    let ext = name.rsplit_once('.').ok_or_else(invalid)?.1;
    if !matches!(ext, "ini" | "cfg" | "json" | "toml" | "xml") || name.ends_with(".theone.ini") {
        return Err(invalid());
    }
    let bytes = workspace::regular(path, FILE)
        .map_err(|_| invalid())?
        .ok_or_else(invalid)?;
    let rows = parse::inspect(
        std::str::from_utf8(&bytes).map_err(|_| invalid())?,
        &name,
        ext,
    )
    .map_err(|_| invalid())?;
    Ok(Inspection {
        file: file.to_string(),
        owner: c
            .owner(path, &name)
            .map(|o| o.project.clone().unwrap_or_else(|| o.path.clone())),
        rows,
    })
}

fn extra(scan: &mut Scan<'_>, path: &Path, token: &str) -> Option<String> {
    if scan.ignored(token)
        || scan
            .excluded
            .iter()
            .any(|s| lower(path).starts_with(&format!("{s}/")))
    {
        return None;
    }
    let data = match workspace::regular(path, FILE.min(TOTAL.saturating_sub(scan.report.bytes))) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return None,
        Err(_) => {
            scan.gap("access", "file", Some(token));
            return None;
        }
    };
    scan.report.bytes += data.len() as u64;
    scan.report.checked += 1;
    String::from_utf8(data)
        .map_err(|_| scan.gap("syntax", "file", Some(token)))
        .ok()
}

fn euphoria(text: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let mut values = json["cfg"]
        .as_str()?
        .split(';')
        .filter_map(|entry| entry.strip_prefix("menu_vk="));
    let vk = values.next()?;
    if values.next().is_some() {
        return None;
    }
    keyboard::parse(vk, true).map(|v| v.1)
}

fn eat_key(text: &str) -> Option<String> {
    static EAT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r#"^\s*return\s*\{\s*eat\s*=\s*(?:"([A-Za-z0-9]+)"|'([A-Za-z0-9]+)')\s*,?\s*\}\s*;?\s*$"#).unwrap()
    });
    let body = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(|line| line.split("--").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    let caps = EAT.captures(&body)?;
    chord(caps.get(1).or_else(|| caps.get(2))?.as_str()).map(|v| v.1)
}

pub(super) fn scan(s: &mut Scan<'_>) {
    let ctx = s.ctx;
    for (root, label, _) in &ctx.roots {
        if label == "{runner}"
            && ctx.lmb
            && root
                .file_name()
                .is_some_and(|p| p.eq_ignore_ascii_case("bin"))
            && let Some(owner) = ctx
                .owners
                .values()
                .find(|o| o.label.eq_ignore_ascii_case("Achievements.dll") && o.active)
            && let Some(parent) = root.parent()
        {
            let token = "{lmb}/data/achievements/config.ini";
            if let Some(text) = extra(s, &parent.join("data/achievements/config.ini"), token)
                && let Ok(parsed) = parse::parse("config.ini", "ini", &text)
                && let Some(mut fact) = parsed.facts.into_iter().find(|f| f.selector == "key")
            {
                fact.name = "achievementsMenu".into();
                fact.source = "configReadOnly";
                fact.configurable = false;
                s.claim(owner, &fact, token, &sha256_bytes(text.as_bytes()));
            }
        }
        if label != "{scripts}" {
            continue;
        }
        for (script, relative) in [
            ("agiis_euphoria.luau", ".data/agiis_euphoria.json"),
            ("eatme.luau", "lib/eatme_keys.luau"),
        ] {
            let Some(owner) = ctx.owners.get(&lower(&root.join(script))) else {
                continue;
            };
            let token = format!("{label}/{relative}");
            let Some((_, script_data)) = s.next.0.get(&lower(&root.join(script))) else {
                continue;
            };
            let shift_line = script_data.eat_shift;
            let Some(text) = extra(s, &root.join(relative), &token) else {
                continue;
            };
            let hash = sha256_bytes(text.as_bytes());
            if script == "agiis_euphoria.luau" {
                if let Some(key) = euphoria(&text) {
                    let f = Fact::new("openMenu", &key, "cfg.menu_vk", "configReadOnly");
                    s.claim(owner, &f, &token, &hash);
                }
            } else if let Some(key) = eat_key(&text) {
                let f = Fact::new("eatNext", &key, "eat", "configReadOnly");
                s.claim(owner, &f, &token, &hash);
                let Some(line) = shift_line else {
                    continue;
                };
                let mut shift = Fact::new(
                    "throwMeal",
                    &format!("Shift+{key}"),
                    &format!("L{line}"),
                    "script",
                );
                shift.context = "unknown";
                s.claim(owner, &shift, &format!("{label}/{script}"), &hash);
            }
        }
    }
}
