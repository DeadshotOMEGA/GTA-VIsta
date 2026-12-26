//! Canonical keyboard chords used by reports, stored decisions, and edit previews.
use std::borrow::Cow;

/// Earlier previews used the function number as the report ID. Keep that
/// numbering and use a separate range for other Windows virtual keys.
pub(super) type KeyId = u16;
const VK_OFFSET: KeyId = 256;
const NUMPAD_ENTER: KeyId = 512;

const NAMED: &[(u8, &str, &str, &[&str])] = &[
    (0x08, "Backspace", "BACK", &["BACKSPACE"]),
    (0x09, "Tab", "TAB", &[]),
    (0x0D, "Enter", "RETURN", &["ENTER"]),
    (0x13, "Pause", "PAUSE", &[]),
    (0x14, "CapsLock", "CAPITAL", &["CAPSLOCK"]),
    (0x1B, "Escape", "ESCAPE", &["ESC"]),
    (0x20, "Space", "SPACE", &["SPACEBAR"]),
    (0x21, "PageUp", "PRIOR", &["PAGEUP", "PGUP"]),
    (0x22, "PageDown", "NEXT", &["PAGEDOWN", "PGDN"]),
    (0x23, "End", "END", &[]),
    (0x24, "Home", "HOME", &[]),
    (0x25, "Left", "LEFT", &["ARROWLEFT"]),
    (0x26, "Up", "UP", &["ARROWUP"]),
    (0x27, "Right", "RIGHT", &["ARROWRIGHT"]),
    (0x28, "Down", "DOWN", &["ARROWDOWN"]),
    (0x2C, "PrintScreen", "SNAPSHOT", &["PRINTSCREEN", "PRTSC"]),
    (0x2D, "Insert", "INSERT", &["INS"]),
    (0x2E, "Delete", "DELETE", &["DEL"]),
    (0x6A, "NumpadMultiply", "MULTIPLY", &[]),
    (0x6B, "NumpadAdd", "ADD", &[]),
    (0x6C, "NumpadSeparator", "SEPARATOR", &[]),
    (0x6D, "NumpadSubtract", "SUBTRACT", &[]),
    (0x6E, "NumpadDecimal", "DECIMAL", &[]),
    (0x6F, "NumpadDivide", "DIVIDE", &[]),
    (0x90, "NumLock", "NUMLOCK", &[]),
    (0x91, "ScrollLock", "SCROLL", &["SCROLLLOCK"]),
    (0xBA, "Semicolon", "OEM_1", &[";"]),
    (0xBB, "Equal", "OEM_PLUS", &["="]),
    (0xBC, "Comma", "OEM_COMMA", &[","]),
    (0xBD, "Minus", "OEM_MINUS", &["-"]),
    (0xBE, "Period", "OEM_PERIOD", &["."]),
    (0xBF, "Slash", "OEM_2", &["/"]),
    (0xC0, "Backquote", "OEM_3", &["\x60", "GRAVE"]),
    (0xDB, "BracketLeft", "OEM_4", &["["]),
    (0xDC, "Backslash", "OEM_5", &["\\"]),
    (0xDD, "BracketRight", "OEM_6", &["]"]),
    (0xDE, "Quote", "OEM_7", &["'"]),
    (0xE2, "IntlBackslash", "OEM_102", &[]),
];

fn from_vk(vk: u8) -> Option<KeyId> {
    if (0x70..=0x87).contains(&vk) {
        return Some(KeyId::from(vk - 111));
    }
    let id = VK_OFFSET + KeyId::from(vk);
    label(id).map(|_| id)
}

pub(super) fn vk(id: KeyId) -> Option<u8> {
    match id {
        1..=24 => Some(id as u8 + 111),
        VK_OFFSET..=511 => u8::try_from(id - VK_OFFSET).ok(),
        _ => None,
    }
}

pub(super) fn label(id: KeyId) -> Option<Cow<'static, str>> {
    match id {
        1..=24 => return Some(format!("F{id}").into()),
        NUMPAD_ENTER => return Some("NumpadEnter".into()),
        _ => {}
    }
    let vk = vk(id)?;
    match vk {
        b'0'..=b'9' | b'A'..=b'Z' => Some(char::from(vk).to_string().into()),
        0x60..=0x69 => Some(format!("Numpad{}", vk - 0x60).into()),
        _ => NAMED.iter().find(|k| k.0 == vk).map(|k| k.1.into()),
    }
}

pub(super) fn vk_label(id: KeyId) -> Option<String> {
    let vk = vk(id)?;
    let name = NAMED
        .iter()
        .find(|k| k.0 == vk)
        .map(|k| k.2.to_owned())
        .unwrap_or(label(id)?.to_ascii_uppercase());
    Some(format!("VK_{name}"))
}

fn decimal(raw: &str) -> Option<u8> {
    if let Some(hex) = raw.strip_prefix("0X") {
        u8::from_str_radix(hex, 16).ok()
    } else {
        raw.parse().ok()
    }
}

fn key(raw: &str, numeric_default: bool) -> Option<KeyId> {
    let name = raw.strip_prefix("VK_").unwrap_or(raw);
    if numeric_default && let Some(n) = decimal(name) {
        return from_vk(n);
    }
    if let [c] = name.as_bytes()
        && c.is_ascii_alphanumeric()
    {
        return from_vk(*c);
    }
    if let Some(v) = name.strip_prefix('F').and_then(|n| n.parse::<KeyId>().ok()) {
        return (1..=24).contains(&v).then_some(v);
    }
    if name == "NUMPADENTER" {
        return Some(NUMPAD_ENTER);
    }
    if let Some(n) = name
        .strip_prefix("NUMPAD")
        .and_then(|n| n.parse::<u8>().ok())
        .filter(|n| *n < 10)
    {
        return from_vk(0x60 + n);
    }
    if let Some(v) = decimal(name) {
        return from_vk(v);
    }
    NAMED
        .iter()
        .find(|k| name.eq_ignore_ascii_case(k.1) || name == k.2 || k.3.contains(&name))
        .and_then(|k| from_vk(k.0))
}

pub(super) fn parse(raw: &str, numeric_default: bool) -> Option<(KeyId, String)> {
    let mut mods = [false; 3];
    let normalized = raw.trim().to_ascii_uppercase();
    let mut parts = normalized.split('+').map(str::trim);
    let id = key(parts.next_back()?, numeric_default)?;
    for part in parts {
        let idx = match part {
            "CTRL" | "CONTROL" => 0,
            "SHIFT" => 1,
            "ALT" => 2,
            _ => return None,
        };
        if mods[idx] {
            return None;
        }
        mods[idx] = true;
    }
    let mut chord = String::new();
    for (on, name) in mods.into_iter().zip(["Ctrl+", "Shift+", "Alt+"]) {
        if on {
            chord.push_str(name)
        }
    }
    chord.push_str(&label(id)?);
    Some((id, chord))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalizes_keys_across_supported_formats() {
        for (raw, canonical) in [
            ("VK_F01", "F1"),
            ("135", "F24"),
            ("alt + control + VK_PRIOR", "Ctrl+Alt+PageUp"),
            ("ctrl + ArrowRight", "Ctrl+Right"),
            ("VK_NUMPAD1", "Numpad1"),
            ("0x61", "Numpad1"),
            ("1", "1"),
            ("VK_OEM_PLUS", "Equal"),
            ("NumpadEnter", "NumpadEnter"),
        ] {
            let (id, chord) = parse(raw, false).unwrap();
            assert_eq!(chord, canonical);
            assert_eq!(parse(canonical, false).unwrap().0, id);
        }
        assert_ne!(parse("1", false), parse("Numpad1", false));
        assert_ne!(parse("Enter", false), parse("NumpadEnter", false));
        assert_eq!(parse("8", true), parse("Backspace", false));
        assert!(parse("F25", false).is_none());
        assert!(parse("Ctrl+Control+A", false).is_none());
        assert!(parse("VK_LBUTTON", false).is_none());
    }
}
