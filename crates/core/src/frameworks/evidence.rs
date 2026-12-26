//! Evidence from small, known files. Manifest entries are looked up by a name
//! from discovery. No path supplied by a manifest or a log is ever opened.
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::SystemTime;

use serde::{Deserialize, de::DeserializeOwned};

use super::{BundleFile, Context, LogLine, plain};
use crate::paths::Roots;

const LIMIT: u64 = 1024 * 1024;

/// Americas Launcher's marker belongs to a runner checkout, two levels above
/// target/release/vodka.exe. Never walk the machine looking for other markers.
pub(super) fn launcher_version(runner: &Path) -> Option<String> {
    let release = runner.parent()?;
    let target = release.parent()?;
    if !runner.file_name()?.eq_ignore_ascii_case("vodka.exe")
        || !release.file_name()?.eq_ignore_ascii_case("release")
        || !target.file_name()?.eq_ignore_ascii_case("target")
    {
        return None;
    }
    let path = target.parent()?.join(".launcher-source");
    if !plain(&path, false) {
        return None;
    }
    let mut metadata = String::new();
    File::open(path)
        .ok()?
        .take(4097)
        .read_to_string(&mut metadata)
        .ok()?;
    if metadata.len() > 4096 {
        return None;
    }
    let mut tags = metadata
        .lines()
        .filter_map(|line| line.trim().strip_prefix("tag="));
    let tag = tags.next()?;
    if tags.next().is_some() || tag.len() > 64 {
        return None;
    }
    semver::Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?;
    Some(tag.to_string())
}

pub(crate) fn json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    if !plain(path, false) || fs::metadata(path).ok()?.len() > LIMIT {
        return None;
    }
    let mut data = vec![];
    File::open(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() as u64 > LIMIT {
        return None;
    }
    serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data)).ok()
}

fn version(value: &str) -> Option<String> {
    let v = value.split([' ', ';', ':', ',', ']', '\'', ')']).next()?;
    (v.len() <= 64
        && v.trim_start_matches('v')
            .starts_with(|c: char| c.is_ascii_digit())
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_+".contains(&b)))
    .then(|| v.to_string())
}

/// UiKit has its own release number. This exact DLL shipped with Wardrobe
/// Studio v1.0.8. The version is defined in the tagged UiKit source:
/// https://github.com/SirReborn/wardrobe-studio/blob/v1.0.8/uikit/src/internal.h#L8-L9
pub(super) fn uikit_version(digest: Option<&str>) -> Option<&'static str> {
    const UIKIT_1_1_2: &str = "bef2e474a5bb30c0f8830adf2500d20e5545660b9837a1b07e410cc48645cf3b";
    digest?.eq_ignore_ascii_case(UIKIT_1_1_2).then_some("1.1.2")
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct Installer {
    pub schema: String,
    pub file_hashes: BTreeMap<String, String>,
    pub installed_at_utc: Option<String>,
    pub backed_up_existing_vicehook: bool,
    pub backed_up_existing_xinput: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct Bundle {
    pub schema: String,
    pub version: String,
    target_build: String,
    vicehook_abi: String,
    compat_libraries: Vec<String>,
    bundled_kerosene: Option<Trainer>,
}

#[derive(Deserialize)]
struct Trainer {
    version: String,
}

#[derive(Default)]
pub(crate) struct Manifest {
    hashes: BTreeMap<String, String>,
    pub vise: Option<String>,
    pub vicehook: Option<String>,
    pub kerosene: Option<String>,
    pub build: Option<String>,
    pub bridge: bool,
}

impl Manifest {
    pub fn read(root: &Path) -> Self {
        let installer = json::<Installer>(&root.join(".vise-install-manifest.json"))
            .filter(|m| m.schema == "vise.installer_manifest.v1")
            .unwrap_or_default();
        let hashes: BTreeMap<String, String> = installer
            .file_hashes
            .into_iter()
            .map(|(name, hash)| (name.replace('\\', "/").to_ascii_lowercase(), hash))
            .collect();
        let path = root.join("vise-bundle.json");
        let bundle = json::<Bundle>(&path)
            .filter(|b| {
                b.schema == "vise.bundle_manifest.v1"
                    && hashes.get("vise-bundle.json").is_none_or(|h| {
                        crate::crypto::sha256_file(&path)
                            .is_ok_and(|actual| h.eq_ignore_ascii_case(&actual))
                    })
            })
            .unwrap_or_default();
        Self {
            hashes,
            vise: version(&bundle.version),
            vicehook: version(&bundle.vicehook_abi),
            kerosene: bundle.bundled_kerosene.and_then(|k| version(&k.version)),
            build: version(&bundle.target_build),
            bridge: bundle
                .compat_libraries
                .iter()
                .any(|n| n.eq_ignore_ascii_case("ViceHook.dll")),
        }
    }

    pub fn matches(&self, token: &str, hash: Option<&str>) -> Option<bool> {
        let file = token.strip_prefix("{exe}/")?;
        Some(
            self.hashes
                .get(&file.to_ascii_lowercase())?
                .eq_ignore_ascii_case(hash?),
        )
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct WardrobeSetup {
    pub setup: String,
    pub plugin: BTreeMap<String, String>,
    pub installed: BTreeMap<String, String>,
    pub time: Option<String>,
    pub backed_up: BTreeMap<String, serde::de::IgnoredAny>,
}

pub(crate) struct WardrobeRecipe<'a> {
    pub tool: &'a str,
    pub release: Option<&'a str>,
}

impl WardrobeSetup {
    // "ws-setup 10.3 (pack round 21 recipe, 1.0.8)" contains three separate
    // numbers. Only the optional last field identifies a project release.
    pub(crate) fn recipe(&self) -> Option<WardrobeRecipe<'_>> {
        let marker = self.setup.strip_prefix("ws-setup ")?.strip_suffix(')')?;
        let (tool, recipe) = marker.split_once(" (pack round ")?;
        let (major, minor) = tool.split_once('.')?;
        let (round, suffix) = recipe.split_once(" recipe")?;
        if tool.len() > 32
            || [major, minor, round]
                .iter()
                .any(|n| n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()))
        {
            return None;
        }
        let release = if suffix.is_empty() {
            None
        } else {
            let tag = suffix.strip_prefix(", ")?;
            let tag = tag.strip_prefix('v').unwrap_or(tag);
            if tag.len() > 64 {
                return None;
            }
            semver::Version::parse(tag).ok()?;
            Some(tag)
        };
        Some(WardrobeRecipe { tool, release })
    }

    fn main(token: &str) -> bool {
        matches!(
            token,
            "{mods}/wardrobestudio.asi" | "{exe}/plugins/wardrobestudio.asi"
        )
    }

    fn digest(&self, token: &str) -> Option<&String> {
        match token {
            // Recent installers target plugins directly. VISE can also move
            // the old mods copy. All keys here are literals, never disk paths.
            "{exe}/plugins/wardrobestudio.asi" => self
                .plugin
                .get("../plugins/WardrobeStudio.asi")
                .or_else(|| self.plugin.get("WardrobeStudio.asi")),
            "{mods}/wardrobestudio.asi" => self.plugin.get("WardrobeStudio.asi"),
            "{mods}/wardrobestudioarchives.dll" => self.plugin.get("WardrobeStudioArchives.dll"),
            "{mods}/uikit.dll" => self.plugin.get("UiKit.dll"),
            "{exe}/plugins/0-wardrobestudiorow.asi" => self
                .installed
                .get("<mods>/../plugins/0-WardrobeStudioRow.asi"),
            _ => None,
        }
    }
}

/// UiKit can serve other projects too. Only attribute it to Wardrobe when
/// the installation record matches both UiKit and the current main plugin.
pub(super) fn bundle_files(ctx: &Context<'_>, roots: &Roots) -> Vec<BundleFile> {
    let vise = ctx
        .rules
        .frameworks
        .iter()
        .find(|r| r.id == "vise")
        .and_then(|r| r.project.as_ref());
    let wardrobe = ctx
        .rules
        .mods
        .iter()
        .find(|r| r.id == "wardrobe-studio")
        .and_then(|r| r.project.as_ref());
    let setup = json::<WardrobeSetup>(&roots.mods.join("WardrobeStudio-setup-state.json"))
        .unwrap_or_default();
    let recipe = setup.recipe().filter(|_| {
        ctx.files.iter().any(|file| {
            let token = file.token.to_ascii_lowercase();
            WardrobeSetup::main(&token)
                && setup
                    .digest(&token)
                    .zip(file.hash.as_ref())
                    .is_some_and(|(expected, actual)| expected.eq_ignore_ascii_case(actual))
        })
    });
    ctx.files
        .iter()
        .filter_map(|file| {
            let sha256 = file.hash.as_ref()?;
            let token = file.token.to_ascii_lowercase();
            let project = match token.as_str() {
                "{exe}/vise_core.dll"
                | "{exe}/xinput1_4.dll"
                | "{exe}/vicehook.dll"
                | "{exe}/plugins/vise-menu.asi"
                | "{exe}/plugins/vise-luau.asi"
                | "{exe}/plugins/vise-mnk.asi"
                | "{exe}/plugins/vise-vfs.asi"
                | "{exe}/plugins/vise-textures.asi"
                    if ctx.manifest.vise.is_some()
                        && (file.name != "vicehook.dll" || ctx.manifest.bridge)
                        && ctx.manifest.matches(&file.token, Some(sha256)) == Some(true) =>
                {
                    vise?
                }
                "{mods}/uikit.dll" if recipe.is_none() => return None,
                _ if setup.digest(&token)?.eq_ignore_ascii_case(sha256) => wardrobe?,
                _ => return None,
            };
            let main = recipe.as_ref().filter(|_| WardrobeSetup::main(&token));
            Some(BundleFile {
                path: file.token.clone(),
                sha256: sha256.clone(),
                project: project.clone(),
                method: main.map(|_| "bat"),
                installer: main.map(|_| "install.bat"),
                version: main.and_then(|r| r.release.map(str::to_owned)),
            })
        })
        .collect()
}

#[derive(Default)]
pub(crate) struct SessionLog {
    pub lines: Vec<LogLine>,
    pub at: Option<SystemTime>,
    pub build: Option<String>,
    pub bridge: bool,
    pub game_input_missing: bool,
    pub external: bool,
    events: BTreeMap<String, Event>,
    separate: BTreeMap<&'static str, (SystemTime, String, String)>,
}

pub(super) struct Event {
    pub status: &'static str,
    pub version: Option<String>,
    pub text: String,
}

impl SessionLog {
    pub fn read(roots: &Roots) -> Self {
        let mut log = Self::default();
        let path = roots.exe.join("vise.log");
        if let Some((text, time)) = tail(&path) {
            log.at = Some(time);
            // If the opening marker fell outside the bounded tail we cannot
            // confidently associate those lines with a particular launch.
            if let Some(start) = text.rfind("vise_core bootstrap started") {
                for line in text[start..].lines().filter(|l| l.len() <= 4096) {
                    log.observe(line.trim().trim_start_matches("[INFO] "));
                }
            }
        }
        // Standalone loaders may use their own independent sessions. Their
        // messages are viewable but never evidence for the VISE session.
        for source in ["ViceHook.log", "ScriptHookVI.log"] {
            if let Some((text, _)) = tail(&roots.mods.join(source)) {
                for line in text.lines().rev().take(300).filter(|l| l.len() < 2048) {
                    if let Some(file) = plugin_name(line) {
                        let level = if line.to_ascii_lowercase().contains("failed") {
                            "error"
                        } else {
                            "info"
                        };
                        log.lines.push(LogLine {
                            source: source.into(),
                            text: format!("{file} mentioned in {source}"),
                            level: level.into(),
                        });
                    }
                }
            }
        }
        // These independent logs can outlive a VISE session. Keep their
        // version observations separate from the VISE startup and graph.
        for (dir, source, file, marker) in [
            (
                roots.exe.join("plugins"),
                "VanIty.log",
                "vanity.asi",
                "VanIty ",
            ),
            (
                roots.mods.clone(),
                "WardrobeStudioArchives.log",
                "wardrobestudioarchives.dll",
                "WardrobeStudioArchives ",
            ),
            (
                roots.mods.clone(),
                "RealBrands_BySFXenzo.log",
                "realbrands_bysfxenzo.asi",
                "Real Brands by SFXenzo charge (version ",
            ),
            (
                roots.mods.clone(),
                "VarIableWeather.log",
                "variableweather.dll",
                "VarIable Weather Everywhere ",
            ),
            (
                roots.mods.clone(),
                "VicePatch.log",
                "vicepatch.dll",
                "Vice Patch ",
            ),
            (roots.mods.clone(), "x3gps.log", "x3gps.dll", "x3GPS "),
        ] {
            let Some((text, time)) = tail(&dir.join(source)) else {
                continue;
            };
            let observed = text
                .lines()
                .rev()
                .filter(|l| l.len() <= 1024)
                .find_map(|line| {
                    let (prefix, rest) = line.split_once(marker)?;
                    if !prefix
                        .bytes()
                        .all(|c| c.is_ascii_digit() || b" \t[]:.".contains(&c))
                    {
                        return None;
                    }
                    let v = version(rest)?;
                    semver::Version::parse(v.strip_prefix('v').unwrap_or(&v)).ok()?;
                    Some(v)
                });
            if let Some(v) = observed {
                let text = format!("{} reported version {v}", source.trim_end_matches(".log"));
                log.lines.push(LogLine {
                    source: source.into(),
                    text: text.clone(),
                    level: "info".into(),
                });
                log.separate
                    .insert(file, (time, v, format!("{source}: {text}")));
            }
        }
        log
    }

    pub fn separate_version(
        &self,
        name: &str,
        modified: Option<SystemTime>,
    ) -> Option<(&str, &str)> {
        let (at, v, text) = self.separate.get(name)?;
        (modified? <= *at).then_some((v, text))
    }

    pub(super) fn event(&self, name: &str, modified: Option<SystemTime>) -> Option<&Event> {
        if modified? > self.at? {
            return None;
        }
        self.events.get(&name.to_ascii_lowercase())
    }

    fn line(&mut self, text: String, level: &str) {
        if self.lines.len() < 500 {
            self.lines.push(LogLine {
                source: "vise.log".into(),
                text,
                level: level.into(),
            });
        }
    }

    fn record(&mut self, file: &str, status: &'static str, version: Option<String>, text: String) {
        let key = file.to_ascii_lowercase();
        let previous = self.events.get(&key);
        let version = version.or_else(|| previous.and_then(|e| e.version.clone()));
        if previous.is_none_or(|e| e.status != status || e.version != version) {
            self.line(
                text.clone(),
                if status == "failed" { "error" } else { "info" },
            );
            self.events.insert(
                key,
                Event {
                    status,
                    version,
                    text,
                },
            );
        }
    }

    // Return only recognized event fields to the frontend. The rest of the raw
    // line can contain credentials, player identifiers, and absolute paths.
    fn observe(&mut self, line: &str) {
        if let Some(tail) = line.strip_prefix("vise_core bootstrap started; version=") {
            let v = version(tail);
            self.record(
                "vise_core.dll",
                "loaded",
                v.clone(),
                format!("VISE {} started", v.as_deref().unwrap_or("")),
            );
        } else if let Some(tail) = line.strip_prefix("matched target image: build='") {
            self.build = version(tail);
            if let Some(build) = &self.build {
                self.line(format!("Matched game build {build}"), "info");
            }
        } else if line.starts_with("attached ViceHook compatibility bridge") {
            self.bridge = true;
            self.record(
                "ViceHook.dll",
                "loaded",
                None,
                "Attached ViceHook compatibility bridge".into(),
            );
        } else if line.contains("external ViceHook.dll already") {
            self.external = true;
            self.line("An external ViceHook.dll was loaded".into(), "warning");
        } else if line.contains("Stash Bag: GameInput unavailable") {
            self.game_input_missing = true;
            self.line("Stash Bag: GameInput unavailable".into(), "warning");
        } else if line.contains("Stash Bag: GameInput ready") {
            self.game_input_missing = false;
        } else if let Some(name) = plugin_name(line) {
            if line.starts_with("loaded plugin '") {
                self.record(name, "loaded", None, format!("Loaded plugin {name}"));
            } else if line.starts_with("loaded plain ASI '") {
                // A mapped ASI may still fail to initialize through its own entry point.
                self.line(format!("Mapped plain ASI {name}"), "info");
            } else if line.to_ascii_lowercase().contains("failed to load") {
                self.record(name, "failed", None, format!("Failed to load {name}"));
            }
        } else {
            for (prefix, marker, file) in [
                ("[ExtendedShops] ", " loaded", "ExtendedShops.asi"),
                ("VanIty ", "registered", "VanIty.asi"),
                ("[ViceHook] [Kerosene] ", " ready (game ", "Kerosene.asi"),
                (
                    "[ViceHook] WardrobeStudio: Wardrobe Studio ",
                    " ready on game",
                    "WardrobeStudio.asi",
                ),
                ("[ViceHook] UiKit: ", "overlay on", "UiKit.dll"),
                ("[ViceHook] Stash Bag ", "character styles", "StashBag.asi"),
                ("[ViceHook] Gloves ", "ready.", "Gloves.asi"),
                (
                    "[Fishing Reimagined ",
                    "] Loaded |",
                    "fishing_business_v020_inventory.luau",
                ),
                ("fr-keep-launcher ", ": loaded", "fr-keep-launcher.asi"),
                (
                    "DNR: Show Me The Logos ",
                    " loaded",
                    "show-me-the-logos.asi",
                ),
            ] {
                if let Some(tail) = line.strip_prefix(prefix)
                    && tail.contains(marker)
                    && let Some(v) = version(tail)
                    && (file != "UiKit.dll"
                        || semver::Version::parse(v.strip_prefix('v').unwrap_or(&v)).is_ok())
                {
                    self.record(
                        file,
                        "loaded",
                        Some(v.clone()),
                        format!("{file} {v} initialized"),
                    );
                    return;
                }
            }
            for (prefix, file) in [
                ("[ViceHook notify] HUD Meters on", "HudMeters.asi"),
                ("[ViceHook] Persistent Cars: started", "PersistentCars.asi"),
                ("Realistic Diving ready", "realistic_diving.luau"),
                (
                    "ExtendedShops pause icon: loaded",
                    "ExtendedShops_pause_icon.luau",
                ),
                ("auto_tracker: loaded", "auto_tracker.luau"),
                ("discord_rpc: loaded", "discord_rpc.luau"),
            ] {
                if line.starts_with(prefix) {
                    self.record(file, "loaded", None, format!("{file} initialized"));
                    return;
                }
            }
        }
    }
}

// Supporting evidence only. Never use a config value, a path supplied by a
// diagnostic line, or a previous log to identify an installation or its version.
pub(super) fn supporting_files(roots: &Roots, files: &mut [super::File]) {
    for (dir, source, section, name) in [
        (
            &roots.mods,
            "pandamart.ini",
            "[vehicles]",
            "phonemod-v7.dll",
        ),
        (
            &roots.mods,
            "RealBrands_BySFXenzo.ini",
            "[options]",
            "realbrands_bysfxenzo.asi",
        ),
        (
            &roots.mods,
            "VarIableWeather.ini",
            "[weather]",
            "variableweather.dll",
        ),
        (
            &roots.exe.join("plugins"),
            "WardrobeStudio.ini",
            "[Wardrobe]",
            "wardrobestudio.asi",
        ),
    ] {
        let mut candidates = files.iter_mut().filter(|f| f.name == name && f.enabled);
        if let Some(file) = candidates.next()
            && candidates.next().is_none()
            && let Some((text, _)) = tail(&dir.join(source))
            && text
                .lines()
                .any(|line| line.trim().eq_ignore_ascii_case(section))
        {
            file.evidence
                .push(format!("Configuration present: {source}"));
        }
    }
    // A startup without a release number corroborates presence only. Do
    // not turn a test label, an address or a hook ABI into a mod version.
    for (source, marker, name) in [
        (
            "BriansMarina.log",
            "BriansMarina: standalone ",
            "briansmarina.dll",
        ),
        (
            "PersistentCars.log",
            " INFO persistent_cars: persistent cars: loaded ",
            "persistentcars.asi",
        ),
    ] {
        let mut candidates = files.iter_mut().filter(|f| f.name == name && f.enabled);
        if let Some(file) = candidates.next()
            && candidates.next().is_none()
            && let Some((text, at)) = tail(&roots.mods.join(source))
            && file.modified.is_some_and(|t| t <= at)
            && text
                .lines()
                .any(|line| line.len() <= 1024 && line.contains(marker))
        {
            file.evidence.push(format!("Startup reported in {source}."));
        }
    }
    let Some((text, at)) = tail(&roots.mods.join("VicePatch.log")) else {
        return;
    };
    let Some((_, session)) = text.rsplit_once("] Vice Patch ") else {
        return;
    };
    let inventory: BTreeMap<_, _> = session
        .lines()
        .filter_map(|line| {
            let (_, entry) = line.split_once("] diagnostic: mods folder: ")?;
            let (file, size) = entry.strip_suffix(" bytes)")?.rsplit_once(" (")?;
            (file.len() <= 128).then_some((file.to_ascii_lowercase(), size.parse::<u64>().ok()?))
        })
        .take(4096)
        .collect();
    for file in files {
        if let Some(size) = inventory.get(&file.name)
            && file.modified.is_some_and(|t| t <= at)
            && let Some(name) = file.token.strip_prefix("{mods}/")
            && name.eq_ignore_ascii_case(&file.name)
            && let Ok(meta) = fs::symlink_metadata(roots.mods.join(name))
            && meta.is_file()
            && meta.len() == *size
        {
            file.evidence
                .push("VicePatch.log lists this filename and size.".into());
        }
    }
}

fn plugin_name(text: &str) -> Option<&str> {
    text.split(['\'', '"', ' ']).find(|part| {
        part.len() <= 120
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            && (part.to_ascii_lowercase().ends_with(".asi")
                || part.to_ascii_lowercase().ends_with(".luau"))
    })
}

fn tail(path: &Path) -> Option<(String, SystemTime)> {
    if !plain(path, false) {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    file.seek(SeekFrom::Start(meta.len().saturating_sub(LIMIT)))
        .ok()?;
    let mut bytes = Vec::new();
    file.take(LIMIT).read_to_end(&mut bytes).ok()?;
    Some((
        String::from_utf8_lossy(&bytes).into_owned(),
        meta.modified().ok()?,
    ))
}
