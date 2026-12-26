//! Extract a bounded, display-only excerpt. The README cannot contribute links,
//! executable actions, file paths to open, or compatibility rules.
const MAX_TEXT: usize = 4_096;

pub(super) fn install_heading(title: &str) -> bool {
    !title.contains("](")
        && (title.split(|c: char| !c.is_ascii_alphanumeric()).any(|v| {
            matches!(
                v,
                "install" | "installation" | "installing" | "setup" | "quickstart"
            )
        }) || [
            "first launch",
            "first run",
            "quick start",
            "getting started",
        ]
        .iter()
        .any(|heading| title.replace('-', " ").contains(heading)))
}

pub(super) fn excluded_heading(title: &str) -> bool {
    title.split(|c: char| !c.is_ascii_alphanumeric()).any(|v| {
        matches!(
            v,
            "uninstall"
                | "uninstalling"
                | "removal"
                | "remove"
                | "development"
                | "developer"
                | "build"
                | "building"
                | "compiling"
                | "troubleshooting"
                | "issues"
                | "faq"
                | "changelog"
        )
    }) || title.trim_start_matches('*').starts_with("update")
}

// Several mod pages use an HTML anchor followed by an image for a section title.
pub(super) fn heading<'a>(line: &'a str, next: &str) -> Option<(usize, &'a str)> {
    let hashes = line.bytes().take_while(|c| *c == b'#').count();
    if (1..=6).contains(&hashes) && line[hashes..].starts_with(char::is_whitespace) {
        return Some((hashes, line[hashes..].trim()));
    }
    if let Some(key) = line
        .strip_prefix("<a name=")
        .or_else(|| line.strip_prefix("<a id="))
    {
        return Some((
            2,
            key.trim_start_matches(['"', '\''])
                .split(['"', '\'', ' ', '>'])
                .next()?,
        ));
    }
    if let Some(tail) = line.strip_prefix("<h")
        && let Some(level) = tail.chars().next()?.to_digit(10)
        && (1..=6).contains(&level)
    {
        return Some((level as usize, tail.split_once('>')?.1));
    }
    if line.starts_with(char::is_alphabetic)
        && line.len() <= 80
        && !line.ends_with('.')
        && next.len() >= 3
        && (next.bytes().all(|c| c == b'=') || next.bytes().all(|c| c == b'-'))
    {
        return Some((if next.starts_with('=') { 1 } else { 2 }, line));
    }
    if line.len() <= 80
        && line.starts_with("**")
        && line.trim_end_matches(':').ends_with("**")
        && line.matches("**").count() == 2
    {
        return Some((2, line));
    }
    None
}

// Keep labels and file names. Drop images, HTML, Markdown destinations,
// raw URLs, and bidi overrides. The UI always renders this as plain text.
pub(super) fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    let mut code = false;
    while let Some(c) = chars.next() {
        match c {
            '`' => code = !code,
            '<' if !code => {
                chars.by_ref().find(|&c| c == '>');
            }
            '!' if !code && chars.peek() == Some(&'[') => {
                chars.by_ref().find(|&c| c == ']');
                if chars.next_if_eq(&'(').is_some() {
                    chars.by_ref().find(|&c| c == ')');
                }
            }
            '[' if !code => (),
            ']' if !code => {
                if chars.next_if_eq(&'(').is_some() {
                    chars.by_ref().find(|&c| c == ')');
                }
            }
            '*' if !code && chars.next_if_eq(&'*').is_some() => (),
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200b}'..='\u{200f}' => (),
            '\t' => out.push(' '),
            c if c.is_control() => (),
            _ => out.push(c),
        }
    }
    out.trim_start_matches('>')
        .split_whitespace()
        .filter(|word| !word.contains("://"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn standalone_step(line: &str) -> bool {
    let step = line.trim_start_matches(|c: char| c.is_ascii_digit() || " -*.)".contains(c));
    [
        "copy ",
        "place ",
        "put ",
        "move ",
        "drop ",
        "drag ",
        "extract ",
        "run ",
        "double-click ",
        "install: ",
        "to install",
        "installation: ",
    ]
    .iter()
    .any(|prefix| step.starts_with(prefix))
        && [
            ".asi", ".dll", ".luau", ".bat", ".cmd", ".ps1", ".exe", ".msi", "mods", "plugins",
            "scripts",
        ]
        .iter()
        .any(|target| step.contains(target))
        && !step.contains("uninstall")
}

pub(super) fn extract(text: &str) -> Option<String> {
    let mut section = None;
    let mut excluded = false;
    let mut lines = text.lines().peekable();
    let mut notes = String::new();
    let mut fallback = String::new();
    let mut fence = None;
    let mut hidden = None;
    while let Some(raw) = lines.next() {
        let line = raw.trim_start_matches('\u{feff}').trim();
        let lower = line.to_ascii_lowercase();
        if let Some(end) = hidden {
            if lower.contains(end) {
                hidden = None;
            }
            continue;
        }
        if let Some(boundary) = fence {
            if line.starts_with(boundary) {
                fence = None;
            }
            continue;
        }
        if let Some(boundary) = ["```", "~~~"].into_iter().find(|v| line.starts_with(v)) {
            fence = Some(boundary);
            continue;
        }
        if let Some((_, end)) = [
            ("<!--", "-->"),
            ("<script", "</script>"),
            ("<style", "</style>"),
        ]
        .into_iter()
        .find(|(start, _)| lower.contains(start))
        {
            hidden = (!lower.contains(end)).then_some(end);
            continue;
        }
        if let Some((level, title)) = heading(&lower, lines.peek().copied().unwrap_or("").trim()) {
            excluded = excluded_heading(title);
            if section.is_some_and(|prior| level <= prior || excluded) {
                if !notes.is_empty() {
                    break;
                }
                section = None;
            }
            if section.is_none() {
                if !excluded && install_heading(title) {
                    section = Some(level);
                }
                continue;
            }
        }
        if excluded || line.is_empty() || line.bytes().all(|c| matches!(c, b'-' | b'=' | b'*')) {
            continue;
        }
        let display = plain(line.trim_start_matches('#'));
        if display.is_empty() {
            continue;
        }
        let target = if section.is_some() {
            &mut notes
        } else if !fallback.ends_with('…') && standalone_step(&display.to_ascii_lowercase()) {
            &mut fallback
        } else {
            continue;
        };
        if target.len() + display.len() + 4 > MAX_TEXT {
            // Keep complete steps when possible. One long paragraph can also
            // form the entire guide, in which case preserve a UTF-8 prefix.
            if target.is_empty() {
                target.push_str(&display[..display.floor_char_boundary(MAX_TEXT - 3)]);
            }
            target.push('…');
            if section.is_some() {
                break;
            }
            continue;
        }
        target.push_str(&display);
        target.push('\n');
    }
    let result = if notes.is_empty() { fallback } else { notes };
    (!result.is_empty()).then(|| result.trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_launch_keeps_setup_steps_around_the_program_name() {
        let guide = "## First launch\n1. Close the game.\n2. Run Tracker.exe.\n3. Choose your folders.\n4. Install the plugin.\n## Map\nOther usage.";
        let steps = extract(guide).unwrap();
        assert!(steps.starts_with("1. Close the game."));
        assert!(steps.ends_with("4. Install the plugin."));
        assert!(!steps.contains("Other usage"));
    }

    #[test]
    fn markdown_sections_and_mod_layouts_keep_steps_in_order() {
        let instructions = "\
## Requirements
Requires VISE.
## How to install
1. Close the game.
2. Open [releases](https://example.invalid/file) and extract the zip.
3. Copy `mods\\helper.dll` and **plugins\\main.asi**.
### Manual setup
Place `menu.luau` in the scripts folder.
### Uninstall
Delete the files.
## Contact
Unrelated note.";
        assert_eq!(
            extract(instructions).unwrap(),
            "\
1. Close the game.
2. Open releases and extract the zip.
3. Copy mods\\helper.dll and plugins\\main.asi.
Manual setup
Place menu.luau in the scripts folder."
        );
    }

    #[test]
    fn named_sections_work_with_image_headers_and_no_remote_content() {
        let instructions = r##"
<a href="#install">Install</a> · <a href="#faq">FAQ</a>
<a name="requirements"></a>
Back up your progress.
<a name="install"></a>
<p><img src="https://example.invalid/banner" alt="Install"></p>
![Image](https://example.invalid/image)
<script>
hidden
</script>
<!-- hidden -->
1. **Extract** the archive.
2. Run <b>Install.bat</b> with the game closed.
<a name="uninstall"></a>
Run Uninstall.bat.
"##;
        assert_eq!(
            extract(instructions).unwrap(),
            "1. Extract the archive.\n2. Run Install.bat with the game closed."
        );
        assert_eq!(
            extract("<h2>Installation</h2>\nRun Setup-`<version>`.exe\n<h2>FAQ</h2>\nAsk here.")
                .unwrap(),
            "Run Setup-<version>.exe"
        );
    }

    #[test]
    fn headings_can_be_optional_but_uninstall_and_code_examples_are_not_guides() {
        assert_eq!(
            extract("Install\n=======\nRun Setup.cmd.\n\nFAQ\n---\nIgnored.").unwrap(),
            "Run Setup.cmd."
        );
        assert_eq!(
            extract("# Project\nDrop `m.asi` into plugins.\nSee credits.").unwrap(),
            "Drop m.asi into plugins."
        );
        for body in [
            "## Uninstall\nRun cleanup.cmd.",
            "### Development setup\nCopy Debug.dll to mods.",
            "### Troubleshooting\nRun test.exe to diagnose startup.",
            "## Changelog\nImproved how the installer works.",
            "```sh\n## Install\nRun Setup.cmd\n```",
            "![Install](https://example.invalid/file)",
            "Read [the guide](https://example.invalid).",
        ] {
            assert_eq!(extract(body), None, "{body}");
        }
    }

    #[test]
    fn paths_survive_control_characters_and_large_sections_are_bounded() {
        let guide = format!(
            "**Setup**\nCopy `main.asi`\u{202e} into plugins.\n{}",
            "Long step.\n".repeat(2_000)
        );
        let result = extract(&guide).unwrap();
        assert!(result.starts_with("Copy main.asi into plugins."));
        assert!(result.len() <= MAX_TEXT);
        assert!(result.ends_with('…'));
        let long = format!("Run setup.cmd {}", "🎮".repeat(MAX_TEXT));
        for body in [format!("## Install\n{long}"), format!("{long}\n{long}")] {
            let result = extract(&body).unwrap();
            assert!(result.starts_with("Run setup.cmd"));
            assert!(result.len() <= MAX_TEXT);
            assert!(result.ends_with('…'));
        }
    }
}
