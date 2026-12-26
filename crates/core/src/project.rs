//! On-demand project lookup. Only the selected forge's public JSON API is queried.
//! Links are rebuilt from validated repository names, never downloaded or executed.

use reqwest::Url;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::catalog::{GhRelease, pick_asset, pick_package};
use crate::forge::Repo;
use crate::net::{Fetched, Http};
use crate::{Error, Result};

#[derive(Debug, Serialize)]
pub struct ProjectHit {
    pub url: String,
    pub description: String,
}

#[derive(Debug, Serialize)]
pub struct ProjectInfo {
    pub url: String,
    pub version: Option<String>,
    pub release_url: String,
    pub installer_url: Option<String>,
    pub installer_kind: Option<String>,
    pub network: Option<crate::net::NetworkError>,
}

fn get_json<T: DeserializeOwned>(http: &dyn Http, url: &str) -> Result<T> {
    let Fetched::Body { bytes, .. } = http.get(url, &[("Accept", "application/json")], None)?
    else {
        return Err(Error::invalid_response(url));
    };
    serde_json::from_slice(&bytes).map_err(|_| Error::invalid_response(url))
}

#[derive(Deserialize)]
struct SearchPage {
    #[serde(alias = "data")]
    items: Vec<SearchItem>,
}

#[derive(Deserialize)]
struct SearchItem {
    html_url: String,
    description: Option<String>,
    #[serde(default)]
    private: bool,
    #[serde(default)]
    fork: bool,
}

/// Search one host for the text the user submitted. Sort original projects before forks.
pub fn search(http: &dyn Http, host: &str, query: &str) -> Result<Vec<ProjectHit>> {
    let (endpoint, limit) = match host {
        "github.com" => ("https://api.github.com/search/repositories", "per_page"),
        "git.gtahub.st" => ("https://git.gtahub.st/api/v1/repos/search", "limit"),
        _ => return Err(Error::Invalid("unsupported project host".into())),
    };
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 256 || query.contains(char::is_control) {
        return Err(Error::Invalid("invalid project search".into()));
    }
    let url = Url::parse_with_params(endpoint, [("q", query), (limit, "10")])
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let mut page: SearchPage = get_json(http, url.as_str())?;
    page.items.sort_by_key(|item| item.fork);
    Ok(page
        .items
        .into_iter()
        .filter(|item| !item.private)
        .filter_map(|item| {
            let repo = Repo::source_page(&item.html_url)?;
            let url = repo.web();
            if repo.host != host || item.html_url.trim_end_matches('/') != url {
                return None;
            }
            Some(ProjectHit {
                url,
                description: item
                    .description
                    .unwrap_or_default()
                    .chars()
                    .take(300)
                    .collect(),
            })
        })
        .take(10)
        .collect())
}

/// Only accept an explicit installer link in the author's Markdown. Never forward a
/// download, redirect, query string or untrusted host from the notes to the browser.
pub fn installer_link(notes: &str) -> Option<String> {
    notes.split('[').skip(1).find_map(|part| {
        let (label, rest) = part.split_once("](")?;
        if !label
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| {
                word.eq_ignore_ascii_case("installer") || word.eq_ignore_ascii_case("setup")
            })
        {
            return None;
        }
        let url = rest.split_once(')')?.0.trim().trim_end_matches('/');
        let repo = Repo::source_page(url)?;
        let web = repo.web();
        match url.strip_prefix(&web)? {
            "" | "/releases" | "/releases/latest" => Some(format!("{web}/releases")),
            _ => None,
        }
    })
}

/// Read release metadata for a user-selected project without following any asset links.
pub fn releases(http: &dyn Http, url: &str) -> Result<ProjectInfo> {
    let repo =
        Repo::source_page(url).ok_or_else(|| Error::Invalid("unsupported project URL".into()))?;
    let rows: Vec<GhRelease> = get_json(http, &repo.api("/releases?per_page=15"))?;
    summarize(&repo, &rows)
}

/// A user-selected repository shares the same release response as Discover
/// and Frameworks. Expose a failed refresh beside the last usable version.
pub fn cached_info(
    http: &dyn Http,
    dirs: &crate::paths::DataDirs,
    url: &str,
) -> Result<ProjectInfo> {
    let repo =
        Repo::source_page(url).ok_or_else(|| Error::Invalid("unsupported project URL".into()))?;
    let (rows, warning) =
        crate::catalog::cached_releases(http, dirs, &repo, crate::catalog::RefreshMode::Due)?;
    let mut info = summarize(&repo, &rows)?;
    if let Some(e) = warning {
        let Some(network) = e.network_info() else {
            return Err(e);
        };
        info.network = Some(network);
    }
    Ok(info)
}

fn summarize(repo: &Repo, rows: &[GhRelease]) -> Result<ProjectInfo> {
    let mut info = ProjectInfo {
        network: None,
        url: repo.web(),
        version: None,
        release_url: format!("{}/releases", repo.web()),
        installer_url: None,
        installer_kind: None,
    };
    // Homestead published app-v* alongside mod versions before splitting the installer
    // into its own project. An installer-only project still needs its own latest tag.
    let mut published = rows
        .iter()
        .filter(|r| !r.draft && !r.tag_name.trim().is_empty());
    let Some(release) = published
        .clone()
        .find(|r| !r.tag_name.starts_with("app-v"))
        .or_else(|| published.next())
    else {
        return Ok(info);
    };

    info.version = Some(release.tag_name.clone());
    if let Some(link) = release.body.as_deref().and_then(installer_link) {
        info.installer_url = Some(link);
        info.installer_kind = Some("manual".into());
    } else {
        let kind = [
            ("exe", "exe"),
            ("msi", "exe"),
            ("bat", "bat"),
            ("cmd", "bat"),
        ]
        .into_iter()
        .find(|(suffix, _)| {
            release.assets.iter().any(|asset| {
                asset
                    .name
                    .rsplit_once('.')
                    .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case(suffix))
                    && pick_package(std::slice::from_ref(asset), None).is_some()
            })
        })
        .map(|(_, kind)| kind)
        .or_else(|| {
            pick_asset(&release.assets, None)
                .is_none()
                .then_some("manual")
        });
        if let Some(kind) = kind {
            info.installer_url = Some(info.release_url.clone());
            info.installer_kind = Some(kind.into());
        }
    }
    // Encode the whole tag as one path segment. Never use a release's supplied html_url.
    if !matches!(release.tag_name.as_str(), "." | "..") {
        let mut page = Url::parse(&info.release_url).map_err(|e| Error::Invalid(e.to_string()))?;
        page.path_segments_mut()
            .map_err(|_| Error::Invalid("invalid release URL".into()))?
            .push("tag")
            .push(&release.tag_name);
        info.release_url = page.into();
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    struct Fixture(&'static str, Value);

    impl Http for Fixture {
        fn get(&self, url: &str, _: &[(&str, &str)], _: Option<&str>) -> Result<Fetched> {
            assert_eq!(url, self.0);
            Ok(Fetched::Body {
                bytes: self.1.to_string().into_bytes(),
                etag: None,
            })
        }

        fn download(
            &self,
            _: &str,
            _: &[(&str, &str)],
            _: &std::path::Path,
            _: u64,
            _: crate::net::Progress,
        ) -> Result<()> {
            panic!("project lookup must never download an asset")
        }
    }

    fn asset(name: &str) -> Value {
        json!({"name": name, "id": 1, "size": 1, "browser_download_url": "https://invalid.example/file"})
    }

    #[test]
    fn search_encodes_input_and_returns_only_public_repositories_on_the_selected_host() {
        let github = Fixture(
            "https://api.github.com/search/repositories?q=red+%26+blue%23&per_page=10",
            json!({"items":[
                {"html_url":"https://github.com/o/r", "description":null},
                {"html_url":"https://github.com/o/private", "private":true},
                {"html_url":"https://github.com/o/r/issues"},
                {"html_url":"https://github.com/../repos"},
                {"html_url":"https://github.com.evil.example/o/r"},
                {"html_url":"https://git.gtahub.st/o/r"}
            ]}),
        );
        let hits = search(&github, "github.com", " red & blue# ").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://github.com/o/r");
        assert!(hits[0].description.is_empty());

        let hub = Fixture(
            "https://git.gtahub.st/api/v1/repos/search?q=homestead&limit=10",
            json!({"data":[
                {"html_url":"https://git.gtahub.st/fork/homestead", "fork":true},
                {"html_url":"https://git.gtahub.st/seven/homestead", "description":"Homes"}
            ]}),
        );
        let hits = search(&hub, "git.gtahub.st", "homestead").unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].url, "https://git.gtahub.st/seven/homestead");
        assert_eq!(hits[0].description, "Homes");
    }

    #[test]
    fn refuses_invalid_requests_before_network_access() {
        let no_http = Fixture("", Value::Null);
        assert!(search(&no_http, "github.com@evil.example", "mod").is_err());
        assert!(search(&no_http, "github.com", "  ").is_err());
        for url in [
            "file:///C:/local",
            "https://github.com/../private",
            "https://git.gtahub.st.evil.example/o/r",
            "https://git.gtahub.st/o/r/raw/main/index.json",
        ] {
            assert!(releases(&no_http, url).is_err());
        }
    }

    #[test]
    fn mixed_mod_feed_and_separate_installer_keep_their_own_tags() {
        let notes = "The [Windows installer](https://git.gtahub.st/seven/homestead-installer/releases/latest) is a separate download.";
        let exe = json!({"tag_name":"app-v1.1.0", "assets":[asset("Homestead.exe")]});
        let feed = Fixture(
            "https://git.gtahub.st/api/v1/repos/seven/homestead/releases?limit=15",
            json!([
                {"tag_name":"future", "draft":true, "assets":[]},
                exe,
                {"tag_name":"v0.2.0-rc.23","body":notes,"assets":[asset("Homestead.zip")]},
                {"tag_name":"v0.2.0-rc.22","assets":[asset("Homestead.zip")]}
            ]),
        );
        let info = releases(&feed, "https://git.gtahub.st/seven/homestead/releases").unwrap();
        assert_eq!(info.url, "https://git.gtahub.st/seven/homestead");
        assert_eq!(info.version.as_deref(), Some("v0.2.0-rc.23"));
        assert!(info.release_url.ends_with("/releases/tag/v0.2.0-rc.23"));
        let installer = info.installer_url.unwrap();
        assert_eq!(
            installer,
            "https://git.gtahub.st/seven/homestead-installer/releases"
        );
        let feed = Fixture(
            "https://git.gtahub.st/api/v1/repos/seven/homestead-installer/releases?limit=15",
            json!([exe]),
        );
        let info = releases(&feed, &installer).unwrap();
        assert_eq!(info.version.as_deref(), Some("app-v1.1.0"));
        assert_eq!(info.installer_kind.as_deref(), Some("exe"));
        assert_eq!(info.installer_url, Some(installer));
    }

    #[test]
    fn unrelated_notes_and_direct_downloads_are_not_installer_pages() {
        for notes in [
            "[Docs](https://github.com/o/docs)",
            "[Installer](https://github.com@evil.example/o/r/releases)",
            "[Installer](https://github.com/o/r/releases/download/v1/setup.exe)",
            "[Installer](https://github.com/o/r?next=other)",
            "[Setup](file:///C:/setup.bat)",
        ] {
            assert_eq!(installer_link(notes), None);
        }
    }

    #[test]
    fn zip_only_manual_and_empty_releases_do_not_guess_an_installer_project() {
        let api = "https://api.github.com/repos/o/r/releases?per_page=15";
        let repo = "https://github.com/o/r";
        for (name, kind) in [
            ("mod.zip", None),
            ("setup.BAT", Some("bat")),
            ("setup.CMD", Some("bat")),
            ("setup.msi", Some("exe")),
            ("mod.7z", Some("manual")),
        ] {
            let feed = Fixture(api, json!([{"tag_name":"rc/1#2", "assets":[asset(name)]}]));
            let info = releases(&feed, repo).unwrap();
            assert_eq!(info.installer_kind.as_deref(), kind);
            assert_eq!(
                info.installer_url.as_deref(),
                kind.map(|_| "https://github.com/o/r/releases")
            );
            assert_eq!(
                info.release_url,
                "https://github.com/o/r/releases/tag/rc%2F1%232"
            );
        }
        let empty = releases(&Fixture(api, json!([])), repo).unwrap();
        assert!(empty.version.is_none());
        assert!(empty.installer_url.is_none());
        assert_eq!(empty.release_url, "https://github.com/o/r/releases");
    }
}
