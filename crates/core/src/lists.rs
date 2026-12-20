//! Mod lists: named sets of mods that are switched on, to flip between (a co-op set, a god-mode
//! playthrough). A list can be shared as one line of text and imported again; import works out
//! which mods are already there, which can be installed and which need a source the player lacks.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, OFFICIAL_ID};
use crate::config::{SourceConfig, SourceKind};
use crate::error::{Error, Result};
use crate::state::InstallState;

/// The list every install starts with.
pub const DEFAULT_LIST: &str = "Default";
/// What a shared list starts with, so a pasted line is recognised.
pub const CODE_PREFIX: &str = "GTAVISTA-LIST:";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModList {
    pub name: String,
    /// Catalog keys of the mods that are on in this list.
    pub mods: Vec<String>,
}

/// The lists of one install, with the active one's mods as they are right now.
#[derive(Debug, Clone, Serialize)]
pub struct ListsView {
    pub active: String,
    pub lists: Vec<ModList>,
}

/// Where a mod in a shared list comes from.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SharedSource {
    Official,
    Registry {
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        public_key: Option<String>,
    },
    Github {
        repo: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SharedMod {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    pub source: SharedSource,
}

/// A list as it is shared.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SharedList {
    pub gtavista_modlist: u32,
    pub name: String,
    /// The build (or build family) the list was made on.
    #[serde(default)]
    pub build: String,
    pub mods: Vec<SharedMod>,
}

/// Mods that can be part of a list: everything GTA VIsta can switch on and off.
pub fn switchable(state: &InstallState) -> impl Iterator<Item = &crate::state::InstalledMod> {
    state.mods.values().filter(|m| m.installer.is_none())
}

/// The mods that are on right now (the live content of the active list).
pub fn current(state: &InstallState) -> Vec<String> {
    let mut v: Vec<String> = switchable(state)
        .filter(|m| m.enabled)
        .map(|m| m.key.clone())
        .collect();
    v.sort();
    v
}

pub fn active_name(state: &InstallState) -> String {
    state
        .active_list
        .clone()
        .unwrap_or_else(|| DEFAULT_LIST.to_string())
}

/// All lists, the active one filled with what is on now. There is always at least the default list.
pub fn view(state: &InstallState) -> ListsView {
    let active = active_name(state);
    let mut lists = state.lists.clone();
    if !lists.iter().any(|l| l.name == active) {
        lists.insert(
            0,
            ModList {
                name: active.clone(),
                mods: vec![],
            },
        );
    }
    for l in lists.iter_mut().filter(|l| l.name == active) {
        l.mods = current(state);
    }
    ListsView { active, lists }
}

pub fn check_name(name: &str) -> Result<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 60 || n.chars().any(char::is_control) {
        return Err(Error::Invalid(
            "a list name needs 1 to 60 ordinary characters".into(),
        ));
    }
    Ok(n.to_string())
}

/// Builds the shared form of a list.
pub fn share(
    name: &str,
    keys: &[String],
    catalog: &Catalog,
    sources: &[SourceConfig],
    state: &InstallState,
    build: &str,
) -> SharedList {
    let mods = keys
        .iter()
        .filter_map(|k| {
            let installed = state.mods.get(k);
            let cm = catalog.get(k);
            let (id, source_id) = match (cm, installed) {
                (Some(c), _) => (c.entry.id.clone(), c.source_id.clone()),
                (None, Some(m)) => (m.id.clone(), m.source.clone()),
                (None, None) => return None,
            };
            let source = if source_id == OFFICIAL_ID {
                SharedSource::Official
            } else {
                match sources.iter().find(|s| s.id == source_id).map(|s| &s.kind) {
                    Some(SourceKind::Registry { url, public_key }) => SharedSource::Registry {
                        url: url.clone(),
                        public_key: public_key.clone(),
                    },
                    Some(SourceKind::Github { owner, repo }) => SharedSource::Github {
                        repo: format!("{owner}/{repo}"),
                    },
                    None => return None,
                }
            };
            Some(SharedMod {
                id,
                name: cm
                    .map(|c| c.entry.name.clone())
                    .or_else(|| installed.map(|m| m.name.clone()))
                    .unwrap_or_default(),
                version: installed.map(|m| m.version.clone()).unwrap_or_default(),
                source,
            })
        })
        .collect();
    SharedList {
        gtavista_modlist: 1,
        name: name.to_string(),
        build: build.to_string(),
        mods,
    }
}

/// One line of text to paste anywhere (Reddit, Discord).
pub fn encode(list: &SharedList) -> String {
    format!(
        "{CODE_PREFIX}{}",
        B64.encode(serde_json::to_vec(list).unwrap_or_default())
    )
}

/// Reads a shared list: the one-line code (anywhere in the pasted text) or plain JSON.
pub fn decode(text: &str) -> Result<SharedList> {
    let text = text.trim();
    // Only accept our protocol and payload format. Catalog IDs are local to a publisher.
    let start = text
        .find(CODE_PREFIX)
        .map(|p| p + CODE_PREFIX.len())
        .or_else(|| {
            text.find("gtavista://list/")
                .map(|p| p + "gtavista://list/".len())
        });
    let list: SharedList = if let Some(pos) = start {
        let code: String = text[pos..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let bytes = B64
            .decode(code.as_bytes())
            .map_err(|_| Error::Invalid("this mod list code is damaged".into()))?;
        serde_json::from_slice(&bytes)
            .map_err(|_| Error::Invalid("this mod list code is damaged".into()))?
    } else if text.starts_with('{') {
        serde_json::from_str(text).map_err(|e| Error::Invalid(format!("not a mod list: {e}")))?
    } else {
        return Err(Error::Invalid(format!(
            "paste a mod list code (it starts with {CODE_PREFIX})"
        )));
    };
    if list.gtavista_modlist != 1 {
        return Err(Error::Invalid(
            "this mod list was made by a newer GTA VIsta; update first".into(),
        ));
    }
    if list.mods.len() > 500 {
        return Err(Error::Invalid("this mod list is too long".into()));
    }
    Ok(list)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ImportStatus {
    /// Installed already (maybe switched off): only needs switching on.
    Installed,
    /// In a source the player has: GTA VIsta installs it.
    Install,
    /// From a list or repo the player has not added.
    NeedsSource,
    /// The source is there but the mod is not (removed, or a typo).
    NotFound,
    /// Installed by its own installer: lists cannot switch it.
    NotSwitchable,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportItem {
    pub id: String,
    pub name: String,
    pub version: String,
    pub key: Option<String>,
    pub status: ImportStatus,
    pub source: SharedSource,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportPreview {
    pub list: SharedList,
    pub items: Vec<ImportItem>,
    /// Sources to add before the rest can be installed (each once).
    pub missing_sources: Vec<SharedSource>,
}

fn source_id_for(src: &SharedSource, sources: &[SourceConfig]) -> Option<String> {
    match src {
        SharedSource::Official => Some(OFFICIAL_ID.to_string()),
        SharedSource::Registry { url, .. } => sources
            .iter()
            .find(|s| matches!(&s.kind, SourceKind::Registry { url: u, .. } if u.eq_ignore_ascii_case(url)))
            .map(|s| s.id.clone()),
        SharedSource::Github { repo } => sources
            .iter()
            .find(|s| matches!(&s.kind, SourceKind::Github { owner, repo: r } if format!("{owner}/{r}").eq_ignore_ascii_case(repo)))
            .map(|s| s.id.clone()),
    }
}

/// Works out what importing a shared list involves on this install.
pub fn preview(
    list: SharedList,
    catalog: &Catalog,
    sources: &[SourceConfig],
    state: &InstallState,
) -> ImportPreview {
    let mut items = vec![];
    let mut missing: Vec<SharedSource> = vec![];
    for m in &list.mods {
        let sid = source_id_for(&m.source, sources);
        let key = sid.as_ref().map(|sid| {
            if sid == OFFICIAL_ID {
                m.id.clone()
            } else {
                format!("{sid}/{}", m.id)
            }
        });
        let status = match &key {
            None => {
                if !missing.contains(&m.source) {
                    missing.push(m.source.clone());
                }
                ImportStatus::NeedsSource
            }
            Some(k) => match state.mods.get(k) {
                Some(im) if im.installer.is_some() => ImportStatus::NotSwitchable,
                Some(_) => ImportStatus::Installed,
                None if catalog.get(k).is_some() => ImportStatus::Install,
                None => ImportStatus::NotFound,
            },
        };
        items.push(ImportItem {
            id: m.id.clone(),
            name: m.name.clone(),
            version: m.version.clone(),
            key,
            status,
            source: m.source.clone(),
        });
    }
    ImportPreview {
        list,
        items,
        missing_sources: missing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_round_trip_and_survive_surrounding_text() {
        let l = SharedList {
            gtavista_modlist: 1,
            name: "Co-op night".into(),
            build: "larp".into(),
            mods: vec![
                SharedMod {
                    id: "vi-mp".into(),
                    name: "VI:MP".into(),
                    version: "0.2.6".into(),
                    source: SharedSource::Official,
                },
                SharedMod {
                    id: "cam".into(),
                    name: "Cam".into(),
                    version: String::new(),
                    source: SharedSource::Github {
                        repo: "someone/cam".into(),
                    },
                },
            ],
        };
        let code = encode(&l);
        assert!(code.starts_with(CODE_PREFIX) && !code.contains(' '));
        let pasted = format!("My co-op list for GTA VIsta:\n\n{code}\n\nhave fun!");
        assert_eq!(decode(&pasted).unwrap(), l);
        assert_eq!(decode(&serde_json::to_string(&l).unwrap()).unwrap(), l);
        let bare = &code[CODE_PREFIX.len()..];
        assert_eq!(decode(&format!("gtavista://list/{bare}")).unwrap(), l);
        assert!(decode(&format!("AVIARY-LIST:{bare}")).is_err());
        assert!(decode(&format!("aviary://list/{bare}")).is_err());
        let legacy = serde_json::to_string(&l)
            .unwrap()
            .replace("gtavista_modlist", "aviary_modlist");
        assert!(decode(&legacy).is_err());
        assert!(decode("hello").is_err());
        assert!(decode(&format!("{CODE_PREFIX}!!!")).is_err());
    }
}
