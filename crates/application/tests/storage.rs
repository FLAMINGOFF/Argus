use argus_application::*;
use argus_domain::*;
use serde_json::{Value, json};
use tempfile::tempdir;

fn at(t: &str) -> Time {
    t.parse().unwrap()
}
fn now() -> Time {
    at("2026-12-30T12:00:00+11:00")
}
fn sample() -> Batch {
    parse_stream(
        &serde_json::from_str::<Value>(include_str!("../../../examples/offline.json")).unwrap(),
    )
    .unwrap()
}
#[test]
fn persist_search_dedupe_and_reactivate() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("local.db");
    let mut store = Store::open(&path).unwrap();
    let all = sample();
    let mut input = all.clone();
    input.articles.reverse();
    let first = store.ingest("import-1", "offline", &input, now()).unwrap();
    assert_eq!((first.added, first.components), (5, 4));
    assert_eq!(
        store.ingest("import-1", "offline", &input, now()).unwrap(),
        first
    );
    assert_eq!(
        store
            .ingest("import-1", "offline", &Batch::default(), now())
            .unwrap_err()
            .code,
        "request_conflict"
    );
    assert_eq!(
        store
            .ingest("import-2", "offline", &input, now())
            .unwrap()
            .added,
        0
    );
    let mut copy = all.articles[0].clone();
    copy.evidence_id = "same".into();
    copy.text = format!("  {}   ", copy.text);
    assert_eq!(
        store
            .ingest(
                "import-3",
                "offline",
                &Batch {
                    articles: vec![copy],
                    components: vec![]
                },
                now()
            )
            .unwrap()
            .added,
        0
    );
    drop(store);
    let store = Store::open(&path).unwrap();
    let event = store.detail("SC-042", now(), false).unwrap();
    assert_eq!(event.articles.len(), 5);
    assert_eq!(event.frame.alerts.len(), 1);
    assert_eq!(store.notifications().unwrap().len(), 1);
    let brief = store
        .detail("SC-042", at("2026-12-29T08:27:00+11:00"), false)
        .unwrap();
    assert_eq!(brief.frame.events[0].reprints, 3);
    assert_eq!(brief.frame.events[0].current, "adv-v1");
    assert_eq!(brief.articles.len(), 4);
    assert_eq!(store.notifications().unwrap().len(), 1);
    for q in ["星橙", "SC-042", "Windows 客户端", "macOS"] {
        let page = store
            .events(
                &Query {
                    q: q.into(),
                    ..Default::default()
                },
                now(),
            )
            .unwrap();
        assert_eq!(page.items.len(), 1);
    }
    let query = Query {
        q: "星橙".into(),
        source: "vendor".into(),
        product: "星橙云盘".into(),
        ..Default::default()
    };
    assert_eq!(store.events(&query, now()).unwrap().items.len(), 1);
    assert!(
        store
            .events(
                &Query {
                    source: "unknown".into(),
                    ..query
                },
                now()
            )
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(
        json!(store.notifications().unwrap())
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn transaction_failure_rolls_back_input_and_cursor() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("restart.db");
    let mut store = Store::open(&path).unwrap();
    let input = sample();
    let mut bad = input.clone();
    let mut conflicting = bad.articles[0].clone();
    conflicting.text.push('!');
    bad.articles.push(conflicting);
    assert!(store.ingest("run-a", "offline", &bad, now()).is_err());
    drop(store);
    let mut store = Store::open(&path).unwrap();
    assert!(
        store
            .events(&Query::default(), now())
            .unwrap()
            .items
            .is_empty()
    );
    assert!(store.notifications().unwrap().is_empty());
    let successful = store.ingest("run-a", "offline", &input, now()).unwrap();
    assert_eq!(successful.added, 5);
    let mut other = Store::open(&dir.path().join("other.db")).unwrap();
    assert!(
        other
            .events(&Query::default(), now())
            .unwrap()
            .items
            .is_empty()
    );
    other.ingest("run-a", "offline", &input, now()).unwrap();
    let mut second = input.articles[0].clone();
    second.event_id = "different".into();
    second.external_id = "Z".into();
    second.product = "Z".into();
    second.evidence_id = "z".into();
    store
        .ingest(
            "run-b",
            "offline",
            &Batch {
                articles: vec![second],
                components: vec![],
            },
            now(),
        )
        .unwrap();
    assert_eq!(
        store.events(&Query::default(), now()).unwrap().items.len(),
        2
    );
    assert_eq!(
        other.events(&Query::default(), now()).unwrap().items.len(),
        1
    );
}

#[test]
fn controlled_preview_and_pagination() {
    let dir = tempdir().unwrap();
    let mut a = Store::open(&dir.path().join("a.db")).unwrap();
    let mut b = Store::open(&dir.path().join("b.db")).unwrap();
    let file = dir.path().join("fixture.json");
    let bytes = include_bytes!("../../../examples/offline.json");
    std::fs::write(&file, bytes).unwrap();
    let previews = Previews::default();
    let opts = ImportOptions {
        format: "stream".into(),
        ..Default::default()
    };
    let p = previews
        .preview(&a, &opts, Some(file.clone()), now())
        .unwrap();
    assert!(
        previews
            .commit(&mut b, "import", &p.id, &p.hash, now())
            .is_err()
    );
    std::fs::write(&file, b"{}").unwrap();
    assert_eq!(
        previews
            .commit(&mut a, "import", &p.id, &p.hash, now())
            .unwrap_err()
            .code,
        "file_changed"
    );
    std::fs::write(&file, bytes).unwrap();
    assert_eq!(
        previews
            .commit(&mut a, "import", &p.id, &p.hash, now())
            .unwrap()
            .added,
        5
    );
    let mut more = Batch::default();
    for n in 0..52 {
        let mut v = sample().articles[0].clone();
        v.product = format!("test{n}");
        v.event_id = format!("Event-{n}");
        v.evidence_id = v.event_id.clone();
        v.external_id = v.event_id.clone();
        v.title = "common title".into();
        more.articles.push(v);
    }
    a.ingest("m", "vendor", &more, now()).unwrap();
    let query = Query {
        q: "common title".into(),
        limit: Some(50),
        ..Default::default()
    };
    let page = a.events(&query, now()).unwrap();
    assert_eq!(page.items.len(), 50);
    let next = Query {
        cursor: page.next,
        ..query
    };
    assert_eq!(a.events(&next, now()).unwrap().items.len(), 2);
    assert_eq!(b.events(&next, now()).unwrap_err().code, "stale_cursor");
    assert_eq!(
        a.events(
            &Query {
                q: "different".into(),
                ..next
            },
            now()
        )
        .unwrap_err()
        .code,
        "stale_cursor"
    );
    assert!(
        String::from_utf8(
            issues_csv(&[Issue {
                row: 1,
                code: "=SUM(1)".into()
            }])
            .unwrap()
        )
        .unwrap()
        .contains("'=SUM")
    );
}
#[test]
fn history_rejects_writes() {
    struct Test;
    impl Host for Test {}
    let dir = tempdir().unwrap();
    let root = WorkspaceRoot::new(dir.path()).unwrap();
    root.create("1", "Demo", true, now()).unwrap();
    let app = Desktop::new(root, std::sync::Arc::new(Test));
    let req=serde_json::from_value(json!({"op":"rebuild","workspace":"demo","as_of":"2026-12-28T08:30:00+11:00","request_id":"no"})).unwrap();
    assert_eq!(app.execute(req).unwrap_err().code, "read_only");
}

#[test]
fn one_and_two_character_pages_match_exhaustive_revision_search() {
    let dir = tempdir().unwrap();
    let mut db = Store::open(&dir.path().join("search.db")).unwrap();
    let first = sample().articles[0].clone();
    let first_time = first.observed_at;
    let mut batch = Batch::default();
    for n in 0..137 {
        let mut item = first.clone();
        item.event_id = format!("UNRELATED-{n:04}");
        item.external_id = item.event_id.clone();
        item.evidence_id = format!("ref-{n:04}-1");
        item.source = "only-publisher".into();
        item.observed_at = first_time + chrono::Duration::minutes(n / 7);
        item.title = "维护 % Ab".into();
        item.text = if n == 1 || n == 118 {
            "稀少".into()
        } else {
            "同名".into()
        };
        item.rules.clear();
        item.aliases.clear();
        batch.articles.push(item.clone());
        if n % 3 == 0 {
            item.revision += 1;
            item.evidence_id = format!("ref-{n:04}-2");
            item.text = "变更".into();
            item.title = "新文".into();
            item.observed_at += chrono::Duration::seconds(1);
            batch.articles.push(item);
        }
    }
    db.ingest("short-load", "fixture", &batch, now()).unwrap();
    for (needle, expected) in [
        (" 维护 ", 137),
        ("%", 137),
        ("aB", 137),
        ("变", 46),
        ("稀少", 2),
        ("无", 0),
    ] {
        for oldest in [false, true] {
            let mut actual = Query {
                q: needle.into(),
                limit: Some(9),
                oldest,
                ..Default::default()
            };
            let mut reference = Query {
                source: "only-publisher".into(),
                ..actual.clone()
            };
            let mut count = 0;
            loop {
                let fast = db.events(&actual, now()).unwrap();
                let full = db.events(&reference, now()).unwrap();
                assert_eq!(
                    fast.items, full.items,
                    "{needle}, oldest={oldest}, page begins at {count}"
                );
                assert_eq!(fast.next.is_some(), full.next.is_some());
                count += fast.items.len();
                assert!(count <= expected);
                actual.cursor = fast.next;
                reference.cursor = full.next;
                if actual.cursor.is_none() {
                    break;
                }
            }
            assert_eq!(count, expected);
        }
    }
    let topic = Query {
        topic: "维护".into(),
        limit: Some(7),
        ..Default::default()
    };
    assert_eq!(db.events(&topic, now()).unwrap().items.len(), 7);
    let mixed = Query {
        q: "变".into(),
        ..topic
    };
    // "维护" and "变" are on different revisions. Neither qualifies on its own.
    assert!(db.events(&mixed, now()).unwrap().items.is_empty());
    let past = Query {
        q: "变".into(),
        as_of: Some(first_time),
        ..Default::default()
    };
    assert!(db.events(&past, now()).unwrap().items.is_empty());
    let too_long = Query {
        q: format!("{}变", " ".repeat(512)),
        ..Default::default()
    };
    assert_eq!(
        db.events(&too_long, now()).unwrap_err().code,
        "invalid_query"
    );
}
