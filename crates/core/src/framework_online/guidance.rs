//! Display-only directions. Keep task and heading context together, including
//! alternatives after the first install section. Never interpret commands.
use super::install_notes::{excluded_heading, heading, install_heading, plain, standalone_step};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Task {
    Install,
    Update,
    Prerequisites,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Part {
    pub task: Task,
    pub label: String,
    pub text: String,
}

#[derive(Default, Serialize, Deserialize, Debug)]
pub struct Guide {
    pub parts: Vec<Part>,
    pub warning: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependency_warnings: Vec<DependencyWarning>,
    pub clipped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependencyWarning {
    pub component: String,
    pub version: String,
    pub text: String,
}

// A named dependency is the object of the instruction, even when a nearby
// sentence mentions the mod's installer. Only explicit numeric versions
// become actionable dependency warnings.
const DEPENDENCY_NAMES: &str = r"vise|vicehook|shvi|scripthook[ -]?vi|kerosene|uikit";

fn dependency_warning(text: &str, from: usize) -> Option<DependencyWarning> {
    static MENTION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(&format!(r"(?i)\b(?:{DEPENDENCY_NAMES})\b")).unwrap());
    static DIRECTIVE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i)\b(?:do not|don't|avoid)\s+(?:use|using|run|running|install|installing)\s+(?:(?:the |this )?installer\s+(?:on|with|for)\s+)?(?:(?P<component>{DEPENDENCY_NAMES})\s+)?(?:version\s+)?v?(?P<version>\d+(?:\.\d+){{1,3}}(?:[-.]?(?:alpha|beta|rc)[.-]?\d*)?)\b"
        )).unwrap()
    });
    let captures = DIRECTIVE
        .captures_iter(text)
        .find(|m| m.get(0).is_some_and(|directive| directive.start() >= from))?;
    let directive = captures.get(0)?;
    let tail = text[directive.end()..].trim_start();
    if !tail.is_empty() && !tail.starts_with(['.', ':', ';', ')', ',']) {
        return None;
    }
    let component = captures.name("component").or_else(|| {
        let prior = &text[..directive.start()];
        let component = MENTION.find_iter(prior).last()?;
        let context = &prior[component.end()..];
        (tail.starts_with(':')
            && context.len() <= 160
            && context.bytes().any(|c| c.is_ascii_digit()))
        .then_some(component)
    })?;
    let name = component
        .as_str()
        .to_ascii_lowercase()
        .replace(['-', ' '], "");
    let component = if name == "scripthookvi" {
        "shvi".into()
    } else {
        name
    };
    Some(DependencyWarning {
        component,
        version: captures.name("version")?.as_str().to_owned(),
        text: text.chars().take(520).collect(),
    })
}

impl Guide {
    pub(super) fn scope_legacy_warning(&mut self) {
        if let Some(text) = self.warning.take() {
            if let Some(note) = dependency_warning(&text, 0) {
                self.add_dependency_warning(note);
            }
            self.warning = project_warning(&text).map(str::to_owned);
        }
    }

    fn add_dependency_warning(&mut self, note: DependencyWarning) {
        if !self
            .dependency_warnings
            .iter()
            .any(|other| other.component == note.component && other.version == note.version)
        {
            self.dependency_warnings.push(note);
        }
    }
}

fn project_warning(text: &str) -> Option<&str> {
    text.split(". ")
        .flat_map(|sentence| sentence.split("; "))
        .find(|sentence| dependency_warning(sentence, 0).is_none() && withdrawn(sentence))
}

pub fn withdrawn(text: &str) -> bool {
    static NOTICE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?ix)\b(?:",
            r"(?:do\s+not\s+recommend\s+running|(?:do\s+not|don't|avoid|stop)\s+(?:run|execute|launch|open|use|install|download|running|executing|launching|opening|using|installing|downloading))\s+",
            r"(?:the\s+|this\s+|our\s+)?(?:installer|setup\.exe|install\.bat|install\.cmd|release|version|build|download|package|mod|flagged\s+executable)",
            r"|(?:withdraw|pulled)\s+(?:this\s+|the\s+)?release",
            r"|(?:release|distribution|installer|package|download)\s+(?:(?:has\s+been|is|was)\s+)?(?:withdrawn|suspended|under\s+security\s+review)",
            r")\b"
        )).unwrap()
    });
    let t = text.to_ascii_lowercase();
    NOTICE.is_match(&t)
        && ![
            "as admin",
            "as an admin",
            "as root",
            "while the game",
            "at the same time",
            "both ",
            "together with",
            "twice",
            "from the zip",
            "from inside",
            "from the archive",
            "while running",
            "in parallel",
            "at once",
        ]
        .iter()
        .any(|p| t.contains(p))
}

fn starts(s: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|p| s.starts_with(p))
}

fn update(s: &str) -> bool {
    starts(
        s,
        &[
            "update",
            "updating",
            "upgrade",
            "upgrading",
            "migration",
            "migrating",
            "how to update",
            "how to upgrade",
            "when updating",
            "on update",
            "coming from",
            "to update",
            "to upgrade",
            "mettre a jour",
            "mettre à jour",
            "mise à jour",
        ],
    ) && !starts(
        s,
        &[
            "update checker",
            "update the runner",
            "updating your runner",
            "update your game",
            "update vodka",
            "updating vodka",
            "updates automatically",
            "update available",
            "update frequency",
            "updated ",
            "updates to the game",
            "updating the game",
            "update the game",
        ],
    )
}
fn remove(s: &str) -> bool {
    starts(
        s,
        &[
            "remove",
            "removal",
            "uninstall",
            "to remove",
            "to uninstall",
            "to turn it off",
            "enlever",
            "désinstaller",
            "desinstaller",
        ],
    )
}
fn context(s: &str) -> bool {
    starts(
        s,
        &[
            "windows",
            "linux",
            "pengvin",
            "under ",
            "vodka",
            "larp",
            "manual",
            "by hand",
            "easy way",
            "first launch",
            "full",
            "lite",
            "using ",
            "from ",
            "steps",
            "install with",
            "install by hand",
            "macos",
        ],
    )
}
fn task(s: &str) -> Option<Task> {
    if starts(
        s,
        &[
            "install by hand",
            "download (no building)",
            "windows without",
            "install and play",
        ],
    ) {
        return Some(Task::Install);
    }
    if s.contains("sdk")
        || s.contains("build instructions")
        || s.contains("diagnostics")
        || s.contains("source checkout")
        || s.contains("developer")
    {
        return None;
    }
    if update(s) {
        return Some(Task::Update);
    }
    if remove(s)
        || excluded_heading(s)
        || s.contains("installing mods")
        || s.contains("source code")
    {
        return None;
    }
    if matches!(
        s,
        "before you start"
            | "requirements"
            | "what you need"
            | "you need"
            | "prerequisites"
            | "il te faut"
            | "needs"
    ) {
        return Some(Task::Prerequisites);
    }
    if install_heading(s) || matches!(s, "download" | "installer" | "easy way" | "by hand") {
        return Some(Task::Install);
    }
    None
}

fn label(s: &str) -> &str {
    s.trim_start_matches(|c: char| !c.is_alphanumeric())
        .trim_end_matches([':', '?', ' '])
}

fn title<'a>(line: &'a str, next: &str) -> Option<(usize, &'a str)> {
    if let Some(alt) = line
        .strip_prefix("![")
        .and_then(|v| v.split_once("]("))
        .map(|p| p.0)
    {
        return task(&alt.to_ascii_lowercase()).map(|_| (2, alt));
    }
    if line.starts_with(['>', '|']) || line.starts_with("[!") {
        return None;
    }
    if line.starts_with("<summary") {
        return Some((3, line));
    }
    if line.starts_with("<img") || line.starts_with("<p") && line.contains("<img") {
        let value = line.split_once("alt=")?.1;
        let quote = value.chars().next()?;
        let alt = value.strip_prefix(quote)?.split(quote).next()?;
        if task(&alt.to_ascii_lowercase()).is_some() {
            return Some((2, alt));
        }
    }
    if let Some(h) = heading(line, next) {
        return Some(h);
    }
    if line.len() <= 64 && !line.contains(['.', '/', '\\']) {
        let low = line.to_lowercase();
        let s = label(&low);
        if matches!(
            s,
            "install"
                | "installation"
                | "installing"
                | "update"
                | "updating"
                | "updates"
                | "setup"
                | "before you start"
                | "what you need"
                | "you need"
                | "easy way"
                | "by hand"
                | "enlever"
                | "mettre a jour"
                | "mettre à jour"
                | "installer"
                | "il te faut"
                | "windows"
                | "linux"
                | "remove"
                | "uninstall"
                | "problems"
                | "usage"
                | "open it"
                | "your files"
                | "good to know"
                | "bon a savoir"
                | "settings"
                | "how to use"
                | "controls"
                | "requirements"
                | "troubleshooting"
                | "source code and terms"
        ) || (line.len() > 2
            && line.starts_with(char::is_alphabetic)
            && !matches!(s, "warning" | "note" | "important" | "caution" | "backup")
            && line.chars().any(char::is_uppercase)
            && !line.chars().any(char::is_lowercase))
        {
            return Some((if context(s) { 3 } else { 2 }, line));
        }
    }
    None
}

#[derive(Clone)]
struct Section {
    level: usize,
    task: Option<Task>,
    label: String,
}

fn append(out: &mut Guide, task: Task, name: &str, body: &str, remaining: &mut usize) {
    if body.is_empty() {
        return;
    }
    if *remaining < 16 || out.parts.len() >= 96 {
        out.clipped = true;
        return;
    }
    let name = &name[..name.floor_char_boundary(140.min(name.len()))];
    if out
        .parts
        .last()
        .is_none_or(|p| p.task != task || p.label != name)
    {
        out.parts.push(Part {
            task,
            label: name.into(),
            text: String::new(),
        });
    }
    let p = out.parts.last_mut().unwrap();
    let n = body.floor_char_boundary((*remaining - 1).min(body.len()));
    if !p.text.is_empty() {
        p.text.push('\n')
    }
    p.text.push_str(&body[..n]);
    *remaining -= n + 1;
    out.clipped |= n < body.len();
}

pub fn parse(text: &str) -> Guide {
    let mut out = Guide::default();
    let mut remaining = 32 * 1024;
    let mut stack: Vec<Section> = vec![];
    let mut details = vec![];
    let mut inline = None;
    let mut condition = String::new();
    let mut fence = None;
    let mut hidden = None;
    let mut previous = String::new();
    let mut lines = text.lines().peekable();
    while let Some(raw) = lines.next() {
        let mut line = raw.trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            inline = None;
            previous.clear();
            continue;
        }
        let low = line.to_lowercase();
        if let Some(end) = hidden {
            if low.contains(end) {
                hidden = None
            }
            continue;
        }
        if let Some(end) = fence {
            if line.starts_with(end) {
                fence = None
            }
            continue;
        }
        if let Some(prefix) = ["~~~", "\x60\x60\x60"]
            .into_iter()
            .find(|v| line.starts_with(v))
        {
            fence = Some(prefix);
            continue;
        }
        if let Some((_, end)) = [
            ("<!--", "-->"),
            ("<script", "</script>"),
            ("<style", "</style>"),
        ]
        .into_iter()
        .find(|(v, _)| low.contains(v))
        {
            if !low.contains(end) {
                hidden = Some(end)
            }
            continue;
        }
        if low.starts_with("<details") {
            if details.len() < 16 {
                details.push(stack.clone())
            }
            let Some((_, tail)) = line.split_once('>') else {
                continue;
            };
            line = tail.trim();
        }
        if low.starts_with("</details") {
            if let Some(prior) = details.pop() {
                stack = prior
            }
            inline = None;
            continue;
        }
        if line.bytes().all(|c| b"-=|: ".contains(&c)) || low.starts_with("<a href=") {
            continue;
        }
        let rendered = plain(line);
        if !rendered.is_empty() {
            let joined = format!("{previous} {rendered}");
            if let Some(note) = dependency_warning(&joined, previous.len() + 1)
                .or_else(|| dependency_warning(&joined, 0))
            {
                out.add_dependency_warning(note);
            }
            if let Some(warning) = project_warning(&rendered).or_else(|| project_warning(&joined)) {
                out.warning
                    .get_or_insert_with(|| warning.chars().take(520).collect());
            }
            previous = rendered.chars().take(240).collect();
        }
        if let Some((mut level, raw_title)) =
            title(line, lines.peek().copied().unwrap_or("").trim())
        {
            let heading = plain(raw_title);
            let heading = heading.trim().trim_end_matches('#').trim();
            let key = heading.to_lowercase();
            let key = label(&key);
            if key.is_empty() {
                continue;
            }
            // Bold inline subheads such as Windows belong to the current task.
            if line.starts_with("**") && context(key) {
                level = 3;
            }
            if line.starts_with("**")
                && (key.starts_with("!")
                    || matches!(key, "warning" | "backup" | "important" | "caution"))
            {
                if let Some(section) = stack.last()
                    && let Some(kind) = section.task
                {
                    append(&mut out, kind, &section.label, &rendered, &mut remaining);
                }
                continue;
            }
            inline = None;
            condition.clear();
            stack.retain(|s| s.level < level);
            let parent = stack.last();
            let mut kind = task(key);
            if parent.is_some_and(|p| p.task == Some(Task::Prerequisites))
                && kind == Some(Task::Install)
                && level > 2
            {
                kind = Some(Task::Prerequisites);
            }
            if kind.is_none() && !remove(key) && !excluded_heading(key) && context(key) {
                kind = parent.and_then(|s| s.task);
            }
            let mut name = heading.chars().take(120).collect::<String>();
            if let Some(p) = parent
                && kind == p.task
                && kind.is_some()
                && context(key)
                && !p.label.is_empty()
            {
                name = format!("{} · {name}", p.label).chars().take(140).collect();
            }
            stack.push(Section {
                level,
                task: kind,
                label: name,
            });
            continue;
        }
        if rendered.is_empty() {
            continue;
        }
        let mut content = rendered.as_str();
        // Keep migration cleanup, but never merge a standalone removal recipe
        // with the action that precedes it in the same paragraph.
        let fold = content.to_ascii_lowercase();
        for marker in [". to remove", ". to uninstall", ". uninstall:"] {
            if let Some(i) = fold.find(marker) {
                content = &content[..i + 1];
                break;
            }
        }
        let low = content.to_lowercase();
        let low = label(&low);
        let section = stack.last();
        let mut active = section.and_then(|v| v.task);
        let migration = (active == Some(Task::Update) || inline == Some(Some(Task::Update)))
            && (!condition.is_empty()
                || section.is_some_and(|s| s.label.to_lowercase().contains("from ")));
        let cleanup = migration && low.starts_with("remove ") && !low.starts_with("remove the mod");
        if (remove(low) && !cleanup)
            || starts(
                low,
                &["to undo", "diagnostics ", "pause plugin ", "for support"],
            )
        {
            inline = Some(None);
            continue;
        }
        let excluded = section.is_some_and(|s| {
            s.task.is_none()
                && (excluded_heading(&s.label.to_ascii_lowercase())
                    || starts(
                        &s.label.to_ascii_lowercase(),
                        &[
                            "roadmap",
                            "controls",
                            "features",
                            "sdk",
                            "known issues",
                            "development",
                        ],
                    ))
        });
        let new_condition = (update(low)
            || low.starts_with("from ") && active == Some(Task::Update))
            && low.contains("from ");
        if !excluded
            && (new_condition
                || update(low)
                || (low.contains("updating from ") && active.is_some())
                || (section.is_some_and(|s| s.label.eq_ignore_ascii_case("settings"))
                    && (low.contains("older") || low.contains("previous"))
                    && (low.contains("config") || low.contains("setting"))))
        {
            inline = Some(Some(Task::Update));
            condition = if new_condition {
                content
                    .split(['?', ':'])
                    .next()
                    .unwrap_or_default()
                    .to_owned()
            } else {
                String::new()
            };
        } else if starts(
            low,
            &[
                "by hand:",
                "easy way:",
                "for a manual install",
                "manual install:",
            ],
        ) {
            inline = Some(Some(Task::Install));
        } else if low.starts_with("needs:") || low.starts_with("needs ") {
            inline = Some(Some(Task::Prerequisites))
        }
        if let Some(i) = inline {
            active = i
        }
        if let Some(kind) = active {
            let mut name = section.map_or("", |v| v.label.as_str());
            if kind == Task::Update && !condition.is_empty() {
                name = &condition;
            }
            append(&mut out, kind, name, content, &mut remaining);
        } else if inline.is_none()
            && !excluded
            && section
                .is_none_or(|s| s.level == 1 && !excluded_heading(&s.label.to_ascii_lowercase()))
            && (standalone_step(low)
                || low.starts_with("close the game") && low.contains("install"))
        {
            append(&mut out, Task::Install, "", content, &mut remaining)
        }
    }
    out
}

#[cfg(test)]
mod tests;
