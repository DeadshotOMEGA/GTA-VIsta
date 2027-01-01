//! Read the native keyboard configuration of the linked LootGoblin copy.
use super::*;
use serde::Deserialize;

pub(super) const PROJECT: &str = "https://github.com/Matotoru/LootGoblinTracker";
const SETTINGS: &str = "server/config.json";
const SOURCE: &str = "{LootGoblin}/server/config.json";
const LIMIT: u64 = 64 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    vodka_dir: PathBuf,
    overlay_mode: String,
    #[serde(default)]
    plugin_paused: bool,
    #[serde(default)]
    overlay_config: Keys,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Keys {
    gps_key: Option<u8>,
    mark_key: Option<u8>,
    menu_key: Option<u8>,
    delay_less_key: Option<u8>,
    delay_more_key: Option<u8>,
}

const FIELDS: [(&str, &str, u8); 5] = [
    ("gpsKey", "lootGps", 118),
    ("markKey", "lootFound", 119),
    ("menuKey", "lootMenu", 78),
    ("delayLessKey", "lootDelayLess", 219),
    ("delayMoreKey", "lootDelayMore", 221),
];

fn codes(keys: &Keys) -> Option<[Option<u8>; 5]> {
    let values = [
        keys.gps_key,
        keys.mark_key,
        keys.menu_key,
        keys.delay_less_key,
        keys.delay_more_key,
    ];
    let mut used = BTreeSet::new();
    for (value, (_, _, fallback)) in values.into_iter().zip(FIELDS) {
        let key = value.unwrap_or(fallback);
        if key != 0
            && (!matches!(key, 48..=57 | 65..=90 | 112..=123 | 219 | 221) || !used.insert(key))
        {
            return None;
        }
    }
    Some(values)
}

fn recognized_version(copy: &crate::applications::BindingCopy) -> bool {
    copy.version.as_deref().is_some_and(|version| {
        version
            .trim_start_matches('v')
            .parse::<semver::Version>()
            .is_ok_and(|v| v.major == 1 && v.minor == 7)
    })
}

fn read(copy: &crate::applications::BindingCopy) -> Option<Settings> {
    if !recognized_version(copy) {
        return None;
    }
    let bytes = workspace::regular(&copy.root.join(SETTINGS), LIMIT).ok()??;
    let text = std::str::from_utf8(&bytes).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

pub(super) fn scan(s: &mut Scan<'_>) {
    let copy = match &s.ctx.lootgoblin {
        Ok(Some(copy)) => copy,
        Ok(None) => return,
        Err(()) => return s.gap("linkedSettings", "folder", Some("{LootGoblin}")),
    };
    let Some(cfg) = read(copy) else {
        return s.gap(
            "linkedSettings",
            "file",
            Some("{LootGoblin}/server/config.json"),
        );
    };
    if !cfg.vodka_dir.is_absolute() {
        return s.gap(
            "linkedSettings",
            "file",
            Some("{LootGoblin}/server/config.json"),
        );
    }
    let recognized_target = crate::ownership::path_key(&cfg.vodka_dir)
        .ok()
        .zip(
            s.ctx
                .roots
                .iter()
                .find(|(_, token, _)| token == "{runner}")
                .and_then(|(root, _, _)| crate::ownership::path_key(root).ok()),
        )
        .is_some_and(|(configured, selected)| configured == selected);
    if !recognized_target {
        return;
    }
    let Some(keys) = codes(&cfg.overlay_config) else {
        return s.gap(
            "linkedSettings",
            "file",
            Some("{LootGoblin}/server/config.json"),
        );
    };
    let native = s.ctx.owners.values().find(|owner| {
        owner.active
            && owner.project.as_ref() == Some(&copy.project)
            && owner.label.eq_ignore_ascii_case("auto_tracker.asi")
    });
    let active = native.is_some() && cfg.overlay_mode == "native" && !cfg.plugin_paused;
    let owner = Owner {
        label: "LootGoblin Tracker".into(),
        path: "{LootGoblin}".into(),
        project: Some(copy.project.clone()),
        version: copy.version.clone(),
        loader: "application",
        active,
        system: false,
        file_digest: None,
        hash: digest((
            &copy.root,
            &copy.version,
            &cfg.overlay_mode,
            cfg.plugin_paused,
            native.map(|o| &o.hash),
        )),
    };
    s.report.checked += 1;
    for ((selector, action, fallback), value) in FIELDS.into_iter().zip(keys) {
        let vk = value.unwrap_or(fallback);
        let Some((_, chord)) = keyboard::parse(&vk.to_string(), true) else {
            continue;
        };
        let mut f = Fact::new(
            action,
            &chord,
            &format!("overlayConfig.{selector}"),
            "application",
        );
        f.default = keyboard::parse(&fallback.to_string(), true).map(|(_, key)| key);
        f.configurable = true;
        f.context = "gameplay";
        if value.is_none() {
            f.confidence = "default";
        }
        s.claim(&owner, &f, SOURCE, &digest((selector, value)));
    }
}

pub(super) fn documented_action(name: &str) -> Option<&'static str> {
    let normalized = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    match normalized.as_str() {
        "gps" | "selectgpsdestination" | "setremovablegpsroute" => Some("lootGps"),
        "togglefound" | "togglecollectiblefound" => Some("lootFound"),
        "filterdrawer" | "filtermenu" | "togglefiltermenu" => Some("lootMenu"),
        "decreasecamerasyncdelay" | "delay5msless" => Some("lootDelayLess"),
        "increasecamerasyncdelay" | "delay5msmore" => Some("lootDelayMore"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lootgoblin_custom_keys_take_precedence_and_disable_zero() {
        let s: Settings = serde_json::from_str(
            r#"{
            "vodkaDir":"runner",
            "overlayMode":"native",
            "overlayConfig":{"gpsKey":117,"markKey":0,"menuKey":65}
        }"#,
        )
        .unwrap();
        assert_eq!(
            codes(&s.overlay_config),
            Some([Some(117), Some(0), Some(65), None, None])
        );
        let invalid = Keys {
            gps_key: Some(119),
            ..Keys::default()
        };
        assert_eq!(codes(&invalid), None);
        let invalid = Keys {
            gps_key: Some(145),
            ..Keys::default()
        };
        assert_eq!(codes(&invalid), None);
    }
}
