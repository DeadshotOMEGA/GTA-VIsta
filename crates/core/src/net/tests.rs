use super::*;
use reqwest::header::HeaderMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

const CORE: &str = "https://api.github.com/repos/owner/mod?secret=never-save";
const SEARCH: &str = "https://api.github.com/search/repositories?q=never-save";
const HUB: &str = "https://git.gtahub.st/api/v1/repos/owner/mod";
const T: i64 = 1_700_000_000;

/// A real reqwest round trip with a loopback-only fixture. The production
/// client still requires HTTPS. No external addresses or system proxy are used.
#[test]
fn client_preserves_etags_bounds_documents_and_decodes_secondary_403() {
    use std::net::TcpListener;
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let url = format!(
        "http://{}/repo?secret=hidden",
        listener.local_addr().unwrap()
    );
    let server = std::thread::spawn(move || {
        for (index, (status, extra, body)) in [
            ("200 OK", "ETag: \"stable\"\r\n", "body"),
            ("304 Not Modified", "", ""),
            ("304 Not Modified", "", ""),
            ("200 OK", "", "too large"),
            ("403 Forbidden", "", "private text: secondary rate limit"),
        ]
        .into_iter()
        .enumerate()
        {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let mut byte = [0u8];
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            if status.starts_with("304") {
                assert_eq!(
                    index == 1,
                    String::from_utf8(request)
                        .unwrap()
                        .to_ascii_lowercase()
                        .contains("if-none-match: \"stable\"")
                );
            }
            write!(
                stream,
                "HTTP/1.1 {status}\r\nConnection: close\r\n{extra}Content-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let net = Net {
        github: Default::default(),
        auth_client: reqwest::blocking::Client::new(),
        client: reqwest::blocking::Client::builder()
            .no_proxy()
            .build()
            .unwrap(),
        traffic: Traffic::default(),
        flights: Flights::default(),
    };
    let Fetched::Body { bytes, etag } = net.get(&url, &[], None).unwrap() else {
        panic!("empty reply")
    };
    assert_eq!(bytes, b"body");
    assert_eq!(etag.as_deref(), Some("\"stable\""));
    assert!(matches!(
        net.get(&url, &[], etag.as_deref()),
        Ok(Fetched::NotModified)
    ));
    let home = tempfile::tempdir().unwrap();
    let dest = home.path().join("bundle.zip");
    let unexpected = net.download(&url, &[], &dest, 99, &|_, _| {}).unwrap_err();
    assert_eq!(unexpected.kind(), "invalid_response");
    assert!(!dest.exists());
    assert_eq!(
        net.document(&url, "text/plain", 3).unwrap_err().kind(),
        "invalid_response"
    );
    let error = net
        .get(&url, &[], None)
        .unwrap_err()
        .network_info()
        .unwrap();
    assert_eq!(
        (error.kind.as_str(), error.status),
        ("rate_limited", Some(403))
    );
    assert!(!error.detail.contains("private text"));
    assert!(!error.detail.contains("hidden"));
    server.join().unwrap();
    let paused = net
        .get(&url, &[], None)
        .unwrap_err()
        .network_info()
        .unwrap();
    assert_eq!(paused.status, None);
    assert_eq!(paused.retry_at, error.retry_at);
}

fn headers(values: &[(&'static str, &str)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for &(k, v) in values {
        map.insert(k, v.parse().unwrap());
    }
    map
}

fn request(
    traffic: &Traffic,
    url: &str,
    at: i64,
    status: u16,
    headers: &HeaderMap,
    body: &str,
) -> Remote<()> {
    let scope = Scope::new(url);
    traffic.send(
        &scope,
        || at,
        || traffic.observe(&scope, status, headers, throttled(body.as_bytes()), at),
    )
}

#[test]
fn passive_observations_include_304_and_accept_headerless_hub() {
    let traffic = Traffic::default();
    let initial = traffic.usage(T);
    assert_eq!(initial.len(), 3);
    assert!(
        initial
            .iter()
            .all(|r| !r.authenticated && r.observed_at.is_none() && r.limit.is_none())
    );
    let gh = headers(&[
        ("x-ratelimit-limit", "60"),
        ("x-ratelimit-remaining", "14"),
        ("x-ratelimit-used", "46"),
        ("x-ratelimit-reset", "1700001000"),
        ("x-ratelimit-resource", "core"),
    ]);
    request(&traffic, CORE, T, 304, &gh, "").unwrap();
    request(&traffic, HUB, T + 1, 200, &HeaderMap::new(), "").unwrap();
    let rows = traffic.usage(T + 1);
    let github = &rows[0];
    assert_eq!(
        (github.limit, github.remaining, github.used),
        (Some(60), Some(14), Some(46))
    );
    assert_eq!(github.reset_at, Some(T + 1000));
    assert_eq!(github.last_success, Some(T));
    assert_eq!(rows[1], initial[1]);
    assert_eq!(rows[2].last_success, Some(T + 1));
    assert_eq!(rows[2].remaining, None);
    // No probe or fabricated quota when the old window expires.
    let expired = traffic.usage(T + 1000);
    assert_eq!(expired[0].remaining, None);
    assert_eq!(expired[0].last_success, Some(T));
}

#[test]
fn quota_exhaustion_blocks_before_send_persists_and_recovers_on_wake() {
    let home = tempfile::tempdir().unwrap();
    let dirs = DataDirs::new(home.path());
    let traffic = Traffic::default();
    traffic.configure(&dirs);
    let headers = headers(&[
        ("x-ratelimit-remaining", "0"),
        ("x-ratelimit-reset", "1700000900"),
        ("retry-after", "10"),
    ]);
    let err = request(&traffic, CORE, T, 403, &headers, "private server details").unwrap_err();
    assert_eq!(err.kind, "rate_limited");
    assert_eq!(err.status, Some(403));
    assert_eq!(err.retry_at, Some(T + 900));
    assert_eq!(err.resource, "core");
    assert!(!err.detail.contains("never-save"));
    let cache = dirs.cache().join("api-usage.json");
    let saved = fs::read_to_string(&cache).unwrap();
    for text in ["never-save", "private server details", "owner", "https://"] {
        assert!(!saved.contains(text));
    }
    let restarted = Traffic::default();
    restarted.configure(&dirs);
    let blocked: Remote<()> = restarted.send(
        &Scope::new(CORE),
        || T + 899,
        || panic!("sent before reset"),
    );
    let blocked = blocked.unwrap_err();
    assert_eq!(blocked.status, None);
    assert_eq!(blocked.retry_at, Some(T + 900));
    assert_eq!(fs::read_to_string(cache).unwrap(), saved);
    // GitHub search and GTA Hub are separate budgets.
    request(&restarted, SEARCH, T + 1, 200, &HeaderMap::new(), "").unwrap();
    request(&restarted, HUB, T + 2, 200, &HeaderMap::new(), "").unwrap();
    assert_eq!(restarted.usage(T + 3)[0].retry_at, Some(T + 900));
    request(&restarted, CORE, T + 3600, 200, &HeaderMap::new(), "").unwrap();
    let rows = restarted.usage(T + 3600);
    assert!(
        rows.iter()
            .all(|r| r.last_success.is_some() && r.last_error.is_none() && r.retry_at.is_none())
    );
    assert_eq!(rows[0].remaining, None);
}

#[test]
fn final_success_pauses_requests_and_search_does_not_exhaust_core() {
    let traffic = Traffic::default();
    let h = headers(&[
        ("x-ratelimit-resource", "search"),
        ("x-ratelimit-limit", "10"),
        ("x-ratelimit-remaining", "0"),
        ("x-ratelimit-reset", "1700000060"),
    ]);
    request(&traffic, SEARCH, T, 200, &h, "").unwrap();
    let row = &traffic.usage(T)[1];
    assert_eq!(row.used, Some(10));
    assert_eq!(row.last_success, Some(T));
    assert_eq!(row.retry_at, Some(T + 60));
    let err = request(&traffic, SEARCH, T + 1, 200, &HeaderMap::new(), "").unwrap_err();
    assert_eq!(err.status, None);
    request(&traffic, CORE, T + 1, 200, &HeaderMap::new(), "").unwrap();
    request(&traffic, SEARCH, T + 60, 200, &HeaderMap::new(), "").unwrap();
}

#[test]
fn secondary_limits_back_off_without_using_unrelated_core_reset() {
    let traffic = Traffic::default();
    let h = headers(&[
        ("x-ratelimit-remaining", "10"),
        ("x-ratelimit-reset", "1700010000"),
    ]);
    let mut at = T;
    for delay in [60, 120, 240, 480, 960, 960] {
        let e = request(
            &traffic,
            CORE,
            at,
            403,
            &h,
            r#"{"message":"You have exceeded a secondary rate limit."}"#,
        )
        .unwrap_err();
        assert_eq!(e.retry_at, Some(at + delay));
        at += delay;
    }
    request(&traffic, CORE, at, 200, &h, "").unwrap();
    let e = request(&traffic, CORE, at + 1, 429, &HeaderMap::new(), "").unwrap_err();
    assert_eq!(e.retry_at, Some(at + 61));
}

#[test]
fn retry_after_supports_duration_http_date_unknown_and_hub() {
    let traffic = Traffic::default();
    let h = headers(&[("retry-after", "45")]);
    let e = request(&traffic, HUB, T, 429, &h, "").unwrap_err();
    assert_eq!(e.retry_at, Some(T + 45));
    assert_eq!(traffic.usage(T)[2].remaining, None);
    let h = headers(&[("retry-after", "Tue, 14 Nov 2023 22:15:00 GMT")]);
    let e = request(&traffic, CORE, T, 403, &h, "").unwrap_err();
    assert_eq!(e.retry_at, Some(T + 100));
    let h = headers(&[("retry-after", "bad"), ("x-ratelimit-reset", "-1")]);
    let e = request(&traffic, SEARCH, T, 429, &h, "").unwrap_err();
    assert_eq!(e.retry_at, Some(T + 60));
    let h = headers(&[("ratelimit-remaining", "0"), ("ratelimit-reset", "180")]);
    let e = request(&traffic, HUB, T + 45, 429, &h, "").unwrap_err();
    assert_eq!(e.retry_at, Some(T + 225));
}

#[test]
fn ordinary_denials_and_outages_are_distinct_and_do_not_schedule_retries() {
    let traffic = Traffic::default();
    for (status, kind) in [
        (403, "forbidden"),
        (404, "not_found"),
        (408, "timeout"),
        (502, "server"),
        (400, "invalid_response"),
    ] {
        let h = headers(&[
            ("x-ratelimit-remaining", "17"),
            ("x-ratelimit-reset", "1700010000"),
        ]);
        let e = request(&traffic, CORE, T, status, &h, r#"{"message":"Forbidden"}"#).unwrap_err();
        assert_eq!(e.retry_at, None);
        assert_eq!(e.status, Some(status));
        assert_eq!(e.kind, kind);
        let wrapped = Error::Http(e.clone());
        assert_eq!(wrapped.kind(), kind);
        assert_eq!(wrapped.network_info(), Some(e));
    }
    assert_eq!(traffic.failure(&Scope::new(CORE), true, T).kind, "timeout");
    assert_eq!(traffic.failure(&Scope::new(CORE), false, T).kind, "network");
    assert_eq!(traffic.usage(T)[0].last_error.as_deref(), Some("network"));
    let invalid = Error::invalid_response("https://secret:password@api.github.com/a?q=private");
    assert_eq!(invalid.kind(), "invalid_response");
    assert!(!invalid.to_string().contains("private"));
    assert!(!invalid.to_string().contains("password"));
    assert_eq!(Error::BadSignature.kind(), "bad_signature");
}

#[test]
fn host_gate_records_limit_before_next_send_without_stalling_other_hosts() {
    let traffic = Traffic::default();
    let count = AtomicUsize::new(0);
    std::thread::scope(|threads| {
        for _ in 0..6 {
            threads.spawn(|| {
                let scope = Scope::new(CORE);
                let result = traffic.send(
                    &scope,
                    || T,
                    || {
                        count.fetch_add(1, Ordering::Relaxed);
                        request(&traffic, HUB, T, 200, &HeaderMap::new(), "").unwrap();
                        traffic.observe(&scope, 429, &HeaderMap::new(), false, T)
                    },
                );
                assert_eq!(result.unwrap_err().kind, "rate_limited");
            });
        }
    });
    assert_eq!(count.load(Ordering::Relaxed), 1);
    assert_eq!(traffic.usage(T)[2].last_success, Some(T));
}

#[test]
fn overlapping_identical_reads_share_one_result_then_forget_it() {
    let flights = Flights::default();
    let key = Request {
        url: CORE.into(),
        headers: vec![],
        etag: Some("v1".into()),
        limit: None,
    };
    let calls = AtomicUsize::new(0);
    std::thread::scope(|threads| {
        for _ in 0..4 {
            threads.spawn(|| {
                let response = flights.get(key.clone(), || {
                    calls.fetch_add(1, Ordering::Relaxed);
                    let start = Instant::now();
                    // One reference in the map plus four simultaneous readers.
                    while Arc::strong_count(&flights.0.lock().unwrap()[&key]) < 5 {
                        assert!(start.elapsed() < Duration::from_secs(10));
                        std::thread::yield_now();
                    }
                    Ok(Fetched::NotModified)
                });
                assert!(matches!(response, Ok(Fetched::NotModified)));
            });
        }
    });
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert!(flights.0.lock().unwrap().is_empty());
    assert!(
        flights
            .get(key, || Err(NetworkError::invalid(CORE)))
            .is_err()
    );
}

#[test]
fn cooled_host_stops_get_document_and_download_before_touching_the_file() {
    let net = Net::new().unwrap();
    let h = headers(&[("retry-after", "600")]);
    request(&net.traffic, CORE, now(), 429, &h, "").unwrap_err();
    let home = tempfile::tempdir().unwrap();
    let dest = home.path().join("existing.zip");
    fs::write(&dest, b"safe").unwrap();
    let errors = [
        net.get(CORE, &[], None).unwrap_err(),
        net.document(CORE, "application/json", 100).unwrap_err(),
        net.download(CORE, &[], &dest, 100, &|_, _| panic!("downloaded"))
            .unwrap_err(),
    ];
    for e in errors {
        assert_eq!(e.kind(), "rate_limited");
        assert_eq!(e.network_info().unwrap().status, None);
    }
    assert_eq!(fs::read(dest).unwrap(), b"safe");
}

#[test]
fn github_switch_resets_only_github_and_never_exports_secrets() {
    let net = Net::new().unwrap();
    let scope = Scope::new("https://api.github.com/repos/test/sample");
    let hub = Scope::new("https://git.gtahub.st/api/v1/repos/x/y");
    let quota = headers(&[("x-ratelimit-limit", "60"), ("x-ratelimit-remaining", "10")]);
    net.traffic
        .observe(&scope, 200, &quota, false, now())
        .unwrap();
    net.traffic
        .observe(&hub, 200, &quota, false, now())
        .unwrap();
    let before = net.usage();
    net.traffic.github(true, true);
    let rows = net.usage();
    assert!(
        rows.iter()
            .filter(|r| r.host == "api.github.com")
            .all(|r| r.authenticated && r.limit.is_none())
    );
    assert_eq!(
        rows.iter().find(|r| r.host == "git.gtahub.st"),
        before.iter().find(|r| r.host == "git.gtahub.st")
    );
    net.traffic.github(false, true);
    assert!(net.usage().iter().all(|r| !r.authenticated));
}
