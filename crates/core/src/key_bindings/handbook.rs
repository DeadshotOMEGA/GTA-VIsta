//! One bounded project document at a time. A search clue never leaves this machine.
use super::*;
use crate::{forge::Repo, repositories::RepositoryLinks};
use regex::Regex;
use serde::Deserialize;
use std::sync::LazyLock;
use workspace::{invalid, now, problem, regular, write};

#[derive(Clone, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub name: String,
    pub chord: String,
    pub heading: String,
    pub url: String,
    pub reference: String,
    #[serde(default)]
    pub setting: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Section {
    pub heading: String,
    pub url: String,
    pub lines: Vec<String>,
    pub matched: bool,
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Results {
    pub project: String,
    pub token: String,
    pub reference: String,
    pub checked: String,
    pub cached: bool,
    pub offline: bool,
    pub findings: Vec<Finding>,
    pub sections: Vec<Section>,
    pub alternatives: Vec<String>,
    pub warnings: Vec<String>,
}
#[derive(Serialize, Deserialize)]
struct Document {
    text: String,
    reference: String,
    time: i64,
    checked: String,
    #[serde(default)]
    anchors: Vec<String>,
}
static KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:(?:ctrl|shift|alt)\s*\+\s*)*F(?:[12][0-4]|1[5-9]|[1-9])\b").unwrap()
});
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]{1,400}>").unwrap());
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}
fn clean(s: &str) -> String {
    TAG.replace_all(s, "")
        .replace(['*', '`'], "")
        .replace("&amp;", "&")
        .trim()
        .trim_matches('|')
        .trim()
        .chars()
        .take(320)
        .collect()
}
fn anchor(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
        .collect::<String>()
        .replace(' ', "-")
}
fn unique(list: &mut Vec<String>, v: String) {
    if list.len() < 36 && !list.contains(&v) {
        list.push(v)
    }
}
fn extract(project: &str, doc: &Document, clue: &str) -> Results {
    let base = if doc.reference.is_empty() {
        project.to_owned()
    } else if project.starts_with("https://github.com/") {
        format!("{project}/blob/{}/README.md", doc.reference)
    } else {
        format!("{project}/src/tag/{}/README.md", doc.reference)
    };
    let mut result = Results {
        project: project.into(),
        reference: doc.reference.clone(),
        checked: doc.checked.clone(),
        ..Results::default()
    };
    let query = norm(clue);
    let mut sections = vec![Section {
        heading: "README".into(),
        url: base.clone(),
        lines: vec![],
        matched: false,
    }];
    let mut anchors = BTreeMap::new();
    let mut block = false;
    let mut hotkeys = false;
    let mut related_levels = Vec::new();
    let mut fields = BTreeMap::<String, BTreeSet<String>>::new();
    let mut keys = BTreeMap::<String, Finding>::new();
    for raw in doc.text.lines().take(25000) {
        if raw.len() > 4096 {
            continue;
        }
        let raw = raw.trim();
        if raw.starts_with("```") || raw.starts_with("~~~") {
            block = !block;
            hotkeys = false;
            continue;
        }
        let line = clean(raw);
        if line.is_empty() {
            continue;
        }
        let title = !block
            && (raw.starts_with('#')
                || raw.starts_with("<summary")
                || raw.starts_with("<h") && raw.as_bytes().get(2).is_some_and(u8::is_ascii_digit));
        if title && sections.len() < 256 {
            let depth = raw.bytes().take_while(|c| *c == b'#').count().max(1);
            related_levels.retain(|d| *d < depth);
            hotkeys = false;
            let heading = line.trim_start_matches('#').trim().to_owned();
            if [
                "control",
                "hotkey",
                "keybind",
                "shortcut",
                "keyboard",
                "configuration",
            ]
            .iter()
            .any(|k| norm(&heading).contains(k))
            {
                related_levels.push(depth)
            }
            let mut slug = anchor(&heading);
            let count = anchors.entry(slug.clone()).or_insert(0);
            if *count > 0 {
                slug.push_str(&format!("-{count}"))
            }
            *count += 1;
            let matched =
                !query.is_empty() && (norm(&heading).contains(&query) || norm(&slug) == query);
            sections.push(Section {
                heading,
                url: format!("{base}#{slug}"),
                lines: vec![],
                matched,
            });
            continue;
        }
        let sec = sections.last_mut().unwrap();
        let h = norm(&sec.heading);
        let lower = line.to_lowercase();
        let related = !related_levels.is_empty()
            || [
                "control",
                "hotkey",
                "keybind",
                "shortcut",
                "configuration",
                "setting",
                "usage",
                "command",
                "install",
                "troubleshoot",
                "compatib",
                "knownissue",
                "keyboard",
            ]
            .iter()
            .any(|x| h.contains(x));
        // For letter and number keys require a dedicated field. Ordinary
        // sentences contain too many tokens that could also be key names.
        let table = line
            .split_once('|')
            .map(|(left, right)| (left.trim(), right.trim()));
        let explicit = table
            .and_then(|(left, right)| {
                let right = right.split('|').next()?.trim();
                chord(left)
                    .map(|(_, key)| (key, right))
                    .or_else(|| chord(right).map(|(_, key)| (key, left)))
            })
            .or_else(|| {
                let (left, right) = line
                    .trim_start_matches("- ")
                    .split_once(" - ")
                    .or_else(|| line.split_once(": "))?;
                chord(left.trim()).map(|(_, key)| (key, right))
            })
            .or_else(|| {
                let (left, right) = line.split_once('=')?;
                hotkeys
                    .then(|| chord(right.trim()))
                    .flatten()
                    .map(|(_, key)| (key, left))
            });
        let matches = !query.is_empty()
            && if chord(clue).is_some() {
                explicit
                    .as_ref()
                    .is_some_and(|(key, _)| chord(key) == chord(clue))
                    || KEY
                        .find_iter(&line)
                        .any(|m| chord(m.as_str()) == chord(clue))
            } else {
                norm(&line).contains(&query)
            };
        sec.matched |= matches;
        if line.starts_with('[') && line.ends_with(']') {
            hotkeys = ["hotkey", "binding", "shortcut", "control", "keys"]
                .iter()
                .any(|v| norm(&line).contains(v))
        }
        let first = KEY.find(&line);
        if first.is_none() && explicit.is_none() {
            if matches
                || related
                    && (line.contains('|')
                        || lower.contains("insert")
                        || lower.contains("rebind")
                        || lower.contains("change the key"))
                || related
                    && ([
                        "hotkey",
                        "keybind",
                        ".ini",
                        ".cfg",
                        ".json",
                        "keyboard",
                        "controller",
                        "unbound",
                        "shortcut",
                        "esc ",
                    ]
                    .iter()
                    .any(|s| lower.contains(s))
                        || hotkeys)
            {
                unique(&mut sec.lines, line)
            }
            continue;
        }
        unique(&mut sec.lines, line.clone());
        let warning = [
            "conflict",
            "also uses",
            "uses f",
            "another mod",
            "other mod",
            "requires",
            "compatib",
            "unlock the mouse",
            "interfere",
        ]
        .iter()
        .any(|s| lower.contains(s))
            || h.contains("compatib");
        if warning {
            unique(&mut result.warnings, line.clone())
        }
        if lower.contains("e.g.")
            || lower.contains("instead")
            || lower.contains("alternative")
            || lower.contains("such as")
        {
            unique(&mut result.alternatives, line.clone());
        }
        if warning
            || (["gamepad", "controller", "joystick", "mouse"]
                .iter()
                .any(|device| h.contains(device))
                && !h.contains("keyboard"))
            || ["gamepad", "controller", "joystick", "mouse", "pad_"]
                .iter()
                .any(|device| lower.starts_with(device))
            || h.contains("troubleshoot")
            || h.contains("whatsnew")
            || h.contains("changelog")
            || (!related && !hotkeys && !sec.matched)
        {
            continue;
        }
        let key;
        let (name, priority) = if let Some((explicit_key, name)) = explicit {
            key = explicit_key;
            (name, if table.is_some() { 3 } else { 2 })
        } else {
            let Some(first) = first else { continue };
            let Some((_, first_key)) = chord(first.as_str()) else {
                continue;
            };
            key = first_key;
            if line.contains('|') {
                let cells = line.split('|').map(str::trim).collect::<Vec<_>>();
                let Some(i) = cells.iter().position(|s| KEY.is_match(s)) else {
                    continue;
                };
                if i > 1 || cells[i].to_lowercase().starts_with("e.g.") {
                    continue;
                }
                (cells[1 - i], 3)
            } else if hotkeys && line.contains('=') {
                (line.split_once('=').unwrap().0, 1)
            } else if block
                || lower.contains("e.g.")
                || lower.contains("instead")
                || lower.contains("alternative")
                || lower.contains("example")
            {
                continue;
            } else if first.start() <= 3 {
                (&line[first.end()..], 2)
            } else if lower.contains("press ") {
                (
                    line[first.end()..]
                        .split_once(" to ")
                        .map_or("", |(_, v)| v),
                    1,
                )
            } else {
                (&line[..first.start()], 2)
            }
        };
        let name = name
            .trim_matches(|c: char| c.is_whitespace() || "–—-:,.=>".contains(c))
            .trim();
        if name.is_empty() || KEY.is_match(name) || name.len() > 220 {
            continue;
        }
        if hotkeys && line.contains('=') {
            fields.entry(key.clone()).or_default().insert(name.into());
        }
        let id = digest((project, &key, name));
        if keys.len() < 128 {
            keys.insert(
                format!("{priority}-{id}"),
                Finding {
                    id,
                    name: name.into(),
                    chord: key,
                    heading: sec.heading.clone(),
                    url: sec.url.clone(),
                    reference: doc.reference.clone(),
                    setting: None,
                },
            );
        }
    }
    let mut ranks = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for (rank, f) in keys.into_iter().rev() {
        let rank = rank.as_bytes()[0];
        if *ranks.entry(f.chord.clone()).or_insert(rank) == rank
            && seen.insert((f.chord.clone(), norm(&f.name)))
        {
            result.findings.push(f)
        }
    }
    for (key, names) in fields {
        let mut entries = result.findings.iter_mut().filter(|f| f.chord == key);
        if names.len() == 1
            && let Some(f) = entries.next()
            && entries.next().is_none()
        {
            f.setting = names.into_iter().next();
        }
    }
    sections.retain(|s| !s.lines.is_empty() || s.matched);
    sections.sort_by_key(|s| (!s.matched, !doc.anchors.contains(&s.heading)));
    sections.truncate(32);
    result.findings.sort_by_key(|f| {
        (
            !sections.iter().any(|s| s.matched && s.heading == f.heading),
            f.chord.clone(),
        )
    });
    result.sections = sections;
    result.token = digest((&result.project, &result.checked, &result.findings));
    result
}
fn fetch(s: &Session, repo: &Repo, ver: &str) -> Result<Document> {
    let (url, accept) = repo.readme_api();
    let mut tags = Vec::new();
    if !ver.is_empty()
        && ver.len() < 90
        && ver
            .chars()
            .all(|x| x.is_ascii_alphanumeric() || "._-".contains(x))
    {
        tags.push(ver.to_string());
        if let Some(n) = ver.strip_prefix('v') {
            tags.push(n.into())
        } else {
            tags.push(format!("v{ver}"))
        }
    }
    tags.push(String::new());
    for tag in tags {
        let endpoint = if tag.is_empty() {
            url.clone()
        } else {
            format!("{url}?ref={tag}")
        };
        let bytes = match s.engine.http.document(&endpoint, accept, 512 * 1024) {
            Err(e)
                if !tag.is_empty() && e.network_info().is_some_and(|e| e.status == Some(404)) =>
            {
                continue;
            }
            x => x?,
        };
        let text = String::from_utf8(bytes).map_err(|_| invalid())?;
        let head = text.trim_start().to_ascii_lowercase();
        if text.len() > 512 * 1024
            || head.is_empty()
            || head.starts_with("<!doctype")
            || head.starts_with("<html")
            || text.contains('\0')
        {
            return Err(invalid());
        }
        return Ok(Document {
            text,
            reference: tag,
            time: chrono::Utc::now().timestamp(),
            checked: now(),
            anchors: vec![],
        });
    }
    Err(invalid())
}
fn result_path(s: &Session, p: &str) -> PathBuf {
    s.dirs
        .cache()
        .join(format!("binding-result-{}.json", digest(p)))
}
pub fn accepted(s: &Session, p: &str, t: &str) -> Result<Vec<Finding>> {
    let links = s.config.repositories();
    let p = RepositoryLinks::primary_for(&links, p);
    let bytes = regular(&result_path(s, p), 4 * 1024 * 1024)?.ok_or_else(stale)?;
    let r: Results = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if r.project != p || r.token != t {
        return Err(stale());
    }
    Ok(r.findings)
}
pub fn lookup(
    s: &Session,
    project: &str,
    version: Option<&str>,
    input: &str,
    refresh: bool,
) -> Result<Results> {
    let links = s.config.repositories();
    let primary = RepositoryLinks::primary_for(&links, project);
    let repo = Repo::source_page(primary)
        .filter(|r| r.web() == primary)
        .ok_or_else(stale)?;
    let input = input.trim();
    if input.len() > 2048 {
        return Err(problem("Paste a shorter heading or passage."));
    }
    let clue = if input.contains("://") {
        let root = Repo::parse(input.split(['#', '?']).next().unwrap_or_default())
            .ok_or_else(stale)?
            .web();
        if !RepositoryLinks::primary_for(&links, &root).eq_ignore_ascii_case(primary) {
            return Err(problem("Choose a link from the selected repository."));
        }
        input.split_once('#').map(|(_, s)| s).unwrap_or("")
    } else {
        input
    };
    let ver = version.unwrap_or_default();
    let path = s
        .dirs
        .cache()
        .join(format!("binding-readme-{}.json", digest((primary, ver))));
    let cached =
        regular(&path, 4 * 1024 * 1024)?.and_then(|b| serde_json::from_slice::<Document>(&b).ok());
    let mut offline = false;
    let mut reused = false;
    let mut doc = if !refresh
        && cached
            .as_ref()
            .is_some_and(|d| chrono::Utc::now().timestamp() - d.time < 86400)
    {
        reused = true;
        cached.unwrap()
    } else {
        match fetch(s, &repo, ver) {
            Ok(mut fresh) => {
                if let Some(old) = cached {
                    fresh.anchors = old.anchors
                }
                fresh
            }
            Err(e) => {
                offline = true;
                reused = true;
                cached.ok_or(e)?
            }
        }
    };
    let anchors_path = s
        .dirs
        .cache()
        .join(format!("binding-anchors-{}.json", digest(primary)));
    if let Some(saved) = regular(&anchors_path, 64 * 1024)?
        .and_then(|bytes| serde_json::from_slice::<Vec<String>>(&bytes).ok())
    {
        for heading in saved {
            unique(&mut doc.anchors, heading)
        }
    }
    let mut result = extract(primary, &doc, clue);
    result.cached = reused;
    result.offline = offline;
    for sec in result.sections.iter().filter(|x| x.matched) {
        unique(&mut doc.anchors, sec.heading.clone())
    }
    write(&anchors_path, &doc.anchors)?;
    write(&path, &doc)?;
    write(&result_path(s, primary), &result)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_tables_repeated_headings_and_markup() {
        let doc=Document{
            text:"## Controls\n### On foot\n| Action | Key | Notes |\n| Camera | **Ctrl** + <kbd>F10</kbd> | in photo mode |\n| Jump | Space | usual |\n### On foot\n| F1 | Help | open |\n<summary>Key bindings</summary>\n- Alt+F5 — Close\n## Compatibility\nOther mod uses F8.\n<script>bad()</script>".into(),
            reference:"v1".into(),time:0,checked:"now".into(),anchors:vec![]
        };
        let r = extract("https://github.com/example/test", &doc, "F1");
        assert_eq!(r.findings.len(), 4);
        assert!(
            r.findings
                .iter()
                .any(|f| f.chord == "Space" && f.name == "Jump")
        );
        assert!(r.sections[0].url.ends_with("#on-foot-1"));
        assert!(
            !r.sections
                .iter()
                .any(|s| s.lines.iter().any(|v| v.contains("<script>")))
        );
        assert!(
            r.findings
                .iter()
                .any(|f| f.chord == "Ctrl+F10" && f.name == "Camera")
        );
        assert!(r.findings.iter().any(|f| f.chord == "Alt+F5"));
        assert_eq!(r.warnings.len(), 1);
        assert!(
            r.sections
                .iter()
                .any(|s| s.lines.iter().any(|l| l.contains("Space")))
        );
    }
}
