use argus_application::*;
use argus_domain::*;
use serde_json::json;

fn now() -> Time {
    "2026-11-28T13:00:00+11:00".parse().unwrap()
}
fn kev() -> Vec<u8> {
    serde_json::to_vec(&json!({"catalogVersion":"2026.11","vulnerabilities":[
        {"cveID":"CVE-2099-1111","vendorProject":"Example","product":"Ink","vulnerabilityName":"Ink issue","dateAdded":"2026-11-01","shortDescription":"<script>ignored()</script>","requiredAction":"see bulletin"},
        {"dateAdded":true},
        {"cveID":"CVE-2099-1112","product":"Paper","dateAdded":"2026-11-02","vulnerabilityName":"x".repeat(10000)}
    ]})).unwrap()
}
#[test]
fn adapters_evidence_and_isolation() {
    let parsed = parse_feed("kev", &kev(), now()).unwrap();
    assert_eq!(parsed.issues.len(), 2);
    let item = &parsed.batch.articles[0];
    assert_eq!(item.event_id, "CVE-2099-1111");
    assert_eq!(item.signals.kev, Some(true));
    assert_eq!(item.observed_at, now());
    assert_eq!(
        item.published_at.unwrap().date_naive().to_string(),
        "2026-11-01"
    );
    assert!(item.text.contains("<script>"));
    let epss=parse_feed("epss",br#"{"data":[{"cve":"CVE-2099-1111","epss":"0.001","percentile":"0.945","date":"2026-11-24"}]}"#,now()).unwrap();
    let signal = &epss.batch.articles[0].signals;
    assert_eq!(signal.percentile, Some(0.945));
    assert_eq!(signal.epss, Some(0.001));
    assert_eq!(signal.score_date.as_deref(), Some("2026-11-24"));
    let advisory=parse_feed("ghsa",br#"[{"ghsa_id":"GHSA-aa11-bb22-cc33","cve_id":"CVE-2099-1111","summary":"Ink issue","published_at":"2026-11-20T00:00:00Z","vulnerabilities":[{"package":{"ecosystem":"npm","name":"ink"},"vulnerable_version_range":">= 1.2.0, < 1.3.0","first_patched_version":"1.3.0"}]}]"#,now()).unwrap();
    let article = &advisory.batch.articles[0];
    assert_eq!(article.aliases, ["GHSA-aa11-bb22-cc33"]);
    assert_eq!(article.rules[0].introduced.as_deref(), Some("1.2.0"));
    let mut store = Store::open(std::path::Path::new(":memory:")).unwrap();
    for (name, batch) in [
        ("kev", &parsed.batch),
        ("epss", &epss.batch),
        ("ghsa", &advisory.batch),
    ] {
        assert_eq!(store.ingest(name, name, batch, now()).unwrap().added, 1);
        assert_eq!(
            store
                .ingest(&format!("duplicate-{name}"), name, batch, now())
                .unwrap()
                .added,
            0
        );
    }
    let events = store.events(&Query::default(), now()).unwrap();
    assert_eq!(events.items.len(), 1);
    assert_eq!(events.items[0].signals.kev, Some(true));
    assert_eq!(events.items[0].signals.epss, Some(0.001));
    assert_eq!(events.items[0].current, article.evidence_id);
}
#[test]
fn additional_formats_and_retractions() {
    let cve=parse_feed("cve",br#"{"cveMetadata":{"cveId":"CVE-2099-2121","state":"REJECTED","datePublished":"2026-10-01T00:00:00Z"},"containers":{"cna":{"title":"Withdrawn","descriptions":[{"lang":"en","value":"invalid"}]}}}"#,now()).unwrap();
    assert!(cve.batch.articles[0].withdrawn);
    let nvd=parse_feed("nvd",br#"{"vulnerabilities":[{"cve":{"id":"CVE-2099-2121","descriptions":[{"lang":"en","value":"test"}],"metrics":{"cvssMetricV31":[{"cvssData":{"baseScore":9.4}}]},"published":"2026-10-01T00:00:00.000"}}]}"#,now()).unwrap();
    assert_eq!(nvd.batch.articles[0].signals.cvss, Some(9.4));
    for (provider, text) in [
        (
            "rss",
            r#"<rss><channel><item><title>News</title><guid>n1</guid><link>https://example.invalid/1</link><description>Hello</description></item></channel></rss>"#,
        ),
        (
            "atom",
            r#"<feed><entry><id>x</id><title>News</title><updated>2026-11-20T12:00:00Z</updated><link href="https://example.invalid/2"/></entry></feed>"#,
        ),
    ] {
        let result = parse_feed(provider, text.as_bytes(), now()).unwrap();
        assert_eq!(result.batch.articles[0].title, "News");
    }
    assert!(
        parse_feed(
            "rss",
            br#"<!DOCTYPE data [ <!ENTITY x "abc"> ]><rss>&x;</rss>"#,
            now()
        )
        .is_err()
    );
    let osv=parse_feed("osv",br#"{"id":"PKG-4","aliases":["CVE-2099-2121","CVE-2099-2122"],"summary":"Scope","affected":[{"package":{"ecosystem":"PyPI","name":"example"},"ranges":[{"type":"ECOSYSTEM","events":[{"introduced":"0"},{"fixed":"1.2.3"},{"introduced":"2.0.0"},{"last_affected":"2.0.9"}]}]}]}"#,now()).unwrap();
    let a = &osv.batch.articles[0];
    assert_eq!(a.event_id, "PKG-4");
    assert_eq!(a.related.len(), 2);
    assert_eq!(a.rules.len(), 2);
    assert_eq!(a.rules[0].fixed.as_deref(), Some("1.2.3"));
    assert!(a.rules[1].inclusive_end);
}

use std::cell::RefCell;
use url::Url;
struct TestHttp(RefCell<Vec<Download>>);
impl Transport for TestHttp {
    fn fetch(&self, u: &Url, _: Option<&str>) -> Result<Download> {
        assert!(u.scheme() == "https");
        Ok(self.0.borrow_mut().remove(0))
    }
}
fn response(status: u16, bytes: Vec<u8>) -> Download {
    Download {
        status,
        bytes,
        etag: Some("\"offline\"".into()),
        retry_after: Some(120),
        next: None,
        content_type: "application/json".into(),
    }
}
#[test]
fn backoff_cursors_job_recovery_and_offline() {
    let dir = tempfile::tempdir().unwrap();
    let root = WorkspaceRoot::new(dir.path()).unwrap();
    let profile = root.create("first", "Workspace", false, now()).unwrap();
    let mut db = root.open(&profile.id).unwrap();
    let http=TestHttp(RefCell::new(vec![response(429,vec![]),
       response(200,br#"{"data":[{"cve":"CVE-2099-1111","epss":"0.10","percentile":"0.2","date":"2026-11-28"}],"offset":0,"total":2}"#.to_vec()),
       response(503,vec![]),response(200,kev()),response(200,kev())]));
    assert_eq!(
        db.sync("j1", "kev", now(), &http).unwrap_err().code,
        "offline"
    );
    let mut sources = catalog();
    for s in &mut sources[..2] {
        s.enabled = true;
        db.configure_source(&format!("setup-{}", s.id), s.clone(), now())
            .unwrap();
    }
    db.save_preferences(
        "online",
        Preferences {
            online: true,
            ..Default::default()
        },
        now(),
    )
    .unwrap();
    let first = db.sync("j1", "kev", now(), &http).unwrap();
    assert_eq!(first.error.as_deref(), Some("rate_limited"));
    let due = first.next.unwrap();
    assert!(due >= now() + chrono::Duration::seconds(120));
    assert_eq!(db.sync("j1", "kev", now(), &http).unwrap().status, "retry");
    assert_eq!(
        db.sync("j2", "epss", now(), &http)
            .unwrap()
            .stats
            .unwrap()
            .added,
        1
    );
    assert_eq!(db.sources().unwrap()[1].cursor.as_deref(), Some("1"));
    drop(db);
    let mut db = root.open(&profile.id).unwrap();
    let retry = db.sync("j1", "kev", due, &http).unwrap();
    assert_eq!(retry.error.as_deref(), Some("unavailable"));
    let recovered = db.sync("j1", "kev", retry.next.unwrap(), &http).unwrap();
    assert_eq!(recovered.stats.unwrap().skipped, 2);
    assert_eq!(
        db.sync("j1", "kev", retry.next.unwrap(), &http)
            .unwrap()
            .status,
        "done"
    );
    assert_eq!(
        db.sync("j3", "kev", retry.next.unwrap(), &http)
            .unwrap()
            .stats
            .unwrap()
            .duplicates,
        1
    );
    assert!(http.0.borrow().is_empty());
    let good = db
        .sources()
        .unwrap()
        .into_iter()
        .find(|s| s.config.id == "kev")
        .unwrap()
        .last_success
        .unwrap();
    let last = db.detail("CVE-2099-1111", good, false).unwrap();
    http.0.borrow_mut().push(response(503, vec![]));
    let later = good + chrono::Duration::hours(2);
    let loss = db.sync("unavailable", "kev", later, &http).unwrap();
    assert_eq!(loss.error.as_deref(), Some("unavailable"));
    let health = db
        .sources()
        .unwrap()
        .into_iter()
        .find(|s| s.config.id == "kev")
        .unwrap();
    assert_eq!(health.last_success, Some(good));
    assert_eq!(health.error.as_deref(), Some("unavailable"));
    let retained = db.detail("CVE-2099-1111", later, false).unwrap();
    assert_eq!(last.articles, retained.articles);
    assert!(!retained.frame.events[0].withdrawn);
    assert!(db.sources().unwrap()[0].last_success.is_some());
    assert_eq!(db.job_log().unwrap()["issues"].as_array().unwrap().len(), 4);
    assert_eq!(
        db.events(&Query::default(), retry.next.unwrap())
            .unwrap()
            .items
            .len(),
        1
    );
}
#[test]
fn url_boundaries_and_demo() {
    for s in [
        "file:///secret",
        "https://127.0.0.1/",
        "https://user:pw@example.org",
        "http://example.org",
        "https://example.invalid",
        "https://example.com/?token=abc",
        "https://[::1]/",
        "https://10.0.0.5",
    ] {
        assert!(source_url(s).is_err(), "{s}")
    }
    for ip in [
        "0.0.0.0",
        "169.254.169.254",
        "127.0.0.1",
        "192.168.0.1",
        "::1",
        "::ffff:127.0.0.1",
        "fd00::42",
        "100.64.0.1",
        "198.18.0.1",
    ] {
        assert!(!allowed_ip(ip.parse().unwrap()))
    }
    let dir = tempfile::tempdir().unwrap();
    let root = WorkspaceRoot::new(dir.path()).unwrap();
    root.create("1", "Demo", true, now()).unwrap();
    let mut db = root.open("demo").unwrap();
    assert!(
        db.save_preferences(
            "x",
            Preferences {
                online: true,
                ..Default::default()
            },
            now()
        )
        .is_err()
    );
    assert!(root.open("../").is_err());
    assert_eq!(db.notifications().unwrap().len(), 1);
}

fn online(path: &std::path::Path) -> Store {
    let mut db = Store::open(path).unwrap();
    db.save_preferences(
        "online",
        Preferences {
            online: true,
            ..Default::default()
        },
        now(),
    )
    .unwrap();
    for mut s in catalog().into_iter().take(2) {
        s.enabled = true;
        db.configure_source(&format!("on-{}", s.id), s, now())
            .unwrap();
    }
    db
}
struct During<F>(F);
impl<F: Fn() -> Download> Transport for During<F> {
    fn fetch(&self, _: &Url, _: Option<&str>) -> Result<Download> {
        Ok((self.0)())
    }
}
#[test]
fn a_late_worker_cannot_replace_the_result_of_its_retry() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("expired.sqlite");
    let mut db = online(&path);
    let later = now() + chrono::Duration::seconds(95);
    let transfer = During(|| {
        let mut replacement = Store::open(&path).unwrap();
        let due = replacement.due_syncs(later).unwrap();
        assert!(due.contains(&("slow".into(), "kev".into())));
        let ok = TestHttp(RefCell::new(vec![response(200, kev())]));
        assert_eq!(
            replacement.sync("slow", "kev", later, &ok).unwrap().status,
            "done"
        );
        response(503, vec![])
    });
    let old = db.sync("slow", "kev", now(), &transfer);
    let job = db.job_log().unwrap()["jobs"][0].clone();
    assert_eq!(
        job["status"], "done",
        "stale worker overwrote a successful commit"
    );
    assert_eq!(job["attempt"], 2);
    assert_eq!(old.unwrap_err().code, "lease_expired");
    let health = &db.sources().unwrap()[0];
    assert_eq!(health.error, None);
    assert_eq!(health.last_success, Some(later));
    println!(
        "Expired attempt 1 received HTTP 503 after attempt 2 committed. Health and job remain successful."
    );
}

#[test]
fn reconfiguration_and_offline_switch_cancel_pending_transfers() {
    for offline in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("revoke.sqlite");
        let mut db = online(&path);
        let at = now() + chrono::Duration::minutes(1);
        let transfer = During(|| {
            let mut controller = Store::open(&path).unwrap();
            if offline {
                controller
                    .save_preferences("stop", Preferences::default(), at)
                    .unwrap();
            } else {
                controller
                    .configure_source("stop", catalog()[0].clone(), at)
                    .unwrap();
            }
            response(200, kev())
        });
        let outcome = db.sync("changing", "kev", now(), &transfer);
        assert_eq!(db.job_log().unwrap()["jobs"][0]["status"], "cancelled");
        assert_eq!(outcome.unwrap_err().code, "access_revoked");
        assert_eq!(db.events(&Query::default(), at).unwrap().items.len(), 0);
        let h = &db.sources().unwrap()[0];
        assert_eq!(
            (h.last_success, h.failures, h.error.as_ref()),
            (None, 0, None)
        );
        assert!(!db.due_syncs(at).unwrap().iter().any(|(_, s)| s == "kev"));
        if offline {
            db.save_preferences(
                "again",
                Preferences {
                    online: true,
                    ..Default::default()
                },
                at,
            )
            .unwrap();
        } else {
            let mut s = catalog()[0].clone();
            s.enabled = true;
            db.configure_source("again", s, at).unwrap();
        }
        assert!(db.due_syncs(at).unwrap().iter().any(|(_, s)| s == "kev"));
    }
}

#[test]
fn request_reuse_is_rejected_before_fetch_and_invalid_continuations_preserve_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = online(&dir.path().join("preflight.sqlite"));
    let unused = TestHttp(RefCell::new(vec![response(200, kev())]));
    let collision = db.sync("online", "kev", now(), &unused);
    assert_eq!(unused.0.borrow().len(), 1);
    assert_eq!(collision.unwrap_err().code, "request_conflict");
    let first=response(200,br#"{"data":[{"cve":"CVE-2099-1111","epss":"0.1","percentile":"0.2","date":"2026-11-28"}],"offset":0,"total":3}"#.to_vec());
    let http = TestHttp(RefCell::new(vec![first.clone(), first]));
    let initial = db.sync("page1", "epss", now(), &http).unwrap();
    assert_eq!(initial.status, "done");
    let second = db
        .sync("page2", "epss", initial.next.unwrap(), &http)
        .unwrap();
    assert_eq!(second.error.as_deref(), Some("invalid_cursor"));
    let h = &db.sources().unwrap()[1];
    assert_eq!(h.cursor.as_deref(), Some("1"));
    assert_eq!(h.last_success, Some(now()));
}

#[test]
fn retry_deadlines_and_four_attempt_ceiling() {
    let temp = tempfile::tempdir().unwrap();
    let mut db = online(&temp.path().join("time.sqlite"));
    let mut limited = response(429, vec![]);
    limited.retry_after = Some(10 * 86400);
    let http = TestHttp(RefCell::new(vec![
        limited,
        response(503, vec![]),
        response(503, vec![]),
        response(503, vec![]),
    ]));
    let first = db.sync("quota", "kev", now(), &http).unwrap();
    let mut time = first.next.unwrap();
    assert!(time >= now() + chrono::Duration::days(10));
    assert_eq!(
        db.sync("quota", "kev", time - chrono::Duration::seconds(1), &http)
            .unwrap()
            .status,
        "retry"
    );
    for attempt in 2..=4 {
        let result = db.sync("quota", "kev", time, &http).unwrap();
        if attempt < 4 {
            time = result.next.unwrap();
        } else {
            assert_eq!(result.status, "failed");
        }
    }
    assert!(
        !db.due_syncs(time + chrono::Duration::days(3))
            .unwrap()
            .iter()
            .any(|(_, s)| s == "kev")
    );
    assert_eq!(db.job_log().unwrap()["jobs"][0]["attempt"], 4);
    assert!(http.0.borrow().is_empty());
}

#[test]
fn offline_import_does_not_reset_health_or_retry_limits_or_change_earlier_coverage() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = online(&dir.path().join("local.sqlite"));
    let initial = now();
    let failed = initial + chrono::Duration::minutes(1);
    let manual = failed + chrono::Duration::seconds(10);
    let http = TestHttp(RefCell::new(vec![
        response(200, kev()),
        response(429, vec![]),
        response(200, kev()),
    ]));
    db.sync("real", "kev", initial, &http).unwrap();
    let due = db
        .sync("limited", "kev", failed, &http)
        .unwrap()
        .next
        .unwrap();
    let before = db.sources().unwrap().remove(0);
    let parsed = parse_feed("kev", &kev(), manual).unwrap();
    db.ingest("local", "kev", &parsed.batch, manual).unwrap();
    let after = db.sources().unwrap().remove(0);
    assert_eq!(after.last_success, Some(initial));
    assert_eq!(after.cursor, before.cursor);
    assert_eq!(after.next_due, Some(due));
    assert_eq!(after.isolated, before.isolated);
    assert_eq!(after.error.as_deref(), Some("rate_limited"));
    let mut edited = after.config;
    edited.interval_minutes += 1;
    db.configure_source("adjust", edited, manual).unwrap();
    assert_eq!(
        db.sync("early", "kev", manual, &http).unwrap_err().code,
        "rate_limited"
    );
    assert_eq!(http.0.borrow().len(), 1);
    db.sync("again", "kev", due, &http).unwrap();
    let replay = |at| {
        db.events(
            &Query {
                as_of: Some(at),
                ..Default::default()
            },
            due,
        )
        .unwrap()
    };
    assert_eq!(replay(initial - chrono::Duration::seconds(1)).coverage, 0);
    assert!(!replay(initial).stale);
    assert!(replay(manual).stale);
    assert!(!replay(due).stale);
    assert_eq!(replay(due).coverage, 1);
}

#[test]
fn source_picker_uses_observed_publishers_instead_of_directory_entries() {
    let mut db = Store::open(std::path::Path::new(":memory:")).unwrap();
    let first = now();
    let second = first + chrono::Duration::hours(1);
    for (publisher, at) in [("Green", first), ("Orange", second)] {
        let parsed = parse_feed(
            "vendor",
            &serde_json::to_vec(&json!({
                "publisher":publisher,"id":"LAB-17","title":"Common issue","text":"Read guidance",
                "product":publisher
            }))
            .unwrap(),
            at,
        )
        .unwrap();
        db.ingest(publisher, "vendor", &parsed.batch, at).unwrap();
    }
    assert!(
        db.event_sources(first - chrono::Duration::seconds(1), true)
            .unwrap()
            .is_empty()
    );
    let old = db.event_sources(first, true).unwrap();
    assert_eq!(old.len(), 1);
    assert_eq!(old[0].id, "vendor/Green");
    assert_eq!(db.event_sources(second, false).unwrap().len(), 2);
    let filtered = db
        .events(
            &Query {
                source: old[0].id.clone(),
                q: "Common".into(),
                ..Default::default()
            },
            second,
        )
        .unwrap();
    assert_eq!(filtered.items.len(), 1);
    assert_eq!(filtered.items[0].id, "Green/LAB-17");
}

#[test]
fn github_403_requires_an_explicit_delay_to_block_a_manual_retry() {
    let mut db = online(std::path::Path::new(":memory:"));
    let mut source = catalog().into_iter().find(|s| s.id == "ghsa").unwrap();
    source.enabled = true;
    db.configure_source("github", source, now()).unwrap();
    let mut denied = response(403, vec![]);
    denied.retry_after = None;
    let http = TestHttp(RefCell::new(vec![
        response(403, vec![]),
        denied,
        response(403, vec![]),
    ]));
    let first = db.sync("first", "ghsa", now(), &http).unwrap();
    assert_eq!(first.error.as_deref(), Some("rate_limited"));
    let next = first.next.unwrap();
    assert!(next >= now() + chrono::Duration::seconds(120));
    assert_eq!(
        db.sync("blocked", "ghsa", now(), &http).unwrap_err().code,
        "rate_limited"
    );
    assert_eq!(http.0.borrow().len(), 2);
    // Once due, only the original queued job may claim this retry.
    assert_eq!(
        db.sync("extra", "ghsa", next, &http).unwrap_err().code,
        "busy"
    );
    let later = db.sync("first", "ghsa", next, &http).unwrap();
    assert_eq!(later.error.as_deref(), Some("access_denied"));
    let other = db.sync("other", "kev", now(), &http).unwrap();
    assert_eq!(other.error.as_deref(), Some("access_denied"));
    assert!(http.0.borrow().is_empty());
}

#[test]
fn invalid_retry_delay_does_not_escape_to_the_persistent_scheduler() {
    let mut cfg = catalog().into_iter().find(|s| s.id == "ghsa").unwrap();
    cfg.enabled = true;
    let mut invalid = response(403, vec![]);
    invalid.retry_after = Some(u64::MAX);
    let http = TestHttp(RefCell::new(vec![invalid]));
    let mut delay = 120;
    let error = collect_page(&cfg, None, None, now(), &http, &mut delay)
        .err()
        .unwrap();
    assert_eq!(error.code, "invalid_retry_after");
    assert_eq!(delay, 0);
}
