use super::*;
use crate::net::{NetworkError, Progress};
use serde_json::json;
use std::fs;
use std::sync::Mutex;

const START: i64 = 1_850_000_000;
const OFFICIAL: &[u8] = include_bytes!("../../data/frameworks/index.json");
const SIGNATURE: &[u8] = include_bytes!("../../data/frameworks/index.json.sig");

#[derive(Default, Clone, Copy)]
enum Reply {
    #[default]
    Fresh,
    Offline,
    Throttled,
    Malformed,
    Unchanged,
    MissingValidator,
    Empty,
    Unsupported,
    Full,
    Ambiguous,
}

#[derive(Default)]
struct Fake {
    requests: Mutex<Vec<String>>,
    reply: Reply,
    wait_for_peer: Option<std::path::PathBuf>,
}

impl Fake {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.requests.lock().unwrap())
    }
}

fn release_bytes(name: &str) -> Vec<u8> {
    let assets = ["Vodka", "Darner"].map(|variant| {
        let asset = format!("{name}-{variant}.zip");
        json!({"name":asset, "id":1, "size":5, "browser_download_url":
            format!("https://github.com/example/{name}/releases/download/v1/{asset}")})
    });
    json!([{"tag_name":"v1","assets":assets}])
        .to_string()
        .into_bytes()
}

impl Http for Fake {
    fn get(&self, url: &str, _: &[(&str, &str)], etag: Option<&str>) -> Result<Fetched> {
        self.requests.lock().unwrap().push(url.into());
        if let Some(path) = &self.wait_for_peer {
            cache::wait_for_peer(path);
        }
        match self.reply {
            Reply::Offline => return Err(Error::Network("must not persist ?token=secret".into())),
            Reply::Throttled => {
                return Err(Error::Http(NetworkError {
                    kind: "rate_limited".into(),
                    host: "api.github.com".into(),
                    resource: "core".into(),
                    status: Some(403),
                    retry_at: Some(START + 7200),
                    detail: "Rate limited".into(),
                }));
            }
            Reply::Unchanged => {
                assert_eq!(etag, Some("v1"), "missing ETag for {url}");
                return Ok(Fetched::NotModified);
            }
            Reply::MissingValidator => {
                assert!(etag.is_none());
                return Ok(Fetched::NotModified);
            }
            _ => {}
        }
        let bytes = if matches!(self.reply, Reply::Malformed) {
            b"<!doctype html>".to_vec()
        } else if url == OFFICIAL_INDEX_URLS[0] {
            OFFICIAL.to_vec()
        } else if url == sig_url(OFFICIAL_INDEX_URLS[0]) {
            SIGNATURE.to_vec()
        } else {
            let path = url
                .strip_prefix("https://api.github.com/repos/example/")
                .unwrap();
            if let Some(name) = path.strip_suffix("/releases?per_page=15") {
                match self.reply {
                    Reply::Empty => b"[]".to_vec(),
                    Reply::Unsupported => json!([{"tag_name":"unused","assets":[]}])
                        .to_string()
                        .into_bytes(),
                    Reply::Full | Reply::Ambiguous => {
                        let rows: Vec<serde_json::Value> =
                            serde_json::from_slice(&release_bytes(name)).unwrap();
                        let mut entries = vec![];
                        for i in 2..=16 {
                            let mut row = rows[0].clone();
                            row["tag_name"] = if matches!(self.reply, Reply::Ambiguous) {
                                json!(format!("stable-{i}"))
                            } else {
                                json!(format!("v{i}"))
                            };
                            row["published_at"] = json!(format!("2026-03-{i:02}T00:00:00Z"));
                            entries.push(row);
                        }
                        json!(entries).to_string().into_bytes()
                    }
                    _ => release_bytes(name),
                }
            } else if path.ends_with("/releases/latest") {
                json!({"tag_name":"stable-3","assets":[]})
                    .to_string()
                    .into_bytes()
            } else if path.contains("/releases/tags/") {
                return Err(Error::NotFound(url.into()));
            } else {
                json!({"name":path, "owner":{"login":"example"}})
                    .to_string()
                    .into_bytes()
            }
        };
        Ok(Fetched::Body {
            bytes,
            etag: Some("v1".into()),
        })
    }
    fn download(
        &self,
        _: &str,
        _: &[(&str, &str)],
        _: &Path,
        _: u64,
        _: Progress<'_>,
    ) -> Result<()> {
        panic!("catalog refresh cannot download packages")
    }
}

fn github(n: u8) -> SourceConfig {
    source_from_url(&format!("github.com/example/mod{n}"), None).unwrap()
}

fn setup(n: u8) -> (tempfile::TempDir, DataDirs, AppConfig) {
    cache::TEST_TIME.set(Some(START));
    let temp = tempfile::tempdir().unwrap();
    let dirs = DataDirs::new(temp.path());
    let config = AppConfig {
        sources: (1..=n).map(github).collect(),
        ..Default::default()
    };
    (temp, dirs, config)
}

#[test]
fn startup_add_disable_enable_remove_and_change_game_have_bounded_requests() {
    use RefreshMode::*;
    let (_temp, dirs, mut config) = setup(8);
    let http = Fake::default();
    let read = |config: &AppConfig, mode| load_with(&http, &dirs, config, Some("vodka"), mode);
    let (empty, pending) = read(&config, Snapshot);
    assert!(empty.mods.is_empty() && empty.problems.is_empty());
    assert!(pending.iter().all(|s| s.next_due_at == Some(0)));
    assert!(http.take().is_empty());

    let (initial, states) = read(&config, Due);
    assert!(initial.problems.is_empty());
    assert_eq!(initial.mods.len(), 8);
    assert!(states.iter().all(|s| s.next_due_at == Some(START + HOUR)));
    assert_eq!(http.take().len(), 18); // verified pair + eight metadata/release pairs
    let restarted = DataDirs::new(&dirs.home);
    let switched = load_with(&http, &restarted, &config, Some("darner"), Snapshot).0;
    assert!(
        switched
            .mods
            .iter()
            .all(|m| m.entry.latest().unwrap().asset.url.ends_with("-Darner.zip"))
    );
    assert_eq!(read(&config, Due).0.mods, initial.mods);
    assert!(http.take().is_empty());

    cache::TEST_TIME.set(Some(START + DAY));
    let new = github(9);
    config.sources.push(new.clone());
    let added = read(&config, SourceDue(new.id.clone())).0;
    assert_eq!(added.mods.len(), 9);
    let calls = http.take();
    assert_eq!(calls.len(), 2);
    assert!(calls.iter().all(|u| u.contains("/example/mod9")));
    let repo = new.repository().unwrap();
    let (rows, warning) = cached_releases(&http, &dirs, &repo, Due).unwrap();
    assert!(warning.is_none());
    assert_eq!(rows[0].tag_name, "v1");
    assert!(http.take().is_empty());
    config.sources[8].enabled = false;
    assert_eq!(read(&config, Snapshot).0.mods.len(), 8);
    config.sources[8].enabled = true;
    assert_eq!(read(&config, SourceDue(new.id.clone())).0.mods.len(), 9);
    config.sources.pop();
    assert_eq!(read(&config, Source(new.id)).0.mods.len(), 8);
    assert!(http.take().is_empty());
}

#[test]
fn hourly_releases_and_daily_metadata_use_distinct_deadlines_and_validators() {
    use RefreshMode::*;
    let (_temp, dirs, config) = setup(2);
    let mut http = Fake::default();
    load_with(&http, &dirs, &config, None, Due);
    http.take();
    http.reply = Reply::Unchanged;
    let read = |mode| load_with(&http, &dirs, &config, None, mode);
    cache::TEST_TIME.set(Some(START + 10));
    read(Source(config.sources[0].id.clone()));
    let first = http.take();
    assert_eq!(first.len(), 1);
    assert!(first[0].contains("/mod1/releases"));
    cache::TEST_TIME.set(Some(START + HOUR));
    let (catalog, states) = read(Due);
    assert!(catalog.problems.is_empty());
    assert_eq!(states[0].checked_at, Some(START + HOUR));
    assert_eq!(states[1].checked_at, Some(START + 10));
    assert_eq!(states[2].checked_at, Some(START + HOUR));
    let calls = http.take();
    assert_eq!(calls.len(), 2);
    assert!(calls[0].ends_with("index.json") && calls[1].contains("/mod2/releases"));
    assert!(read(Releases).0.problems.is_empty());
    assert_eq!(http.take().len(), 3); // no unchanged signatures, no repo descriptions
    cache::TEST_TIME.set(Some(START + DAY));
    assert!(read(Due).0.problems.is_empty());
    assert_eq!(http.take().len(), 5);
    read(Due);
    assert!(http.take().is_empty());
}

#[test]
fn stale_data_and_typed_failures_survive_restart_then_recover_on_304() {
    use RefreshMode::*;
    let (_temp, dirs, config) = setup(1);
    let mut http = Fake::default();
    let id = config.sources[0].id.clone();
    let read = |http: &Fake, mode| load_with(http, &dirs, &config, None, mode);
    let initial = read(&http, Due).0;
    http.take();
    cache::TEST_TIME.set(Some(START + HOUR));
    for (reply, kind) in [
        (Reply::Offline, "network"),
        (Reply::Malformed, "invalid_response"),
        (Reply::Throttled, "rate_limited"),
    ] {
        http.reply = reply;
        let (catalog, states) = read(&http, Source(id.clone()));
        assert_eq!(catalog.mods, initial.mods);
        assert!(states[1].stale);
        assert_eq!(states[1].checked_at, Some(START));
        assert_eq!(
            states[1].next_due_at,
            (kind != "rate_limited").then_some(START + 2 * HOUR)
        );
        assert_eq!(catalog.problems[0].kind, kind);
        assert!(!catalog.problems[0].detail.contains("secret"));
        let (restart, restored) = read(&http, Snapshot);
        assert_eq!(restart.problems, catalog.problems);
        assert_eq!(restored, states);
        assert_eq!(http.take().len(), 1);
    }
    let warning = read(&http, Snapshot).0.problems.remove(0).network.unwrap();
    assert_eq!(warning.retry_at, Some(START + 7200));
    assert_eq!(warning.status, Some(403));
    assert!(matches!(
        load_source(&http, &dirs, &config.sources[0], None),
        Err(Error::Http(_))
    ));
    http.reply = Reply::Unchanged;
    cache::TEST_TIME.set(Some(START + 7200));
    let (recovered, states) = read(&http, SourceDue(id));
    assert_eq!(recovered.mods, initial.mods);
    assert!(recovered.problems.is_empty() && !states[1].stale);
    assert!(read(&http, Snapshot).0.problems.is_empty());
}

#[test]
fn legacy_unsigned_cache_reuses_body_and_validator_without_removing_old_files() {
    let (_temp, dirs, config) = setup(1);
    cache::TEST_TIME.set(None);
    let http = Fake {
        reply: Reply::Unchanged,
        ..Default::default()
    };
    let source = &config.sources[0];
    fs::create_dir_all(dirs.cache()).unwrap();
    let repo = source.repository().unwrap();
    let raw = dirs.cache().join(format!("gh-{}-releases.json", source.id));
    let original = release_bytes("mod1");
    fs::write(&raw, &original).unwrap();
    fs::write(raw.with_extension("json.etag"), "v1").unwrap();
    assert!(releases_checked_at(&dirs, &repo).is_some());
    let (feed, _) = cached_releases(&http, &dirs, &repo, RefreshMode::Due).unwrap();
    assert_eq!(feed[0].tag_name, "v1");
    assert!(http.take().is_empty());
    cached_releases(&http, &dirs, &repo, RefreshMode::Releases).unwrap();
    assert_eq!(http.take().len(), 1);
    assert_eq!(fs::read(raw).unwrap(), original);
    assert!(dirs.cache().join("repositories").is_dir());
}

#[test]
fn corrupted_signed_snapshots_and_validatorless_304s_never_replace_verified_builds() {
    let (_temp, dirs, config) = setup(0);
    let http = Fake::default();
    let read = |mode| load_with(&http, &dirs, &config, None, mode).0;
    assert!(read(RefreshMode::Due).generated.is_some());
    let file = dirs.cache().join("official-index.signed.json");
    let mut record: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    record["signature"] = json!("wrong");
    fs::write(&file, record.to_string()).unwrap();
    let snapshot = read(RefreshMode::Snapshot);
    assert!(snapshot.generated.is_none());
    assert_eq!(snapshot.problems[0].kind, "bad_signature");
    let states = load_with(&http, &dirs, &config, None, RefreshMode::Snapshot).1;
    assert_eq!(states[0].next_due_at, Some(0));
    let invalid = Fake {
        reply: Reply::MissingValidator,
        ..Default::default()
    };
    let failed = load_with(&invalid, &dirs, &config, None, RefreshMode::Due).0;
    assert!(failed.generated.is_none());
    assert_eq!(failed.problems[0].kind, "invalid_response");
    assert!(verified_official_cache(&dirs).is_none());
    assert!(read(RefreshMode::Due).generated.is_some());
    assert!(verified_official_cache(&dirs).is_some());
}

#[test]
fn failed_initial_check_waits_an_hour_even_if_the_cache_is_unwritable() {
    for writable in [true, false] {
        let (_temp, dirs, config) = setup(1);
        if !writable {
            // A file in place of the cache directory makes writes fail on
            // all platforms, including elevated test runners.
            fs::write(dirs.cache(), b"occupied").unwrap();
        }
        let http = Fake {
            reply: Reply::Offline,
            ..Default::default()
        };
        let read = |mode| load_with(&http, &dirs, &config, None, mode).1;
        let failed = read(RefreshMode::SourceDue(config.sources[0].id.clone()));
        assert_eq!(failed[1].next_due_at, Some(START + HOUR));
        assert!(failed[1].stale);
        cache::TEST_TIME.set(Some(START + 600));
        assert_eq!(failed, read(RefreshMode::Snapshot));
        assert_eq!(http.take().len(), 1);
    }
}

#[test]
fn concurrent_framework_and_project_checks_share_one_request_and_one_write() {
    let (_temp, dirs, config) = setup(1);
    let project = config.sources[0].repository().unwrap();
    let url = project.api("/releases?per_page=15");
    let path = repository_endpoint(
        &dirs,
        &project,
        &config.sources[0].id,
        "releases",
        &[url],
        HOUR,
    )
    .path;
    let http = Fake {
        wait_for_peer: Some(path),
        ..Default::default()
    };
    std::thread::scope(|scope| {
        let check = || {
            let result = cached_releases(&http, &dirs, &project, RefreshMode::Releases).unwrap();
            assert!(result.1.is_none());
            assert_eq!(result.0[0].tag_name, "v1");
        };
        scope.spawn(check);
        scope.spawn(check);
    });
    assert_eq!(http.take().len(), 1);
    assert!(releases_checked_at(&dirs, &project).is_some());
}

#[test]
fn pr31_source_failures_and_dismissal_are_scoped_to_an_occurrence() {
    let (_temp, dirs, config) = setup(1);
    let id = &config.sources[0].id;
    let run = |reply, mode| {
        let http = Fake {
            reply,
            ..Default::default()
        };
        let (_, statuses) = load_with(
            &http,
            &DataDirs::new(&dirs.home),
            &config,
            Some("vodka"),
            mode,
        );
        statuses
            .into_iter()
            .find(|s| s.source_id == *id)
            .unwrap()
            .review
    };
    let check = |reply| run(reply, RefreshMode::Source(id.clone()));
    let cached = || run(Reply::Fresh, RefreshMode::Snapshot);
    let notice = check(Reply::Empty);
    assert_eq!(notice.problem.as_deref(), Some("no_releases"));
    assert_eq!(notice.failures, 0);
    review::act(&dirs, id, notice.occurrence, "dismiss").unwrap();
    assert!(cached().dismissed.is_some());
    assert!(check(Reply::Empty).dismissed.is_some());
    review::act(&dirs, id, notice.occurrence, "restore").unwrap();
    assert!(cached().dismissed.is_none());
    review::act(&dirs, id, notice.occurrence, "dismiss").unwrap();
    let changed = check(Reply::Unsupported);
    assert_eq!(changed.problem.as_deref(), Some("unsupported_download"));
    assert!(changed.dismissed.is_none());
    assert!(review::act(&dirs, id, notice.occurrence, "dismiss").is_err());
    assert_eq!(check(Reply::Malformed).failures, 1);
    assert_eq!(cached().failures, 1);
    assert_eq!(check(Reply::Throttled).failures, 1);
    assert_eq!(check(Reply::Offline).failures, 1);
    assert_eq!(check(Reply::Malformed).failures, 2);
    let third = check(Reply::Malformed);
    assert_eq!(third.failures, 3);
    review::act(&dirs, id, third.occurrence, "review").unwrap();
    review::act(&dirs, id, third.occurrence, "dismiss").unwrap();
    assert!(cached().reviewed.is_some());
    review::act(&dirs, id, third.occurrence, "reopen").unwrap();
    assert!(cached().dismissed.is_some());
    let recovered = check(Reply::Fresh);
    assert_eq!(recovered.failures, 0);
    assert!(recovered.problem.is_none() && recovered.dismissed.is_none());
    assert!(check(Reply::Malformed).dismissed.is_none());
    review::act(&dirs, id, 0, "reset").unwrap();
    assert_eq!(cached().failures, 0);
}

#[test]
fn pr31_pagination_targets_prior_release_and_ambiguous_order_only() {
    let (_temp, dirs, config) = setup(1);
    let id = &config.sources[0].id;
    let run = |reply, mode| {
        let http = Fake {
            reply,
            ..Default::default()
        };
        let (cat, statuses) = load_with(&http, &dirs, &config, Some("vodka"), mode);
        (
            cat,
            statuses
                .into_iter()
                .find(|s| s.source_id == *id)
                .unwrap()
                .review,
            http.take(),
        )
    };
    let check = |reply| run(reply, RefreshMode::Source(id.clone()));
    let (_, first, requests) = check(Reply::Fresh);
    assert_eq!(first.last_release.as_deref(), Some("v1"));
    assert_eq!(requests.len(), 2);
    let (_, missing, requests) = check(Reply::Full);
    assert_eq!(missing.missing, 1);
    assert!(requests.iter().any(|s| s.ends_with("/releases/tags/v1")));
    assert_eq!(requests.len(), 2);
    let (_, cached, requests) = run(Reply::Fresh, RefreshMode::Snapshot);
    assert_eq!(cached.missing, 1);
    assert!(requests.is_empty());
    assert_eq!(check(Reply::Throttled).1.missing, 1);
    let (_, confirmed, requests) = check(Reply::Full);
    assert_eq!(confirmed.problem.as_deref(), Some("missing_release"));
    assert_eq!(confirmed.last_release.as_deref(), Some("v1"));
    assert_eq!(requests.len(), 2);
    assert_eq!(check(Reply::Fresh).1.missing, 0);
    let (cat, _, requests) = check(Reply::Ambiguous);
    assert!(requests.iter().any(|s| s.ends_with("/releases/latest")));
    assert_eq!(cat.mods[0].entry.latest().unwrap().version, "stable-3");
    let (cached, _, requests) = run(Reply::Fresh, RefreshMode::Snapshot);
    assert!(requests.is_empty());
    assert_eq!(cached.mods[0].entry.latest().unwrap().version, "stable-3");
}

#[test]
fn release_less_repository_stays_in_catalog_and_gets_its_first_release() {
    let (_temp, dirs, config) = setup(1);
    let id = &config.sources[0].id;
    let empty = Fake {
        reply: Reply::Empty,
        ..Default::default()
    };
    let load = |http: &Fake, mode| load_with(http, &dirs, &config, Some("vodka"), mode);
    let (catalog, statuses) = load(&empty, RefreshMode::Source(id.clone()));
    let source = |catalog: &Catalog| {
        catalog
            .mods
            .iter()
            .find(|m| &m.source_id == id)
            .unwrap()
            .clone()
    };
    let before = source(&catalog);
    assert!(before.entry.versions.is_empty());
    assert!(catalog.problems.iter().all(|p| &p.source_id != id));
    assert!(
        statuses
            .iter()
            .any(|s| &s.source_id == id && s.review.problem.as_deref() == Some("no_releases"))
    );
    let (cached, _) = load(&empty, RefreshMode::Snapshot);
    assert_eq!(source(&cached).key, before.key);
    let (published, _) = load(&Fake::default(), RefreshMode::Source(id.clone()));
    assert_eq!(source(&published).key, before.key);
    assert!(source(&published).entry.latest().is_some());
}
