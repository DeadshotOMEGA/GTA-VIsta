//! Secondary metadata. Only canonical project identifiers cross into source configuration.
use crate::{
    Error, Result,
    config::{AppConfig, write_json_atomic},
    crypto::sha256_bytes,
    forge::Repo,
    paths::DataDirs,
    repositories::RepositoryLinks,
    session::Session,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use reqwest::{blocking::Client, header, redirect::Policy};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, fs, io::Read, sync::Mutex, time::Duration};

static FEEDS: Mutex<()> = Mutex::new(());
const ROOT: &str = "https://portwatch-vi.xyz/mods/#";
const MAX: u64 = 4 * 1024 * 1024;
fn invalid() -> Error {
    Error::Invalid("PortWatch listing unavailable, ambiguous or unsupported. Check the repository and listing link.".into())
}
pub fn fragment(url: &str) -> Option<&str> {
    url.trim()
        .strip_prefix(ROOT)
        .or_else(|| url.trim().strip_prefix("https://portwatch-vi.xyz/mods#"))
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 120
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        })
}
fn image_url(u: &str) -> bool {
    u.len() <= 1000
        && [
            "https://raw.githubusercontent.com/",
            "https://avatars.githubusercontent.com/",
            "https://i.imgur.com/",
            "https://user-images.githubusercontent.com/",
        ]
        .iter()
        .any(|h| u.starts_with(h))
        && !u.contains(['\\', '#', ' '])
        && u.bytes().all(|b| b.is_ascii_graphic())
}
fn text(v: &Value, key: &str, n: usize) -> String {
    v[key]
        .as_str()
        .unwrap_or("")
        .trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(n)
        .collect()
}
fn client() -> Result<Client> {
    Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(10))
        .user_agent("GTA-VIsta/preview.22")
        .build()
        .map_err(|_| invalid())
}
#[derive(Default, Deserialize, Serialize)]
struct Feed {
    rows: Vec<Value>,
    etag: Option<String>,
    until: i64,
    updated: i64,
    stale: bool,
}
fn expiry(h: &header::HeaderMap, now: i64) -> i64 {
    let get = |k: &str| h.get(k).and_then(|x| x.to_str().ok());
    let delay = get("cache-control")
        .and_then(|v| {
            v.split(',')
                .find_map(|v| v.trim().strip_prefix("max-age=")?.parse::<i64>().ok())
        })
        .unwrap_or(7200);
    let retry = get("retry-after")
        .and_then(|v| {
            v.parse::<i64>().ok().or_else(|| {
                chrono::DateTime::parse_from_rfc2822(v)
                    .ok()
                    .map(|t| t.timestamp() - now)
            })
        })
        .unwrap_or(0);
    now.saturating_add(delay.max(retry).max(60))
}
fn download(f: &mut Feed, url: &str, now: i64) -> Result<()> {
    let mut req = client()?.get(url);
    if let Some(tag) = &f.etag {
        req = req.header(header::IF_NONE_MATCH, tag)
    }
    let res = req.send().map_err(|_| invalid())?;
    let headers = res.headers().clone();
    f.until = expiry(&headers, now);
    if res.status() == 304 && !f.rows.is_empty() {
        return Ok(());
    }
    if res.status() != 200 {
        return Err(invalid());
    }
    let mut buf = Vec::new();
    res.take(MAX + 1)
        .read_to_end(&mut buf)
        .map_err(|_| invalid())?;
    if buf.len() as u64 > MAX {
        return Err(invalid());
    }
    let value: Value = serde_json::from_slice(&buf).map_err(|_| invalid())?;
    let rows = value["mods"]
        .as_array()
        .filter(|r| !r.is_empty() && r.len() <= 5000 && r.iter().all(|v| v["id"].is_string()))
        .ok_or_else(invalid)?;
    f.rows = rows.clone();
    f.etag = headers
        .get("etag")
        .and_then(|s| s.to_str().ok())
        .map(String::from);
    Ok(())
}
fn feed(d: &DataDirs, name: &str, url: &str, refresh: bool) -> Feed {
    let path = d.cache().join(format!("portwatch-{name}.json"));
    let mut f: Feed = fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let now = chrono::Utc::now().timestamp();
    if refresh && now >= f.until {
        f.until = now + 300;
        f.stale = download(&mut f, url, now).is_err();
        if !f.stale {
            f.updated = now;
        }
        let _ = write_json_atomic(&path, &f);
    }
    f.stale |= now >= f.until || f.rows.is_empty();
    f
}
#[derive(Debug, Serialize)]
pub struct Listing {
    pub id: String,
    pub url: String,
    pub project: String,
    pub repository: String,
    pub existing: bool,
    name: String,
    author: String,
    summary: String,
    body: String,
    instructions: String,
    release: String,
    verified: bool,
    likes: Option<u64>,
    reports: Vec<(String, u64, u64)>,
    banner: String,
    icon: String,
    gallery: Vec<String>,
    stale: bool,
    updated: i64,
}
fn canonical(c: &AppConfig, repo: &str) -> String {
    RepositoryLinks::primary_for(&c.repositories(), repo).to_owned()
}
fn listing(c: &AppConfig, id: &str, a: &Feed, b: &Feed) -> Result<Listing> {
    let one = |f: &Feed| -> Result<Value> {
        let mut it = f.rows.iter().filter(|m| m["id"] == id);
        let first = it.next().cloned().unwrap_or(Value::Null);
        if it.next().is_some() {
            return Err(invalid());
        }
        Ok(first)
    };
    let snap = one(a)?;
    let lab = one(b)?;
    let mut repo = None::<String>;
    for row in [&snap, &lab].into_iter().filter(|m| !m.is_null()) {
        let slug = row["repo"].as_str().ok_or_else(invalid)?;
        let host = match row["forge"].as_str().unwrap_or("github") {
            "github" => "github.com",
            "gitea" | "gtahub"
                if row["repoUrl"]
                    .as_str()
                    .is_some_and(|v| v.starts_with("https://git.gtahub.st/")) =>
            {
                "git.gtahub.st"
            }
            _ => return Err(invalid()),
        };
        let url = format!("https://{host}/{slug}");
        if slug.split('/').count() != 2
            || Repo::source_page(&url).is_none_or(|r| r.web() != url)
            || row["repoUrl"]
                .as_str()
                .is_some_and(|v| !v.trim_end_matches('/').eq_ignore_ascii_case(&url))
            || repo.as_ref().is_some_and(|u| !u.eq_ignore_ascii_case(&url))
        {
            return Err(invalid());
        }
        repo = Some(url);
    }
    if lab["status"].as_str().is_some_and(|s| s != "listed") {
        return Err(invalid());
    }
    let repository = repo.ok_or_else(invalid)?;
    let canonical_repo = canonical(c, &repository);
    let mut matching = c
        .sources
        .iter()
        .filter_map(|s| s.repository())
        .map(|r| r.web())
        .filter(|u| canonical(c, u).eq_ignore_ascii_case(&canonical_repo));
    let existing = matching.next().is_some();
    if matching.next().is_some() {
        return Err(invalid());
    }
    let gh = &snap["gh"];
    let pick = |items: Vec<String>| {
        items
            .into_iter()
            .find(|v| !v.is_empty())
            .unwrap_or_default()
    };
    let body = text(&lab, "body", 16000);
    let instructions = body
        .lines()
        .skip_while(|line| {
            !line.trim_start().starts_with('#') || !line.to_lowercase().contains("install")
        })
        .skip(1)
        .take_while(|l| !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
        .chars()
        .take(2200)
        .collect();
    let img = |k: &str, alt: &str| {
        [text(&lab, k, 1024), text(gh, alt, 1024)]
            .into_iter()
            .find(|v| image_url(v))
            .unwrap_or_default()
    };
    Ok(Listing {
        id: id.into(),
        url: format!("{ROOT}{id}"),
        project: canonical_repo,
        repository,
        existing,
        name: pick(vec![text(&lab, "name", 150), text(&snap, "name", 150)]),
        author: text(&lab["devs"][0], "name", 120),
        summary: pick(vec![
            text(&lab, "summary", 800),
            text(gh, "lead", 800),
            text(gh, "description", 800),
        ]),
        body,
        instructions,
        release: pick(vec![
            text(&gh["release"], "tag", 90),
            text(&lab["releases"][0], "version", 90),
        ]),
        verified: lab["verified"] == true,
        likes: lab["likes"].as_u64().or_else(|| snap["likes"].as_u64()),
        reports: lab["works"]
            .as_array()
            .or_else(|| snap["works"].as_array())
            .into_iter()
            .flatten()
            .take(20)
            .filter_map(|w| Some((text(w, "name", 80), w["yes"].as_u64()?, w["n"].as_u64()?)))
            .collect(),
        banner: img("bannerUrl", "image"),
        icon: img("iconUrl", "avatar"),
        gallery: lab["gallery"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|u| image_url(u))
            .take(8)
            .map(String::from)
            .collect(),
        stale: a.stale || b.stale,
        updated: a.updated.min(b.updated),
    })
}
#[derive(Serialize, Default)]
pub struct View {
    pub links: BTreeMap<String, String>,
    pub entries: Vec<Listing>,
    pub preview: Option<Listing>,
}
fn feeds(d: &DataDirs, refresh: bool) -> (Feed, Feed) {
    (
        feed(
            d,
            "snapshot",
            "https://portwatch-vi.xyz/data/mods.json",
            refresh,
        ),
        feed(d, "lab", "https://portwatch-vi.xyz/api/lab/mods", refresh),
    )
}
pub fn view(s: &Session, url: Option<&str>, refresh: bool) -> Result<View> {
    let lookup = url.map(|u| fragment(u).ok_or_else(invalid)).transpose()?;
    let mut view = View {
        links: s.config.portwatch.clone(),
        ..Default::default()
    };
    if lookup.is_none() && view.links.is_empty() {
        return Ok(view);
    }
    let _guard = FEEDS.lock().unwrap_or_else(|e| e.into_inner());
    let (a, b) = feeds(&s.dirs, refresh);
    for (project, id) in &view.links {
        if let Ok(m) = listing(&s.config, id, &a, &b)
            && m.project.eq_ignore_ascii_case(project)
        {
            view.entries.push(m)
        }
    }
    view.preview = lookup
        .map(|id| listing(&s.config, id, &a, &b))
        .transpose()?;
    Ok(view)
}
pub fn link(
    s: &mut Session,
    project: &str,
    url: Option<&str>,
    import: bool,
) -> Result<Option<String>> {
    let mut config = s.config.clone();
    let project = canonical(
        &config,
        &Repo::source_page(project).ok_or_else(invalid)?.web(),
    );
    let key = project.to_ascii_lowercase();
    let mut added = None;
    if let Some(u) = url {
        let listing = view(s, Some(u), false)?.preview.ok_or_else(invalid)?;
        if !listing.project.eq_ignore_ascii_case(&project)
            || config
                .portwatch
                .iter()
                .any(|(p, id)| id == &listing.id && p != &key)
        {
            return Err(invalid());
        }
        if import && !listing.existing {
            let source = crate::catalog::source_from_url(&project, None)?;
            added = Some(source.id.clone());
            if !config.add_source(source) {
                return Err(invalid());
            }
        }
        config.portwatch.insert(key, listing.id);
    } else {
        config.portwatch.remove(&key);
    }
    config.save(&s.dirs.config_file())?;
    s.config = config;
    Ok(added)
}
fn raster(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() > MAX as usize {
        return None;
    }
    let valid = |w: u32, h: u32| w > 0 && h > 0 && w <= 5000 && h <= 5000 && w * h <= 12000000;
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16) == Some(b"IHDR") {
        let n = |offset| {
            Some(u32::from_be_bytes(
                bytes.get(offset..offset + 4)?.try_into().ok()?,
            ))
        };
        return valid(n(16)?, n(20)?).then_some("png");
    }
    let mut rest = bytes.strip_prefix(&[255, 216])?;
    while let [255, marker, h, l, ..] = rest {
        let length = u16::from_be_bytes([*h, *l]) as usize;
        if length < 2 {
            return None;
        }
        let body = rest.get(4..length + 2)?;
        if matches!(marker, 192 | 194) && body.len() >= 5 {
            let n = |k: usize| u16::from_be_bytes([body[k], body[k + 1]]) as u32;
            return valid(n(1), n(3)).then_some("jpeg");
        }
        rest = rest.get(length + 2..)?;
    }
    None
}
pub fn image(s: &Session, url: &str) -> Result<String> {
    if !image_url(url)
        || !view(s, None, false)?
            .entries
            .iter()
            .any(|m| m.banner == url || m.icon == url || m.gallery.iter().any(|g| g == url))
    {
        return Err(invalid());
    }
    let file = s
        .dirs
        .cache()
        .join(format!("pw-{}.image", sha256_bytes(url.as_bytes())));
    let bytes = match fs::read(&file) {
        Ok(b) if raster(&b).is_some() => b,
        _ => {
            let mut b = Vec::new();
            client()?
                .get(url)
                .send()
                .and_then(|r| r.error_for_status())
                .map_err(|_| invalid())?
                .take(MAX + 1)
                .read_to_end(&mut b)
                .map_err(|_| invalid())?;
            raster(&b).ok_or_else(invalid)?;
            let _ = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(file)
                .and_then(|mut f| std::io::Write::write_all(&mut f, &b));
            b
        }
    };
    Ok(format!(
        "data:image/{};base64,{}",
        raster(&bytes).ok_or_else(invalid)?,
        STANDARD.encode(bytes)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn sample() -> Feed {
        Feed {
            rows: vec![
                json!({"id":"extendedshops","repo":"iMex6K/ExtendedShops","forge":"github","name":"Extended Shops","gallery":["file:///C:/fake.png","https://raw.githubusercontent.com/iMex6K/image.jpg"],"body":"## Install\nCopy files\n## Notes\nMore"}),
            ],
            ..Default::default()
        }
    }
    #[test]
    fn exact_repository_only_with_cached_data_and_reviewed_images() {
        let mut c = AppConfig::default();
        let url = "https://github.com/iMex6K/ExtendedShops";
        c.add_source(crate::catalog::source_from_url(url, None).unwrap());
        let feed = sample();
        let m = listing(
            &c,
            fragment("https://portwatch-vi.xyz/mods/#extendedshops").unwrap(),
            &Feed::default(),
            &feed,
        )
        .unwrap();
        assert_eq!(m.project, url);
        assert!(m.existing);
        assert_eq!(m.instructions, "Copy files");
        assert_eq!(m.gallery.len(), 1);
        assert!(fragment("https://portwatch-vi.xyz.evil/mods/#extendedshops").is_none());
        assert!(!image_url(
            "https://raw.githubusercontent.com@127.0.0.1/test.png"
        ));
        assert!(raster(b"<svg/>").is_none());
        assert!(raster(b"\xff\xd8\xff\xc0\x00\x00").is_none());
        assert!(listing(&c, "unlisted", &feed, &feed).is_err());
    }
    #[test]
    fn conflicting_feeds_unsupported_hosts_and_ambiguous_ids_are_rejected() {
        let c = AppConfig::default();
        for (field, v) in [
            ("repo", "new/project"),
            ("repoUrl", "https://example.com/a/b"),
            ("forge", "codeberg"),
            ("status", "nominated"),
        ] {
            let mut f = sample();
            f.rows[0][field] = json!(v);
            assert!(listing(&c, "extendedshops", &sample(), &f).is_err());
        }
        let mut f = sample();
        f.rows.extend(sample().rows);
        assert!(listing(&c, "extendedshops", &sample(), &f).is_err());
    }
    #[test]
    fn shared_cache_reuses_rows_while_rate_limited() {
        let root = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(root.path());
        let mut headers = header::HeaderMap::new();
        headers.insert("cache-control", "public, max-age=120".parse().unwrap());
        headers.insert("retry-after", "900".parse().unwrap());
        let now = chrono::Utc::now().timestamp();
        let mut f = sample();
        f.until = expiry(&headers, now);
        assert_eq!(f.until, now + 900);
        write_json_atomic(&dirs.cache().join("portwatch-lab.json"), &f).unwrap();
        assert_eq!(feed(&dirs, "lab", "invalid", true).rows, f.rows);
    }
}
