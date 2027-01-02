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

pub(super) fn chord(raw: &str) -> Option<(super::keyboard::KeyId, String)> {
    super::keyboard::parse(raw, false)
}

pub(super) fn setting_chord(selector: &str, raw: &str) -> Option<(super::keyboard::KeyId, String)> {
    let field = selector.rsplit('.').next()?;
    super::keyboard::parse(raw, field.ends_with("_vk") || field == "vk")
}

#[derive(Clone, Default)]
pub(super) struct Parsed {
    pub facts: Vec<Fact>,
    pub unresolved: bool,
    pub overrides: Vec<String>,
    pub saved: Option<String>,
    pub eat_shift: Option<usize>,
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

// Resolve device context before interpreting ambiguous names like A, Back or Left.
fn device_sections(fields: &Fields) -> std::collections::BTreeSet<String> {
    fields
        .iter()
        .filter_map(|(path, value)| {
            let (section, field) = path.rsplit_once('.').unwrap_or(("", path));
            (matches!(
                clean(field).as_str(),
                "device" | "inputdevice" | "inputtype"
            ) && matches!(
                clean(value).as_str(),
                "gamepad" | "controller" | "pad" | "joystick" | "mouse" | "xinput"
            ))
            .then(|| section.to_lowercase())
        })
        .collect()
}
fn keyboard_field(path: &str, excluded: &std::collections::BTreeSet<String>) -> bool {
    if excluded.contains("")
        || path
            .match_indices('.')
            .any(|(at, _)| excluded.contains(&path[..at]))
    {
        return false;
    }
    !path.split('.').any(|part| {
        let id = clean(part);
        [
            "gamepad",
            "controller",
            "joystick",
            "xinput",
            "mouse",
            "password",
            "authkey",
            "secret",
            "credential",
            "token",
            "apikey",
            "privatekey",
            "licensekey",
            "accesskey",
        ]
        .iter()
        .any(|s| id.contains(s))
            || id.starts_with("dpad")
            || id.starts_with("pad")
            || id.ends_with("button")
            || part
                .split(['_', '-', ' '])
                .any(|s| matches!(s, "pad" | "buttons"))
            || (id.ends_with("pad") && !id.ends_with("numpad") && !id.ends_with("keypad"))
    })
}

fn setting(name: &str, fields: Fields) -> Parsed {
    let mut result = Parsed::default();
    let excluded = device_sections(&fields);
    let map: BTreeMap<_, _> = fields
        .iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.as_str()))
        .collect();
    let dev_off = map
        .iter()
        .any(|(k, v)| matches!(k.as_str(), "dev" | "dev.dev" | "developmentmode") && disabled(v));
    for (k, v) in &map {
        if !keyboard_field(k, &excluded) || (name == "rtxmfg-universal.status.json" && *v == "0") {
            continue;
        }
        let (section, field) = k.rsplit_once('.').unwrap_or(("", k));
        let label = clean(field);
        if name == "persistentcars.ini" && section.is_empty() && field == "menu" {
            if chord(v).is_some() {
                result
                    .facts
                    .push(Fact::new("openMenu", v, k, "configReadOnly"));
            }
            continue;
        }
        if name == "rtx40mfg-ui.ini" && k == "overlay.togglekey" {
            if let Some((_, key)) = super::keyboard::parse(v, true) {
                result
                    .facts
                    .push(Fact::new("mfgMenu", &key, k, "configReadOnly"));
            }
            continue;
        }
        if name == "settings.ini"
            && field == "menu_key"
            && v.eq_ignore_ascii_case("auto")
            && map.contains_key("noclip_key")
            && map.contains_key("spooner_key")
        {
            result.overrides.push("keroseneAuto".into());
            continue;
        }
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
                    | "ctrl"
                    | "shift"
                    | "alt"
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
        let action = if name == "beige-shapewear-keys.ini" && field == "key" {
            "openMenu"
        } else if is_menu {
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
        if setting_chord(k, v).is_none() {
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
        Regex::new(r"(?i)\b(?:vh\.(?:key_down|key_pressed|hotkey)|(?:vise\.input\.|input[.:]|keyboard[.:])?(?:just_pressed|just_released|is_pressed|is_down|pressed|is_key_down|is_key_pressed|key_is_down|iskeydown|iskeypressed|iskeyjustpressed|getasynckeystate))\s*\(").unwrap()
    });
    static PAIR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*local\s+(\w+)\s*,\s*\w+\s*=(\s*),").unwrap());
    let mut constants = BTreeMap::new();
    let mut result = Parsed::default();
    let mut block = None;
    let status = name == "status-hud.luau";
    let tracker = name == "auto_tracker.luau";
    let mut eat_pressed = None;
    let mut eat_branch = false;
    let mut registered = BTreeMap::new();
    for (i, line) in input.lines().enumerate() {
        let masked = mask(line, &mut block);
        if name == "eatme.luau" {
            if masked.contains("vise.input.just_pressed(KEY_EAT)") {
                eat_pressed = Some(i);
            }
            if eat_pressed.is_some_and(|start| i == start + 1) {
                eat_branch = line
                    .trim()
                    .starts_with("if not vise.input.is_down(\"SHIFT\") then");
            }
            if eat_branch
                && eat_pressed.is_some_and(|start| i <= start + 6)
                && masked.trim() == "throw_meal()"
            {
                result.eat_shift = Some(i + 1);
            }
        }
        // In a parallel declaration the first value belongs to the first variable.
        // Keep the controller half out of the keyboard constant table.
        if let Some(pair) = PAIR.captures(&masked) {
            let value = line[pair.get(2).unwrap().range()].trim();
            constants.remove(&pair[1]);
            if let Some((_, key)) = literal(value) {
                if constants.len() >= 4096 {
                    return Err(());
                }
                constants.insert(pair[1].to_owned(), key);
            }
            continue;
        }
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
            let quoted = line[pos + 1..].trim_start().starts_with(['"', '\'']);
            let binding = quoted.then(|| chord(raw)).flatten().or_else(|| {
                (!quoted && (raw.starts_with("0x") || raw.parse::<u8>().is_ok()))
                    .then(|| super::keyboard::parse(raw, true))
                    .flatten()
            });
            if let Some((_, canonical)) = binding {
                if constants.len() >= 4096 {
                    return Err(());
                }
                constants.insert(field.clone(), canonical.clone());
                if status && matches!(field.as_str(), "menu_key" | "CONFIG.menu_key") {
                    let mut f = Fact::new("hudMenu", &canonical, &format!("L{}", i + 1), "script");
                    f.confidence = "default";
                    f.configurable = true;
                    result.facts.push(f);
                }
            }
        }
        for call in CALL.find_iter(&masked) {
            if masked[..call.start()].ends_with(['.', ':']) {
                continue;
            }
            let hotkey = call.as_str().to_ascii_lowercase().starts_with("vh.hotkey");
            if hotkey {
                let Some(comma) = masked[call.end()..].find(',') else {
                    result.unresolved = true;
                    continue;
                };
                let at = call.end() + comma;
                let callback = masked[at + 1..].trim_start();
                let name = callback
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.')
                    .next()
                    .unwrap_or("");
                let arg = line[call.end()..at].trim();
                let Some((_, key)) =
                    literal(arg).or_else(|| constants.get(arg).and_then(|key| chord(key)))
                else {
                    result.unresolved = true;
                    continue;
                };
                if name == "nil" {
                    if let Some(index) = registered.remove(&key) {
                        let fact: &mut Fact = &mut result.facts[index];
                        fact.active = false;
                    }
                    continue;
                }
                if !safe_label(name) {
                    result.unresolved = true;
                    continue;
                }
                let action = if name == "function" {
                    "luaHotkey"
                } else {
                    name
                };
                let mut f = Fact::new(action, &key, &format!("L{}", i + 1), "script");
                f.context = "unknown";
                registered.insert(key, result.facts.len());
                result.facts.push(f);
                if result.facts.len() > 4096 {
                    return Err(());
                }
                continue;
            }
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
            let binding = if let Some(value) = var {
                chord(value)
            } else if arg.starts_with(['"', '\'']) {
                literal(arg)
            } else if arg.starts_with("0x") || arg.parse::<u8>().is_ok() {
                super::keyboard::parse(arg, true)
            } else {
                None
            };
            let Some((key, raw)) = binding else {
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
            } else if name == "true_hulls.luau"
                && arg == "KEY"
                && masked.contains("UI.input.combo(")
            {
                "openMenu"
            } else if let Some(handler) = handler {
                handler
            } else if var.is_some() {
                arg
            } else {
                "input"
            };
            let mut fact = Fact::new(action, &raw, &format!("L{}", i + 1), "script");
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

fn literal(raw: &str) -> Option<(super::keyboard::KeyId, String)> {
    let quote = raw.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    chord(raw.strip_prefix(quote)?.strip_suffix(quote)?)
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
            if chord(key).is_some()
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

// The user chose one file. Relax the field-name heuristic, never the keyboard
// grammar. Do not return raw values, unrelated settings or absolute paths.
pub(super) fn inspect(input: &str, name: &str, ext: &str) -> Result<Vec<(String, String)>, ()> {
    let input = input.trim_start_matches('\u{feff}');
    if input.contains('\0') || input.lines().any(|l| l.len() > 16384) {
        return Err(());
    }
    let mut rows = Vec::new();
    let fields = fields(input, ext)?;
    let excluded = device_sections(&fields);
    // Preserve split modifier flags and project-specific virtual key formats.
    let known: BTreeMap<_, _> = setting(name, fields.clone())
        .facts
        .into_iter()
        .map(|fact| (fact.selector, fact.value))
        .collect();
    for (path, value) in fields {
        let lower = path.to_ascii_lowercase();
        let field = lower.rsplit('.').next().unwrap_or("");
        if !safe_label(&path)
            || !keyboard_field(&lower, &excluded)
            || matches!(
                field,
                "active"
                    | "enabled"
                    | "version"
                    | "name"
                    | "ctrl"
                    | "alt"
                    | "shift"
                    | "id"
                    | "action"
                    | "context"
            )
            || (value.parse::<u32>().is_ok() && !field.contains("key") && !field.ends_with("vk"))
        {
            continue;
        }
        if let Some((_, key)) = setting_chord(&lower, known.get(&lower).unwrap_or(&value)) {
            rows.push((path, key));
        }
    }
    Ok(rows)
}
