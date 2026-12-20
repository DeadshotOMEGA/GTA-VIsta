//! Path tokens (`{exe}`, `{mods}`, `{root}`, `{localappdata}`) and GTA VIsta's own data folders.

use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};

/// GTA VIsta's data folder: `%LOCALAPPDATA%\GTAVista`, or `GTAVISTA_HOME` when set (tests, portable use).
pub fn data_home() -> PathBuf {
    if let Some(h) = std::env::var_os("GTAVISTA_HOME") {
        return PathBuf::from(h);
    }
    local_app_data().join(crate::APP_ID)
}

/// `%LOCALAPPDATA%`, or `GTAVISTA_LOCALAPPDATA` when set so tests never touch the real one.
pub fn local_app_data() -> PathBuf {
    std::env::var_os("GTAVISTA_LOCALAPPDATA")
        .or_else(|| std::env::var_os("LOCALAPPDATA"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The folders inside GTA VIsta's data home.
#[derive(Debug, Clone)]
pub struct DataDirs {
    pub home: PathBuf,
}

impl DataDirs {
    pub fn new(home: impl Into<PathBuf>) -> Self {
        Self { home: home.into() }
    }
    pub fn library(&self) -> PathBuf {
        self.home.join("library")
    }
    pub fn state(&self) -> PathBuf {
        self.home.join("state")
    }
    pub fn backups(&self) -> PathBuf {
        self.home.join("backups")
    }
    pub fn trash(&self) -> PathBuf {
        self.home.join("trash")
    }
    pub fn cache(&self) -> PathBuf {
        self.home.join("cache")
    }
    pub fn logs(&self) -> PathBuf {
        self.home.join("logs")
    }
    pub fn downloads(&self) -> PathBuf {
        self.home.join("downloads")
    }
    pub fn config_file(&self) -> PathBuf {
        self.home.join("config.json")
    }
}

/// The resolved roots of one build install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roots {
    /// Folder that holds the build's exe.
    pub exe: PathBuf,
    /// The build's root (the exe folder, or its parent when the exe lives in `bin\`).
    pub root: PathBuf,
    /// Where GTA VIsta puts mods: the build's first mods folder.
    pub mods: PathBuf,
}

/// Expands `{exe}`, `{root}` and `{localappdata}` in a build template such as `{exe}/mods`.
pub fn expand_build_template(template: &str, exe_dir: &Path, root: &Path) -> PathBuf {
    let s = template
        .replace("{exe}", &exe_dir.to_string_lossy())
        .replace("{root}", &root.to_string_lossy())
        .replace("{localappdata}", &local_app_data().to_string_lossy());
    normalize(Path::new(&s))
}

/// Lexically normalises a path (`a/./b/../c` → `a/c`) without touching the disk.
pub fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// A path relative to one of the two install roots, as written in install rules and stored in state:
/// `{exe}/xinput1_4.dll`, `{mods}/Kerosene/settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenPath {
    pub root: RootToken,
    /// Forward-slash relative path; empty means the root itself.
    pub rel: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RootToken {
    Exe,
    Mods,
}

impl TokenPath {
    /// Parses and checks a token path. Rejects `..`, absolute paths, drive letters, empty segments and
    /// anything that does not start with `{exe}` or `{mods}`.
    pub fn parse(s: &str) -> Result<Self> {
        let s = s.replace('\\', "/");
        let (root, rest) = if let Some(r) = s.strip_prefix("{exe}") {
            (RootToken::Exe, r)
        } else if let Some(r) = s.strip_prefix("{mods}") {
            (RootToken::Mods, r)
        } else {
            return Err(Error::Invalid(format!(
                "'{s}' must start with {{exe}} or {{mods}}"
            )));
        };
        if !rest.is_empty() && !rest.starts_with('/') {
            return Err(Error::Invalid(format!(
                "'{s}': expected '/' after the token"
            )));
        }
        let rel = rest.strip_prefix('/').unwrap_or(rest);
        let trailing = rel.ends_with('/');
        let rel = rel.trim_end_matches('/');
        check_relative(rel).map_err(|why| Error::Invalid(format!("'{s}': {why}")))?;
        let mut rel = rel.to_string();
        if trailing && !rel.is_empty() {
            rel.push('/');
        }
        Ok(Self { root, rel })
    }

    pub fn is_dir(&self) -> bool {
        self.rel.is_empty() || self.rel.ends_with('/')
    }

    /// Joins a relative path (already checked) onto this one.
    pub fn join(&self, rel: &str) -> TokenPath {
        let base = self.rel.trim_end_matches('/');
        let rel = if base.is_empty() {
            rel.to_string()
        } else {
            format!("{base}/{rel}")
        };
        TokenPath {
            root: self.root,
            rel,
        }
    }

    pub fn resolve(&self, roots: &Roots) -> PathBuf {
        let base = match self.root {
            RootToken::Exe => &roots.exe,
            RootToken::Mods => &roots.mods,
        };
        let mut p = base.clone();
        for seg in self.rel.split('/').filter(|s| !s.is_empty()) {
            p.push(seg);
        }
        p
    }

    pub fn file_name(&self) -> &str {
        self.rel
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or("")
    }
}

impl std::fmt::Display for TokenPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let t = match self.root {
            RootToken::Exe => "{exe}",
            RootToken::Mods => "{mods}",
        };
        if self.rel.is_empty() {
            write!(f, "{t}")
        } else {
            write!(f, "{t}/{}", self.rel)
        }
    }
}

impl serde::Serialize for TokenPath {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> serde::Deserialize<'de> for TokenPath {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        TokenPath::parse(&s).map_err(serde::de::Error::custom)
    }
}

/// Checks a forward-slash relative path from a zip or a rule: no `..`, no root, no drive, no empty or
/// reserved segments.
pub fn check_relative(rel: &str) -> std::result::Result<(), String> {
    if rel.contains('\\') {
        return Err("backslashes are not allowed".into());
    }
    if rel.starts_with('/') {
        return Err("absolute paths are not allowed".into());
    }
    if rel.contains(':') {
        return Err("drive letters and ':' are not allowed".into());
    }
    for seg in rel.split('/') {
        if rel.is_empty() {
            break;
        }
        match seg {
            "" => return Err("empty path segment".into()),
            "." | ".." => return Err("'.' and '..' are not allowed".into()),
            _ => {}
        }
        if seg.ends_with('.') || seg.ends_with(' ') {
            return Err(format!("segment '{seg}' ends with a dot or space"));
        }
        let stem = seg.split('.').next().unwrap_or("").to_ascii_uppercase();
        const RESERVED: [&str; 22] = [
            "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
            "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
        ];
        if RESERVED.contains(&stem.as_str()) {
            return Err(format!("'{seg}' is a reserved Windows name"));
        }
        if seg.chars().any(|c| c.is_control() || "<>\"|?*".contains(c)) {
            return Err(format!(
                "'{seg}' contains characters Windows does not allow"
            ));
        }
    }
    Ok(())
}

/// Replaces the user's profile folder with `%USERPROFILE%` so shared logs do not contain their name.
pub fn redact(text: &str) -> String {
    let mut out = text.to_string();
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let p = profile.to_string_lossy().to_string();
        if !p.is_empty() {
            out = replace_case_insensitive(&out, &p, "%USERPROFILE%");
            out = replace_case_insensitive(&out, &p.replace('\\', "/"), "%USERPROFILE%");
            out = replace_case_insensitive(&out, &p.replace('\\', "\\\\"), "%USERPROFILE%");
        }
    }
    out
}

fn replace_case_insensitive(haystack: &str, needle: &str, with: &str) -> String {
    let lower_h = haystack.to_lowercase();
    let lower_n = needle.to_lowercase();
    if lower_n.is_empty() || lower_h.len() != haystack.len() {
        return haystack.replace(needle, with);
    }
    let mut out = String::with_capacity(haystack.len());
    let mut i = 0;
    while let Some(pos) = lower_h[i..].find(&lower_n) {
        out.push_str(&haystack[i..i + pos]);
        out.push_str(with);
        i += pos + needle.len();
    }
    out.push_str(&haystack[i..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_tokens() {
        let t = TokenPath::parse("{exe}/xinput1_4.dll").unwrap();
        assert_eq!(t.root, RootToken::Exe);
        assert_eq!(t.rel, "xinput1_4.dll");
        assert!(TokenPath::parse("{mods}/").unwrap().is_dir());
        assert!(TokenPath::parse("{mods}").unwrap().is_dir());
        assert_eq!(
            TokenPath::parse("{mods}/Kerosene/").unwrap().rel,
            "Kerosene/"
        );
    }

    #[test]
    fn rejects_escapes() {
        for bad in [
            "{exe}/../game.exe",
            "{exe}/a/../../x",
            "C:/Windows/x.dll",
            "{mods}/C:/x",
            "/abs",
            "{game}/x",
            "{exe}x",
            "{mods}/con.txt",
            "{mods}//x",
            "{mods}/a/./b",
        ] {
            assert!(TokenPath::parse(bad).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn round_trips() {
        for s in ["{exe}/a.dll", "{mods}/K/settings.json", "{mods}"] {
            assert_eq!(TokenPath::parse(s).unwrap().to_string(), s);
        }
    }

    #[test]
    fn redacts_profile() {
        let Some(p) = std::env::var_os("USERPROFILE") else {
            return;
        };
        let p = p.to_string_lossy().to_string();
        let s = format!("{p}\\AppData\\x and {}", p.to_uppercase());
        let r = redact(&s);
        assert!(!r.to_lowercase().contains(&p.to_lowercase()), "{r}");
    }
}
