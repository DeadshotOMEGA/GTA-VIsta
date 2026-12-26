//! Where a mod's project lives: GitHub, or a Gitea/Forgejo host the registry trusts.
//!
//! The registry only lists mods from these hosts, and the app only opens links and shows
//! pictures from them. A new host is added here, in the app's content policy and on the website.

/// Gitea/Forgejo hosts with mods of their own (not only copies of GitHub repositories).
pub const GITEA_HOSTS: &[&str] = &["git.gtahub.st"];

/// Web addresses the app may open and show pictures from, for every trusted host.
pub const WEB_PREFIXES: &[&str] = &[
    "https://github.com/",
    "https://raw.githubusercontent.com/",
    "https://user-images.githubusercontent.com/",
    "https://git.gtahub.st/",
];

/// A project on a trusted host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repo {
    /// `github.com` or one of [`GITEA_HOSTS`].
    pub host: String,
    pub owner: String,
    pub name: String,
}

impl Repo {
    /// Recognise project and release pages pasted into Add Source. A raw catalog URL on
    /// the same host must still go through index parsing and signature verification.
    pub fn source_page(url: &str) -> Option<Self> {
        let path = url.trim().split(['?', '#']).next()?.trim_end_matches('/');
        if path.to_ascii_lowercase().ends_with(".json") {
            return None;
        }
        let project = Self::parse(path)?;
        if [project.owner.as_str(), project.name.as_str()]
            .into_iter()
            .any(|part| {
                matches!(part, "." | "..")
                    || !part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
            })
        {
            return None;
        }
        let suffix = path.strip_prefix("https://")?.split('/').nth(3);
        if !project.is_github() && !matches!(suffix, None | Some("releases")) {
            return None;
        }
        Some(project)
    }

    /// `https://<host>/<owner>/<repo>` (anything after the repo is ignored), or `None` for
    /// other hosts.
    pub fn parse(url: &str) -> Option<Repo> {
        let rest = url.trim().strip_prefix("https://")?;
        let (host, rest) = rest.split_once('/')?;
        let host = host.to_ascii_lowercase();
        if host != "github.com" && !GITEA_HOSTS.contains(&host.as_str()) {
            return None;
        }
        let mut it = rest.split('/');
        let owner = it.next()?.to_string();
        let name = it.next()?.trim_end_matches(".git").to_string();
        (!owner.is_empty() && !name.is_empty()).then_some(Repo { host, owner, name })
    }

    pub fn is_github(&self) -> bool {
        self.host == "github.com"
    }

    /// Short form for messages: `owner/repo` on GitHub, `host/owner/repo` elsewhere.
    pub fn label(&self) -> String {
        if self.is_github() {
            format!("{}/{}", self.owner, self.name)
        } else {
            format!("{}/{}/{}", self.host, self.owner, self.name)
        }
    }

    /// The project page.
    pub fn web(&self) -> String {
        format!("https://{}/{}/{}", self.host, self.owner, self.name)
    }

    /// Where its release files are downloaded from (the same form on GitHub and Gitea).
    pub fn release_downloads(&self) -> String {
        format!("{}/releases/download/", self.web())
    }

    /// The repository's API address plus `path` (`""`, `/releases?per_page=30`,
    /// `/releases/tags/v1`, `/git/trees/main?recursive=1`). Gitea's spelling of the GitHub query
    /// parameters is filled in.
    pub fn api(&self, path: &str) -> String {
        if self.is_github() {
            format!(
                "https://api.github.com/repos/{}/{}{path}",
                self.owner, self.name
            )
        } else {
            let path = path
                .replace("per_page=", "limit=")
                .replace("recursive=1", "recursive=true");
            format!(
                "https://{}/api/v1/repos/{}/{}{path}",
                self.host, self.owner, self.name
            )
        }
    }

    /// The API address that answers with the README's text, and the Accept header it needs.
    pub fn readme_api(&self) -> (String, &'static str) {
        if self.is_github() {
            (self.api("/readme"), "application/vnd.github.raw")
        } else {
            (self.api("/raw/README.md"), "text/plain")
        }
    }

    /// A file of the repository as it is on `branch`.
    pub fn raw(&self, branch: &str, path: &str) -> String {
        let path = path.trim_start_matches("./").trim_start_matches('/');
        if self.is_github() {
            format!(
                "https://raw.githubusercontent.com/{}/{}/{branch}/{path}",
                self.owner, self.name
            )
        } else {
            format!("{}/raw/branch/{branch}/{path}", self.web())
        }
    }

    /// Turns a link to a file's page into a link to the file itself.
    pub fn to_raw(&self, url: &str) -> String {
        if self.is_github() {
            url.replace(
                &format!("https://github.com/{}/{}/blob/", self.owner, self.name),
                &format!(
                    "https://raw.githubusercontent.com/{}/{}/",
                    self.owner, self.name
                ),
            )
            .replace("?raw=true", "")
        } else {
            url.replace(
                &format!("{}/src/", self.web()),
                &format!("{}/raw/", self.web()),
            )
        }
    }
}

/// True for an address the app may open or load a picture from.
pub fn trusted_web(url: &str) -> bool {
    WEB_PREFIXES.iter().any(|p| url.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_and_gitea() {
        let g = Repo::parse("https://github.com/ACDevkit/Kerosene/").unwrap();
        assert!(g.is_github());
        assert_eq!(g.label(), "ACDevkit/Kerosene");
        assert_eq!(
            g.api("/releases?per_page=5"),
            "https://api.github.com/repos/ACDevkit/Kerosene/releases?per_page=5"
        );
        let h = Repo::parse("https://git.gtahub.st/seven/homestead").unwrap();
        assert!(!h.is_github());
        assert_eq!(h.web(), "https://git.gtahub.st/seven/homestead");
        assert_eq!(
            h.api("/releases?per_page=5"),
            "https://git.gtahub.st/api/v1/repos/seven/homestead/releases?limit=5"
        );
        assert_eq!(
            h.raw("main", "./assets/a.png"),
            "https://git.gtahub.st/seven/homestead/raw/branch/main/assets/a.png"
        );
        assert_eq!(
            h.to_raw("https://git.gtahub.st/seven/homestead/src/branch/main/a.png"),
            "https://git.gtahub.st/seven/homestead/raw/branch/main/a.png"
        );
        assert!(Repo::parse("https://gitlab.com/a/b").is_none());
        assert!(Repo::parse("https://git.gtahub.st/seven").is_none());
        assert!(Repo::parse("http://github.com/a/b").is_none());
    }

    #[test]
    fn trusted_web_links() {
        assert!(trusted_web("https://git.gtahub.st/seven/homestead"));
        assert!(trusted_web(
            "https://raw.githubusercontent.com/a/b/main/x.png"
        ));
        assert!(!trusted_web("https://git.gtahub.st.evil.com/x"));
        assert!(!trusted_web("https://example.com/"));
    }
}
