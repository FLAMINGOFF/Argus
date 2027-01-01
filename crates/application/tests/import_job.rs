use argus_application::*;
use argus_domain::Time;
use std::{
    fmt::Write,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

#[test]
fn cancel_while_recomputing_then_retry_without_partial_rows() {
    let temp = tempfile::tempdir().unwrap();
    let t: Time = "2026-12-31T00:00:00Z".parse().unwrap();
    let root = WorkspaceRoot::new(temp.path()).unwrap();
    let w = root.create("test", "safe", false, t).unwrap();
    let mut store = root.open(&w.id).unwrap();
    let mut docs = offline_example().unwrap();
    let first = docs.articles[0].clone();
    docs.components.clear();
    docs.articles.clear();
    let mut csv = String::from("asset,product,platform,version,collected_at,coverage\n");
    for n in 1..=800 {
        let mut doc = first.clone();
        doc.event_id = format!("event-{n}");
        doc.external_id = doc.event_id.clone();
        doc.evidence_id = format!("revision-{n}");
        doc.product = format!("batch-{n}");
        for rule in &mut doc.rules {
            rule.package.clear();
        }
        docs.articles.push(doc);
        writeln!(
            csv,
            "Node-{n},batch-{n},macos,4.8.2,2026-12-30T00:00:00Z,complete"
        )
        .unwrap();
    }
    store.ingest("initial", "sample", &docs, t).unwrap();
    let edges = store.edge_count().unwrap();
    let cache = Arc::new(Previews::default());
    let p = cache
        .preview(
            &store,
            &ImportOptions {
                format: "device_csv".to_owned(),
                input: Some(csv),
                ..Default::default()
            },
            None,
            t,
        )
        .unwrap();
    assert_eq!(p.components, 800);
    assert!(cache.status("another", &p.id).is_err());
    assert!(cache.cancel("another", &p.id, "import-1").is_err());
    let writer = |attempt: &'static str| {
        let handle = cache.clone();
        let id = p.id.clone();
        let digest = p.hash.clone();
        let mut db = root.open(&w.id).unwrap();
        thread::spawn(move || handle.commit(&mut db, attempt, &id, &digest, t))
    };
    let wait = |phase: &str| {
        let start = Instant::now();
        loop {
            let status = cache.status(&w.id, &p.id).unwrap();
            if status.phase == phase && status.completed > 0 {
                return status;
            }
            assert!(
                start.elapsed() < Duration::from_secs(15),
                "unexpected phase {status:?}"
            );
            thread::yield_now();
        }
    };
    let first = writer("import-1");
    let progress = wait("recomputing");
    assert_eq!(progress.total, 800);
    assert!(!cache.cancel(&w.id, &p.id, "stale").unwrap());
    assert!(cache.cancel(&w.id, &p.id, "import-1").unwrap());
    assert_eq!(first.join().unwrap().unwrap_err().code, "cancelled");
    assert_eq!(cache.status(&w.id, &p.id).unwrap().phase, "cancelled");
    assert!(store.inventory(t, "", 0).unwrap().is_empty());
    assert!(store.tasks(1).unwrap().is_empty());
    assert!(store.notifications().unwrap().is_empty());
    assert_eq!(store.edge_count().unwrap(), edges);
    let next = writer("import-2");
    wait("writing");
    assert!(!cache.cancel(&w.id, &p.id, "import-1").unwrap());
    let stats = next.join().unwrap().unwrap();
    assert_eq!((stats.components, stats.events), (800, 800));
    assert_eq!(cache.status(&w.id, &p.id).unwrap().phase, "done");
    assert!(!cache.cancel(&w.id, &p.id, "import-2").unwrap());
    assert_eq!(
        stats,
        cache
            .commit(&mut store, "import-2", &p.id, &p.hash, t)
            .unwrap()
    );
    assert_eq!(store.tasks(1000).unwrap().len(), 800);
    println!(
        "cancelled at {}/800, unchanged graph and zero new rows. Retry committed 800 instances and 800 tasks exactly once.",
        progress.completed
    );
}
