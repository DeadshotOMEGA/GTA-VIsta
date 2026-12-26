//! Advisory package evidence, isolated from installation receipts and project links.
use super::*;
use crate::framework_online::guidance::{Guide, parse};
use std::io::Read;

#[derive(Serialize)]
pub struct PackageGuidance {
    pub documents: Vec<(String, Guide)>,
    pub components: Vec<PackageComponent>,
    pub folders: BTreeSet<String>,
    pub incomplete: bool,
}

#[derive(Serialize)]
pub struct PackageComponent {
    file: String,
    digest: String,
    version: Option<&'static str>,
    managed: bool,
}

#[derive(Serialize, Deserialize, Default)]
pub(super) struct Preferences {
    schema: u32,
    packages: BTreeMap<String, String>,
    projects: BTreeMap<String, String>,
}

fn identity(info: &PackageInfo) -> String {
    sha256_bytes(
        format!(
            "{}\n{}\n{}\n{}",
            info.key, info.version, info.url, info.digest
        )
        .as_bytes(),
    )
}

impl Preferences {
    fn path(s: &Session) -> PathBuf {
        s.dirs.home.join("installation-methods.json")
    }
    pub(super) fn load(s: &Session) -> Result<Self> {
        let path = Self::path(s);
        if !path
            .try_exists()
            .ctx(|| "Checking method preferences".to_string())?
        {
            return Ok(Self {
                schema: 1,
                ..Self::default()
            });
        }
        if plain(&path, false)
            && let Ok(bytes) = fs::read(&path)
            && let Ok(saved) = serde_json::from_slice::<Self>(&bytes)
            && saved.schema == 1
        {
            return Ok(saved);
        }
        Err(Error::Invalid(
            "Check installation-methods.json. The existing file was preserved.".into(),
        ))
    }
    pub(super) fn apply(&self, info: &mut PackageInfo) {
        let saved = self.packages.get(&identity(info));
        if let Some(scan) = &mut info.inspection {
            scan.project_default = saved.is_none() && self.projects.contains_key(&info.key);
            scan.override_method = saved.or_else(|| self.projects.get(&info.key)).cloned();
        }
    }
}

const DOCUMENT_LIMIT: u64 = 512 * 1024;
fn document(path: &str) -> bool {
    let lower = path.to_lowercase();
    let Some((name, ext)) = lower
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .rsplit_once('.')
    else {
        return false;
    };
    matches!(ext, "txt" | "md" | "markdown")
        && !lower.split('/').any(|p| {
            matches!(
                p,
                "vendor"
                    | "node_modules"
                    | "sdk"
                    | ".git"
                    | "runtime"
                    | "examples"
                    | "site-packages"
            )
        })
        && name.split(|c: char| !c.is_alphanumeric()).any(|s| {
            matches!(
                s,
                "readme"
                    | "install"
                    | "installation"
                    | "update"
                    | "updating"
                    | "upgrade"
                    | "instructions"
                    | "guide"
                    | "lisezmoi"
                    | "leesmij"
                    | "leesme"
                    | "installatie"
                    | "anleitung"
                    | "liesmich"
                    | "léeme"
                    | "leeme"
            )
        })
}

fn read_document(path: &Path, hash: &str) -> Option<Guide> {
    if !plain(path, false) {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(DOCUMENT_LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > DOCUMENT_LIMIT as usize || bytes.contains(&0) || sha256_bytes(&bytes) != hash {
        return None;
    }
    let text = std::str::from_utf8(&bytes).ok()?;
    Some(parse(text))
}

impl Session {
    pub fn set_package_method(
        &self,
        id: &str,
        digest: &str,
        method: &str,
        future: bool,
    ) -> Result<()> {
        let r = read_receipt(&self.dirs, id)?;
        if r.info.digest != digest
            || r.staged(|root| validate_root(self, root).is_ok()).is_none()
            || !matches!(
                method,
                "auto"
                    | "exe"
                    | "msi"
                    | "batch"
                    | "ps1"
                    | "script"
                    | "manual"
                    | "portable"
                    | "portable_plugins"
            )
        {
            return Err(Error::Invalid(
                "Review the selected staged release again.".into(),
            ));
        }
        let mut prefs = Preferences::load(self)?;
        let key = identity(&r.info);
        if future {
            // A new project default must not change any previously saved asset.
            let previous = prefs
                .projects
                .get(&r.info.key)
                .cloned()
                .unwrap_or_else(|| "auto".into());
            for other in receipts(&self.dirs)
                .iter()
                .filter(|p| p.info.key == r.info.key)
            {
                prefs
                    .packages
                    .entry(identity(&other.info))
                    .or_insert_with(|| previous.clone());
            }
            if method == "auto" {
                prefs.projects.remove(&r.info.key);
            } else {
                prefs.projects.insert(r.info.key.clone(), method.into());
            }
        }
        if future || (method == "auto" && !prefs.projects.contains_key(&r.info.key)) {
            prefs.packages.remove(&key);
        } else {
            prefs.packages.insert(key, method.into());
        }
        write_json_atomic(&Preferences::path(self), &prefs)
    }

    pub fn package_guidance(&self, id: &str) -> Result<PackageGuidance> {
        let r = read_receipt(&self.dirs, id)?;
        let root = r
            .staged(|p| validate_root(self, p).is_ok())
            .ok_or_else(|| Error::Invalid("Stage this release again.".into()))?;
        let mut result = PackageGuidance {
            documents: vec![],
            components: vec![],
            folders: BTreeSet::new(),
            incomplete: false,
        };
        let mut remaining = 4 * DOCUMENT_LIMIT;
        let mut docs: Vec<_> = r.entries.iter().filter(|e| document(&e.path)).collect();
        docs.sort_by_key(|e| (e.path.matches('/').count(), e.path.to_lowercase()));
        for e in docs {
            if e.size > remaining || e.size > DOCUMENT_LIMIT || result.documents.len() >= 32 {
                result.incomplete = true;
                continue;
            }
            remaining -= e.size;
            if let Some(hash) = r.tree.get(&e.path)
                && let Some(guide) = read_document(&root.join(&e.path), hash)
            {
                if !guide.parts.is_empty() || guide.warning.is_some() {
                    result.documents.push((e.path.clone(), guide))
                }
            } else {
                result.incomplete = true
            }
        }
        let mut verified = BTreeSet::new();
        let mut payload_budget = 256 * 1024 * 1024u64;
        let wardrobe = r.info.project.as_deref().is_some_and(|p| {
            p.trim_end_matches('/')
                .eq_ignore_ascii_case("https://github.com/SirReborn/wardrobe-studio")
        });
        for e in &r.entries {
            if let Some((folder, _)) = e.path.split_once('/')
                && result.folders.len() < 64
            {
                result.folders.insert(folder.to_owned());
            }
            let base = e.path.rsplit('/').next().unwrap_or_default().to_lowercase();
            let recipe = wardrobe
                && matches!(
                    base.as_str(),
                    "install.bat" | "easy.py" | "wardrobestudio.asi"
                );
            let Some(hash) = r.tree.get(&e.path) else {
                continue;
            };
            if !recipe && !r.payloads.contains_key(&e.path) {
                continue;
            }
            if result.components.len() >= 256
                || e.size > 64 * 1024 * 1024
                || e.size > payload_budget
            {
                result.incomplete = true;
                continue;
            }
            payload_budget -= e.size;
            if !plain(&root.join(&e.path), false)
                || sha256_file(&root.join(&e.path)).ok().as_ref() != Some(hash)
            {
                result.incomplete = true;
                continue;
            }
            if recipe {
                verified.insert(e.path.to_ascii_lowercase());
            }
            if r.payloads.contains_key(&e.path) {
                let version = if base == "uikit.dll" {
                    crate::frameworks::staged_uikit(hash)
                } else {
                    None
                };
                result.components.push(PackageComponent {
                    file: e.path.clone(),
                    digest: hash.clone(),
                    version,
                    managed: false,
                });
            }
        }
        // A reviewed Wardrobe layout requires an intact setup entry point,
        // the associated script, the main plugin and an independently identified DLL.
        for c in &mut result.components {
            c.managed = wardrobe
                && !result.incomplete
                && c.version.is_some()
                && wardrobe_layout(&verified, &c.file);
        }
        Ok(result)
    }
}

fn wardrobe_layout(files: &BTreeSet<String>, dll: &str) -> bool {
    let lower = dll.to_ascii_lowercase();
    files
        .iter()
        .filter_map(|p| p.strip_suffix("install.bat"))
        .any(|root| {
            (root.is_empty() || root.ends_with('/'))
                && files.contains(&format!("{root}setup/easy.py"))
                && lower == format!("{root}mods/uikit.dll")
                && ["mods", "plugins"]
                    .iter()
                    .any(|dir| files.contains(&format!("{root}{dir}/wardrobestudio.asi")))
        })
}

#[test]
fn supplier_requires_a_common_package_root() {
    let mut files = BTreeSet::from([
        "zip/install.bat".into(),
        "zip/setup/easy.py".into(),
        "zip/mods/wardrobestudio.asi".into(),
    ]);
    assert!(wardrobe_layout(&files, "zip/mods/UiKit.dll"));
    assert!(!wardrobe_layout(&files, "backup/mods/UiKit.dll"));
    files.remove("zip/setup/easy.py");
    assert!(!wardrobe_layout(&files, "zip/mods/UiKit.dll"));
}
