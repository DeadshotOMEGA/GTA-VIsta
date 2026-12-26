//! Conservative binding readers. Input text is data, never evaluated.
use regex::Regex;
use serde_json::Value;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Fact {
    pub name: String,
    pub value: String,
    pub selector: String,
    pub source: &'static str,
    pub context: &'static str,
    pub active: bool,
    pub confidence: &'static str,
    pub configurable: bool,
    pub default: Option<String>,
}

impl Fact {
    pub fn new(name: &str, value: &str, selector: &str, source: &'static str) -> Self {
        Self {
            name: name.chars().take(80).collect(),
            value: value.trim().chars().take(48).collect(),
            selector: selector.chars().take(128).collect(),
            source,
            context: "global",
            active: true,
            confidence: match source {
                "script" => "declared",
                "guide" | "builtin" => "default",
                _ => "configured",
            },
            configurable: source == "setting",
            default: None,
        }
    }
}

pub(super) fn chord(raw: &str) -> Option<(u8, String)> {
    let mut mods = [false; 3];
    let normalized = raw.trim().to_ascii_uppercase();
    let mut parts = normalized.split('+').map(str::trim);
    let last = parts.next_back()?;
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
    let key = if let Some(n) = last.strip_prefix("VK_F").or_else(|| last.strip_prefix('F')) {
        n.parse::<u8>().ok()?
    } else {
        let vk = if let Some(h) = last.strip_prefix("0X") {
            u8::from_str_radix(h, 16).ok()?
        } else {
            last.parse::<u8>().ok()?
        };
        vk.checked_sub(111)?
    };
    if !(1..=12).contains(&key) {
        return None;
    }
    let mut label = String::new();
    for (on, name) in mods.into_iter().zip(["Ctrl+", "Shift+", "Alt+"]) {
        if on {
            label.push_str(name)
        }
    }
    Some((key, format!("{label}F{key}")))
}

#[derive(Clone, Default)]
pub(super) struct Parsed {
    pub facts: Vec<Fact>,
    pub unresolved: bool,
    pub overrides: Vec<String>,
    pub saved: Option<String>,
}

fn disabled(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "0" | "off" | "false" | "no" | "disabled"
    )
}
fn clean(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .flat_map(char::to_lowercase)
        .collect()
}
fn context(value: &str) -> &'static str {
    match clean(value).as_str() {
        "menu" | "menuonly" => "menu",
        "gameplay" | "ingame" => "gameplay",
        "driving" | "vehicle" => "driving",
        "onfoot" => "onFoot",
        "global" | "always" => "global",
        _ => "unknown",
    }
}
fn safe_label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 80
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || " _./-:()".contains(c))
}

type Fields = Vec<(String, String)>;
fn flatten(v: &Value, prefix: &str, depth: usize, out: &mut Fields) -> Result<(), ()> {
    if depth > 16 || prefix.len() > 240 || out.len() >= 8192 {
        return Err(());
    }
    match v {
        Value::Object(obj) => {
            for (k, v) in obj {
                flatten(v, &format!("{prefix}.{k}"), depth + 1, out)?;
            }
        }
        Value::Array(arr) => {
            for (i, v) in arr.iter().enumerate() {
                flatten(v, &format!("{prefix}.{i}"), depth + 1, out)?;
            }
        }
        Value::String(s) => out.push((prefix.trim_start_matches('.').into(), s.clone())),
        Value::Null => {}
        _ => out.push((prefix.trim_start_matches('.').into(), v.to_string())),
    }
    Ok(())
}

fn xml(input: &str) -> Result<Fields, ()> {
    use quick_xml::events::Event;
    let mut r = quick_xml::Reader::from_str(input);
    let mut stack: Vec<String> = vec![];
    let mut fields = vec![];
    loop {
        let event = r.read_event().map_err(|_| ())?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let name = e.name().as_ref().to_string();
                if !safe_label(&name) || stack.len() >= 16 {
                    return Err(());
                }
                let mut key = name.clone();
                let mut attrs = vec![];
                for a in e.attributes() {
                    let a = a.map_err(|_| ())?;
                    if attrs.len() >= 64 || a.value.len() > 2048 {
                        return Err(());
                    }
                    let attr = a.key.as_ref().to_string();
                    let value = a.value.to_string();
                    if matches!(attr.as_str(), "name" | "action" | "id") && safe_label(&value) {
                        key = value.clone()
                    }
                    attrs.push((attr, value));
                }
                for (attr, v) in attrs {
                    let field = if attr == "value" {
                        key.clone()
                    } else {
                        format!("{key}.{attr}")
                    };
                    fields.push((field, v));
                }
                // Empty elements and start elements differ even if their attributes match.
                if matches!(event, Event::Start(_)) {
                    stack.push(name)
                }
            }
            Event::Text(t) if !stack.is_empty() => {
                let s: &str = t.as_ref();
                if !s.trim().is_empty() {
                    fields.push((stack.join("."), s.trim().into()))
                }
            }
            Event::End(_) => {
                stack.pop().ok_or(())?;
            }
            Event::DocType(_) | Event::GeneralRef(_) => return Err(()),
            Event::Eof => break,
            _ => {}
        }
        if fields.len() > 8192 {
            return Err(());
        }
    }
    if !stack.is_empty() {
        return Err(());
    }
    Ok(fields)
}

fn fields(input: &str, ext: &str) -> Result<Fields, ()> {
    let mut fields = vec![];
    match ext {
        "json" | "toml" => {
            let value = if ext == "json" {
                serde_json::from_str(input).map_err(|_| ())?
            } else {
                serde_json::to_value(input.parse::<toml::Table>().map_err(|_| ())?)
                    .map_err(|_| ())?
            };
            flatten(&value, "", 0, &mut fields)?;
        }
        "xml" => return xml(input),
        _ => {
            let mut section = "";
            for line in input.lines() {
                let l = line.split([';', '#']).next().unwrap_or_default().trim();
                if l.starts_with('[') && l.ends_with(']') {
                    section = l.trim_matches(['[', ']']).trim();
                    if section.len() > 128 {
                        return Err(());
                    }
                } else if let Some((k, v)) = l.split_once(['=', ':']) {
                    if fields.len() >= 8192 {
                        return Err(());
                    }
                    let name = if section.is_empty() {
                        k.trim().to_string()
                    } else {
                        format!("{section}.{}", k.trim())
                    };
                    fields.push((name, v.trim().trim_matches(['"', '\'']).to_owned()));
                }
            }
        }
    }
    Ok(fields)
}

fn setting(name: &str, fields: Fields) -> Parsed {
    let mut result = Parsed::default();
    let map: BTreeMap<_, _> = fields
        .iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.as_str()))
        .collect();
    let dev_off = map
        .iter()
        .any(|(k, v)| matches!(k.as_str(), "dev" | "dev.dev" | "developmentmode") && disabled(v));
    for (k, v) in &map {
        let (section, field) = k.rsplit_once('.').unwrap_or(("", k));
        let label = clean(field);
        if matches!(
            name,
            "status-hud.json" | "status-hud-settings.json" | "status-hud.ini"
        ) && (k == "menu_key" || k == "menu_key.key")
        {
            if map
                .get("menu_key.default")
                .is_some_and(|d| chord(d).is_none_or(|v| v.0 != 12))
            {
                continue;
            }
            if chord(v).is_some() {
                result.saved = Some(v.to_string())
            }
            continue;
        }
        let is_menu = name == "vise-menu-settings.json" && k == "ui.toggle_vk";
        let key_section = section.split('.').any(|s| {
            matches!(
                s,
                "keys"
                    | "keyboard"
                    | "keybinds"
                    | "keybindings"
                    | "hotkeys"
                    | "shortcuts"
                    | "bindings"
                    | "controls"
            )
        });
        let is_field = (label.ends_with("key")
            && !matches!(
                label.as_str(),
                "monkey"
                    | "donkey"
                    | "turkey"
                    | "apikey"
                    | "licensekey"
                    | "privatekey"
                    | "publickey"
                    | "secretkey"
                    | "productkey"
                    | "accesskey"
                    | "registrykey"
            ))
            || label.ends_with("hotkey")
            || label.ends_with("keybind")
            || label.ends_with("keycode")
            || field.ends_with("_vk")
            || field.starts_with("key_")
            || matches!(field, "vk" | "shortcut" | "binding" | "hotkey");
        if !is_field && !key_section {
            continue;
        }
        if !safe_label(k)
            || matches!(
                field,
                "enabled"
                    | "context"
                    | "active"
                    | "version"
                    | "default"
                    | "name"
                    | "action"
                    | "id"
                    | "dev"
            )
        {
            continue;
        }
        let related = |field: &str| {
            map.get(&if section.is_empty() {
                field.to_string()
            } else {
                format!("{section}.{field}")
            })
            .copied()
        };
        let action = if is_menu {
            "viseMenu"
        } else if matches!(
            field,
            "key" | "hotkey" | "vk" | "keycode" | "shortcut" | "binding"
        ) {
            related("action")
                .or_else(|| related("name"))
                .filter(|s| safe_label(s))
                .unwrap_or(if section.is_empty() { field } else { section })
        } else {
            field
        };
        if is_menu
            && (chord(v).is_some()
                || disabled(v)
                || v.parse::<u8>().is_ok()
                || v.eq_ignore_ascii_case("insert"))
        {
            result.overrides.push("viseMenu".into())
        }
        if chord(v).is_none() {
            continue;
        }
        // An unlabelled integer in a controls table may be a count, not a VK.
        if !is_field
            && !matches!(
                section,
                "keys" | "hotkeys" | "bindings" | "keybindings" | "keybinds"
            )
            && v.parse::<u32>().is_ok()
        {
            continue;
        }
        let mut fact = Fact::new(action, v, k, "setting");
        if !v.contains('+') {
            let mut prefix = String::new();
            for (field, modifier) in [("ctrl", "Ctrl+"), ("shift", "Shift+"), ("alt", "Alt+")] {
                if related(field).is_some_and(|v| {
                    matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
                }) {
                    prefix.push_str(modifier)
                }
            }
            fact.value = prefix + &fact.value;
        }
        fact.active = !(related("enabled").is_some_and(disabled)
            || related("active").is_some_and(disabled)
            || map.get("enabled").is_some_and(|v| disabled(v))
            || map
                .get(&format!("{k}_enabled"))
                .is_some_and(|v| disabled(v))
            || (dev_off && (section == "dev" || name == "variableweather.ini")));
        if let Some(ctx) = related("context") {
            fact.context = context(ctx)
        }
        result.facts.push(fact);
    }
    result
}

// Mask comments and quoted strings before looking for code. Keep byte offsets
// so only the original *argument* of a matched input call needs decoding.
fn mask(line: &str, block: &mut Option<String>) -> String {
    let b = line.as_bytes();
    let mut m = b.to_vec();
    let mut i = 0;
    while i < b.len() {
        if let Some(end) = block.as_ref() {
            if let Some(n) = line[i..].find(end) {
                m[i..i + n + end.len()].fill(b' ');
                i += n + end.len();
                *block = None
            } else {
                m[i..].fill(b' ');
                break;
            }
        } else if b[i] == b'['
            && b[i + 1..].iter().take_while(|&&c| c == b'=').count() <= 32
            && b[i + 1..].iter().find(|&&c| c != b'=') == Some(&b'[')
        {
            let n = b[i + 1..].iter().take_while(|&&c| c == b'=').count();
            *block = Some(format!("]{}]", "=".repeat(n)));
        } else if b[i..].starts_with(b"--") {
            if b[i + 2..].starts_with(b"[[") || b[i + 2..].starts_with(b"[=") {
                i += 2
            } else {
                m[i..].fill(b' ');
                break;
            }
        } else if matches!(b[i], b'"' | b'\'' | b'\x60') {
            let start = i;
            i += 1;
            while i < b.len() {
                if b[i] == b[start] {
                    i += 1;
                    break;
                }
                i = if b[i] == b'\\' {
                    (i + 2).min(b.len())
                } else {
                    i + 1
                };
            }
            m[start..i].fill(b' ');
        } else {
            i += 1
        }
    }
    String::from_utf8(m).unwrap_or_default()
}
fn script(name: &str, input: &str) -> Result<Parsed, ()> {
    static ASSIGN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b([\w.]+)\s*=\s*$").unwrap());
    static CALL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:vise\.input\.|input[.:]|keyboard[.:])?(?:just_pressed|just_released|is_pressed|is_down|pressed|is_key_down|is_key_pressed|iskeydown|iskeypressed|iskeyjustpressed|getasynckeystate)\s*\(").unwrap()
    });
    let mut constants = BTreeMap::new();
    let mut result = Parsed::default();
    let mut block = None;
    let status = name == "status-hud.luau";
    let tracker = name == "auto_tracker.luau";
    for (i, line) in input.lines().enumerate() {
        let masked = mask(line, &mut block);
        for (pos, _) in masked.match_indices('=') {
            if masked.as_bytes().get(pos + 1) == Some(&b'=') {
                continue;
            }
            let start = masked[..pos]
                .rfind([',', '{', ';', '='])
                .map_or(0, |i| i + 1);
            let Some(c) = ASSIGN.captures(&masked[start..=pos]) else {
                continue;
            };
            let field = c[1].to_string();
            let raw = line[pos + 1..]
                .split([',', ';', '}', ' ', '\t'])
                .find(|s| !s.is_empty())
                .unwrap_or("")
                .trim_matches(['"', '\'']);
            constants.remove(&field);
            if chord(raw).is_some() {
                if constants.len() >= 4096 {
                    return Err(());
                }
                constants.insert(field.clone(), raw.to_owned());
                if status && matches!(field.as_str(), "menu_key" | "CONFIG.menu_key") {
                    let mut f = Fact::new("hudMenu", raw, &format!("L{}", i + 1), "script");
                    f.confidence = "default";
                    f.configurable = true;
                    result.facts.push(f);
                }
            }
        }
        for call in CALL.find_iter(&masked) {
            let Some(len) = masked[call.end()..].find(')') else {
                result.unresolved = true;
                continue;
            };
            let arg = line[call.end()..call.end() + len].trim();
            if status && arg.ends_with("menu_key") {
                continue;
            }
            let var = constants
                .get(arg)
                .or_else(|| arg.strip_prefix("CONFIG.").and_then(|k| constants.get(k)));
            let raw = var
                .map(String::as_str)
                .unwrap_or_else(|| arg.trim_matches(['"', '\'']));
            let Some((key, _)) = chord(raw) else {
                if !arg.starts_with(['"', '\'']) && arg.parse::<u32>().is_err() {
                    result.unresolved = true
                }
                continue;
            };
            let handler = masked[call.end() + len + 1..]
                .trim()
                .strip_prefix("then ")
                .and_then(|s| s.split_once('('))
                .map(|(s, _)| s.trim())
                .filter(|s| safe_label(s) && !s.contains(' '));
            let action = if tracker && key == 10 {
                "snapshot"
            } else if let Some(handler) = handler {
                handler
            } else if var.is_some() {
                arg
            } else {
                "input"
            };
            let mut fact = Fact::new(action, raw, &format!("L{}", i + 1), "script");
            if !raw.contains('+')
                && masked.contains(" and ")
                && !masked.contains(" or ")
                && !masked.contains("not ")
            {
                let mut prefix = String::new();
                let lower = line.to_ascii_lowercase().replace('\'', "\"");
                for (modifier, keys) in [
                    ("Ctrl+", &["ctrl", "control"][..]),
                    ("Shift+", &["shift"][..]),
                    ("Alt+", &["alt"][..]),
                ] {
                    if keys.iter().any(|k| {
                        lower.contains(&format!("is_down(\"{k}\")"))
                            || lower.contains(&format!("is_key_down(\"{k}\")"))
                    }) {
                        prefix.push_str(modifier)
                    }
                }
                fact.value = prefix + &fact.value;
            }
            if tracker || masked.contains(" and ") || masked.contains(" or ") {
                fact.context = "unknown"
            }
            result.facts.push(fact);
            if result.facts.len() > 4096 {
                return Err(());
            }
        }
    }
    if block.is_some() {
        return Err(());
    }
    Ok(result)
}

fn guide(name: &str, input: &str) -> Result<Parsed, ()> {
    let mut result = Parsed::default();
    let mut controls = name.starts_with("controls.") || name.starts_with("hotkeys.");
    let mut code = false;
    for (i, line) in input.lines().enumerate() {
        let line = line.trim();
        if line.starts_with("\x60\x60\x60") {
            code = !code;
            continue;
        }
        if code {
            continue;
        }
        if line.starts_with('#') || line.ends_with(':') {
            controls = matches!(
                clean(line).as_str(),
                "controls" | "keybindings" | "keyboardcontrols" | "hotkeys" | "keyboardshortcuts"
            );
        } else if controls {
            let row = line.trim_matches('|').trim_start_matches(['-', '*', ' ']);
            let Some((key, action)) = row
                .split_once('|')
                .or_else(|| row.split_once(" - "))
                .or_else(|| row.split_once(':'))
            else {
                continue;
            };
            let key = key.trim().trim_matches(['\x60', '*']);
            let action = action.trim();
            if key.starts_with(['F', 'f'])
                && chord(key).is_some()
                && safe_label(action)
                && ![
                    "requires",
                    "compatib",
                    "other mod",
                    "see ",
                    "press ",
                    "example",
                ]
                .iter()
                .any(|s| action.to_lowercase().contains(s))
            {
                result
                    .facts
                    .push(Fact::new(action, key, &format!("L{}", i + 1), "guide"));
                if result.facts.len() > 4096 {
                    return Err(());
                }
            }
        }
    }
    Ok(result)
}

pub(super) fn parse(name: &str, ext: &str, input: &str) -> Result<Parsed, ()> {
    let input = input.trim_start_matches('\u{feff}');
    if input.contains('\0') || input.lines().any(|l| l.len() > 16384) {
        return Err(());
    }
    match ext {
        "lua" | "luau" => script(name, input),
        "md" | "txt" => guide(name, input),
        _ => Ok(setting(name, fields(input, ext)?)),
    }
}
