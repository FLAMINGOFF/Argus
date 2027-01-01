use argus_application::*;
use argus_domain::*;
use chrono::Duration;
use rusqlite::Connection;
use std::collections::BTreeSet;
use tempfile::tempdir;

#[test]
fn window_counts_closure_once_and_exposes_gaps_and_untraceable_inputs() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("cases.sqlite");
    let mut db = Store::open(&path).unwrap();
    let end = demo_clock().unwrap();
    assert_eq!(db.metrics(0, end).unwrap_err().code, "invalid_query");
    let empty = db.metrics(30, end).unwrap();
    assert_eq!(
        (
            empty.assessments,
            empty.tasks,
            empty.covered,
            empty.median_seconds
        ),
        (0, 0, 0, None)
    );
    let batch = offline_example().unwrap();
    db.ingest("seed", "local", &batch, end).unwrap();
    db.ingest("retry", "local", &batch, end).unwrap();
    let before = db.metrics(7, end - Duration::minutes(1)).unwrap();
    assert_eq!((before.closures, before.median_seconds), (0, None));
    let m = db.metrics(7, end).unwrap();
    assert_eq!(
        (m.tasks, m.unknown, m.alerts, m.repeated, m.covered),
        (2, 0, 1, 0, 1)
    );
    assert!(m.assessments >= 4);
    assert_eq!(m.assessments, m.traceable);
    assert_eq!(
        (m.closures, m.missing_duration, m.median_seconds),
        (1, 0, Some(22200))
    );
    let after = db.metrics(1, end + Duration::days(1)).unwrap();
    assert_eq!(
        (after.assessments, after.closures, after.alerts, after.tasks),
        (0, 0, 0, 2)
    );
    // Simulate a legacy duplicate with a different primary key and a broken
    // evidence reference. The ratios cannot just rely on the unique index.
    let c = Connection::open(&path).unwrap();
    c.execute_batch("INSERT INTO notification(key,task_id,channel,at,body,event_id)
        SELECT 'legacy',task_id,channel,at,json_set(body,'$.key','legacy'),event_id FROM notification LIMIT 1;
        UPDATE assessment SET body=json_set(body,'$.inventory_ref','not-saved')
        WHERE rowid=(SELECT min(rowid) FROM assessment);").unwrap();
    let broken = db.metrics(7, end).unwrap();
    assert_eq!((broken.alerts, broken.repeated), (2, 1));
    assert_eq!(broken.traceable + 1, broken.assessments);
    db.rebuild("rebuild", end).unwrap();
    let restored = db.metrics(7, end).unwrap();
    assert_eq!(
        (restored.traceable, restored.alerts, restored.repeated),
        (m.traceable, 2, 1)
    );
    println!(
        "SC-042 {} assessments traced, 1 verified in 22200 s. Broken reference and duplicate detected independently.",
        m.traceable
    );
}

#[test]
fn unknowns_are_current_even_without_new_assessments() {
    let dir = tempdir().unwrap();
    let mut db = Store::open(&dir.path().join("unknown.sqlite")).unwrap();
    let mut batch = offline_example().unwrap();
    for c in &mut batch.components {
        if c.platform == "macos" {
            c.version = None;
        }
    }
    let end = demo_clock().unwrap();
    db.ingest("seed", "local", &batch, end).unwrap();
    let m = db.metrics(7, end + Duration::days(14)).unwrap();
    assert_eq!(
        (
            m.assessments,
            m.covered,
            m.tasks,
            m.unknown,
            m.missing_version
        ),
        (0, 0, 2, 1, 1)
    );
    assert!(m.median_seconds.is_none());
}

#[test]
fn older_alerts_are_addressable_and_reads_do_not_change_business_state() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("alerts.sqlite");
    let mut db = Store::open(&path).unwrap();
    let end = demo_clock().unwrap();
    let mut batch = offline_example().unwrap();
    let mac = batch
        .components
        .iter()
        .find(|c| c.platform == "macos" && c.snapshot == "inv-1")
        .unwrap()
        .clone();
    batch.components = (0..221)
        .map(|i| Component {
            asset: format!("Device {i}"),
            ..mac.clone()
        })
        .collect();
    db.ingest("seed", "local", &batch, end).unwrap();
    let tasks = db.tasks(500).unwrap();
    assert_eq!(tasks.len(), 221);
    let mut all = BTreeSet::new();
    let mut page = db.inbox(None, end).unwrap();
    assert_eq!(page.items.len(), 50);
    let key = page.items[0].alert.key.clone();
    assert_eq!(
        db.mark_read("invalid", &[key.clone(), "missing".to_owned()], end)
            .unwrap_err()
            .code,
        "not_found"
    );
    assert!(!db.inbox(None, end).unwrap().items[0].read);
    assert_eq!(
        db.mark_read("first", std::slice::from_ref(&key), end)
            .unwrap(),
        1
    );
    assert_eq!(
        db.mark_read("first", std::slice::from_ref(&key), end)
            .unwrap(),
        1
    );
    assert_eq!(
        db.mark_read("second", std::slice::from_ref(&key), end)
            .unwrap(),
        0
    );
    assert_eq!(
        db.mark_read("first", &["another".to_owned()], end)
            .unwrap_err()
            .code,
        "request_conflict"
    );
    loop {
        for row in page.items {
            assert!(all.insert(row.alert.key));
            assert_eq!(row.event_id.as_deref(), Some("SC-042"));
            assert!(tasks.iter().any(|t| t.id == row.alert.task_id));
        }
        let Some(cursor) = page.next else {
            break;
        };
        page = db.inbox(Some(&cursor), end).unwrap();
    }
    assert_eq!(all.len(), 221);
    drop(db);
    let db = Store::open(&path).unwrap();
    assert!(db.inbox(None, end).unwrap().items[0].read);
    assert!(
        db.inbox(None, end - Duration::days(1))
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(db.tasks(500).unwrap(), tasks);
}
