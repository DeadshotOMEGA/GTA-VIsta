//! Player-selected project associations. A fallback is a download location for the
//! same mod. An installer has a separate release stream and is only a link.
use crate::{Error, Result, config::AppConfig, forge::Repo, session::Session};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RepositoryLinks {
    pub primary_url: String,
    pub fallback_url: Option<String>,
    pub installer_url: Option<String>,
}

fn project(url: &str) -> Result<String> {
    let invalid =
        || Error::Invalid("Choose a GitHub or GTA Hub repository or releases page.".into());
    let url = url.trim().trim_end_matches('/');
    let repo = Repo::source_page(url).ok_or_else(invalid)?;
    let suffix: Vec<_> = url.split('/').skip(5).collect();
    let allowed = match suffix.as_slice() {
        [] | ["releases"] | ["releases", "latest"] => true,
        ["releases", "tag", tag] => {
            !matches!(*tag, "" | "." | "..") && !tag.contains(char::is_whitespace)
        }
        _ => false,
    };
    if !allowed
        || url.contains(['?', '#', '\\'])
        || repo.name.to_ascii_lowercase().ends_with(".json")
    {
        return Err(invalid());
    }
    Ok(repo.web())
}

impl RepositoryLinks {
    // The author lists the mod mirror and separate installer in homestead-installer/src/feed.rs.
    fn homestead() -> Self {
        Self {
            primary_url: "https://git.gtahub.st/seven/homestead".into(),
            fallback_url: Some("https://github.com/svnvs/homestead".into()),
            installer_url: Some("https://git.gtahub.st/seven/homestead-installer/releases".into()),
        }
    }

    fn normalized(&self) -> Result<Self> {
        let primary_url = project(&self.primary_url)?;
        let fallback_url = self.fallback_url.as_deref().map(project).transpose()?;
        let installer = self.installer_url.as_deref().map(project).transpose()?;
        if let Some(url) = &fallback_url
            && (url.eq_ignore_ascii_case(&primary_url)
                || installer
                    .as_ref()
                    .is_some_and(|i| i.eq_ignore_ascii_case(url)))
        {
            return Err(Error::Invalid(
                "The fallback must be different from the primary and the installer.".into(),
            ));
        }
        Ok(Self {
            primary_url,
            fallback_url,
            installer_url: installer.map(|url| format!("{url}/releases")),
        })
    }

    fn includes(&self, project: &str) -> bool {
        self.primary_url.eq_ignore_ascii_case(project)
            || self
                .fallback_url
                .as_ref()
                .is_some_and(|url| url.eq_ignore_ascii_case(project))
    }

    pub(crate) fn primary_for<'a>(links: &'a [Self], url: &'a str) -> &'a str {
        links
            .iter()
            .find(|l| l.includes(url))
            .map_or(url, |l| l.primary_url.as_str())
    }

    pub(crate) fn alternate(&self, repo: &Repo) -> Option<Repo> {
        if !repo.web().eq_ignore_ascii_case(&self.primary_url) {
            return None;
        }
        Repo::source_page(self.fallback_url.as_deref()?)
    }
}

impl AppConfig {
    pub fn repositories(&self) -> Vec<RepositoryLinks> {
        let mut links: Vec<_> = self
            .repository_links
            .iter()
            .filter_map(|l| l.normalized().ok())
            .collect();
        let default = RepositoryLinks::homestead();
        if !links
            .iter()
            .any(|l| l.primary_url.eq_ignore_ascii_case(&default.primary_url))
        {
            links.push(default);
        }
        links
    }

    pub(crate) fn repositories_for(&self, root: &str) -> Option<RepositoryLinks> {
        self.repositories().into_iter().find(|l| l.includes(root))
    }

    fn update_repositories(&mut self, links: RepositoryLinks) -> Result<()> {
        let links = links.normalized()?;
        if self.repositories().iter().any(|other| {
            !other.primary_url.eq_ignore_ascii_case(&links.primary_url)
                && (other.includes(&links.primary_url)
                    || links
                        .fallback_url
                        .as_ref()
                        .is_some_and(|url| other.includes(url)))
        }) {
            return Err(Error::Conflict(
                "That repository is already linked to another mod.".into(),
            ));
        }
        self.repository_links
            .retain(|l| !l.primary_url.eq_ignore_ascii_case(&links.primary_url));
        // Keep an explicit empty override so clearing a built-in association survives restart.
        self.repository_links.push(links);
        Ok(())
    }
}

impl Session {
    pub fn set_repositories(&mut self, links: RepositoryLinks) -> Result<()> {
        let mut config = self.config.clone();
        config.update_repositories(links)?;
        config.save(&self.dirs.config_file())?;
        self.config = config;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_local_and_clearable() {
        let mut c: AppConfig = serde_json::from_str(r#"{"schema":1}"#).unwrap();
        let mut h = RepositoryLinks::homestead();
        assert_eq!(c.repositories_for(&h.primary_url), Some(h.clone()));
        assert!(c.sources.is_empty());
        h.primary_url.push_str("/releases/tag/v1");
        h.fallback_url = None;
        h.installer_url = None;
        c.update_repositories(h).unwrap();
        let restored: AppConfig = serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
        let links = restored.repositories();
        assert_eq!(links.len(), 1);
        assert_eq!(
            links[0].primary_url,
            RepositoryLinks::homestead().primary_url
        );
        assert_eq!(links[0].fallback_url, None);
        assert_eq!(links[0].installer_url, None);
    }

    #[test]
    fn only_explicit_distinct_project_links() {
        let mut config = AppConfig::default();
        let mut links = RepositoryLinks::homestead();
        for invalid in [
            "https://x.com/a/b",
            "https://github.com/us/mod/blob/main",
            "https://git.gtahub.st/a/b/releases/download/v1/file",
            "https://github.com/a/b?x",
            "https://github.com/a/..",
            "https://git.gtahub.st/Seven/Homestead",
            "https://git.gtahub.st/seven/homestead-installer",
        ] {
            links.fallback_url = Some(invalid.into());
            assert!(config.update_repositories(links.clone()).is_err());
        }
        links.primary_url = "https://github.com/others/user-mod".into();
        links.fallback_url = RepositoryLinks::homestead().fallback_url;
        assert!(config.update_repositories(links).is_err());
        assert_eq!(config.repositories(), [RepositoryLinks::homestead()]);
    }
}
