//! Setting and putting back single `key = value` lines in an ini file another mod placed (e.g. a
//! script mod that needs `max_source_bytes` raised in `vise.ini`). Every write goes through the
//! transaction, so a failed change leaves the file as it was.

use std::fs;

use crate::error::{IoContext, Result};
use crate::paths::Roots;
use crate::state::IniRecord;
use crate::tx::Tx;

/// Finds `key` in `[section]` (or before any section when `section` is empty).
/// Returns the line index and its current value.
fn find(lines: &[String], section: &str, key: &str) -> (Option<usize>, Option<String>, usize) {
    let mut in_section = section.is_empty();
    // Where a missing key goes: after the last line of the section (or the top, for no section).
    let mut insert_at = if section.is_empty() { 0 } else { lines.len() };
    let mut seen_section = false;
    for (i, raw) in lines.iter().enumerate() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            let name = line[1..line.len() - 1].trim();
            if in_section && seen_section {
                break;
            }
            in_section = name.eq_ignore_ascii_case(section);
            if in_section {
                seen_section = true;
                insert_at = i + 1;
            } else if section.is_empty() {
                break;
            }
            continue;
        }
        if !in_section {
            continue;
        }
        if !line.is_empty() && !line.starts_with(';') && !line.starts_with('#') {
            insert_at = i + 1;
        }
        let comment = line.starts_with(';') || line.starts_with('#');
        if let Some((k, v)) = line.split_once('=')
            && !comment
            && k.trim().eq_ignore_ascii_case(key)
        {
            return (Some(i), Some(v.trim().to_string()), insert_at);
        }
    }
    if !section.is_empty() && !seen_section {
        return (None, None, usize::MAX);
    }
    (None, None, insert_at)
}

/// Returns the new text with `key` set to `value` (`None` removes the key), and the old value.
pub fn set(text: &str, section: &str, key: &str, value: Option<&str>) -> (String, Option<String>) {
    let crlf = text.contains("\r\n");
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let (at, old, insert_at) = find(&lines, section, key);
    match (at, value) {
        (Some(i), Some(v)) => lines[i] = format!("{key} = {v}"),
        (Some(i), None) => {
            lines.remove(i);
        }
        (None, Some(v)) if insert_at == usize::MAX => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(format!("[{section}]"));
            lines.push(format!("{key} = {v}"));
        }
        (None, Some(v)) => lines.insert(insert_at, format!("{key} = {v}")),
        (None, None) => {}
    }
    let nl = if crlf { "\r\n" } else { "\n" };
    let mut out = lines.join(nl);
    out.push_str(nl);
    (out, old)
}

/// Writes `text` over `path` inside the transaction (the old file goes to the trash).
fn write(tx: &mut Tx, path: &std::path::Path, text: &str, n: usize) -> Result<()> {
    let staged = tx.trash_dir().join(format!("ini-new-{n}"));
    if let Some(p) = staged.parent() {
        fs::create_dir_all(p).ctx(|| p.display().to_string())?;
    }
    fs::write(&staged, text).ctx(|| staged.display().to_string())?;
    tx.trash(path, &format!("ini-old-{n}"))?;
    tx.copy(&staged, path)?;
    Ok(())
}

/// Switches a mod's ini values on (`on`) or puts the old values back. A value someone changed by
/// hand since GTA VIsta set it is left alone. A missing ini file is skipped (its mod is not there).
pub fn apply(tx: &mut Tx, roots: &Roots, records: &mut [IniRecord], on: bool) -> Result<()> {
    for (n, r) in records.iter_mut().enumerate() {
        if r.applied == on {
            continue;
        }
        let path = r.file.resolve(roots);
        let Ok(text) = fs::read_to_string(&path) else {
            r.applied = false;
            continue;
        };
        if on {
            let (new, old) = set(&text, &r.section, &r.key, Some(&r.value));
            if new != text {
                write(tx, &path, &new, n)?;
            }
            r.previous = old;
            r.applied = true;
        } else {
            let (_, now) = set(&text, &r.section, &r.key, None);
            if now.as_deref() == Some(r.value.as_str()) {
                let (new, _) = set(&text, &r.section, &r.key, r.previous.as_deref());
                if new != text {
                    write(tx, &path, &new, n)?;
                }
            }
            r.applied = false;
            r.previous = None;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::set;

    #[test]
    fn sets_and_restores_in_a_section() {
        let ini = "[vise]\r\ntick_hz = 60\r\nlog_level = info\r\n\r\n[other]\r\nx = 1\r\n";
        let (a, old) = set(ini, "vise", "max_source_bytes", Some("262144"));
        assert_eq!(old, None);
        assert_eq!(
            a,
            "[vise]\r\ntick_hz = 60\r\nlog_level = info\r\nmax_source_bytes = 262144\r\n\r\n[other]\r\nx = 1\r\n"
        );
        let (b, old) = set(&a, "VISE", "tick_hz", Some("30"));
        assert_eq!(old.as_deref(), Some("60"));
        assert!(b.contains("tick_hz = 30"));
        let (c, _) = set(&a, "vise", "max_source_bytes", None);
        assert_eq!(c, ini);
    }

    #[test]
    fn adds_a_missing_section_and_ignores_comments() {
        let (a, old) = set(
            "; enable_overlay = false\n",
            "vise",
            "enable_overlay",
            Some("true"),
        );
        assert_eq!(old, None);
        assert_eq!(
            a,
            "; enable_overlay = false\n\n[vise]\nenable_overlay = true\n"
        );
    }
}
