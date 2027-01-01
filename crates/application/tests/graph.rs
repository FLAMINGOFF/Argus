use argus_application::*;
use argus_domain::*;
use chrono::Duration;
use std::{collections::HashSet, path::Path};
use tempfile::tempdir;

fn t(s: &str) -> Time {
    s.parse().unwrap()
}
fn now() -> Time {
    t("2026-12-30T08:00:01+11:00")
}
fn view(id: &str) -> GraphQuery {
    GraphQuery {
        event_id: id.into(),
        ..Default::default()
    }
}
fn load() -> Store {
    let mut db = Store::open(Path::new(":memory:")).unwrap();
    db.ingest("run", "stream", &offline_example().unwrap(), now())
        .unwrap();
    db
}
#[test]
fn checkpoints_late_acquisition_snapshot_and_appendix() {
    let mut db = load();
    let q = view("SC-042");
    let at = t("2026-12-29T08:27:00+11:00");
    let alerts = db.notifications().unwrap();
    for (clock, count, state) in [
        ("2026-12-28T09:00:00+11:00", 1, State::Unaffected),
        ("2026-12-28T11:20:00+11:00", 4, State::Unaffected),
        ("2026-12-29T08:27:00+11:00", 4, State::Unaffected),
        ("2026-12-29T08:30:00+11:00", 5, State::Reopened),
        ("2026-12-29T14:40:00+11:00", 5, State::Verified),
    ] {
        let time = t(clock);
        let d = db.detail(&q.event_id, time, false).unwrap();
        assert_eq!(d.articles.len(), count);
        assert_eq!(
            d.frame
                .tasks
                .iter()
                .find(|r| r.platform == "macos")
                .unwrap()
                .state,
            state
        );
        let g = db.graph(&q, Some(time), now()).unwrap();
        assert!(
            g.edges
                .iter()
                .all(|e| e.validate() && e.observed_at <= time)
        );
        if time <= at {
            assert!(!serde_json::to_string(&g).unwrap().contains("adv-v2"));
            assert!(!serde_json::to_string(&d).unwrap().contains("4.8.4"));
            assert!(g.edges.iter().all(|e| e.valid_until.is_none()));
        }
        assert_eq!(
            g.edges
                .iter()
                .filter(|e| e.relation == Relation::AppliesTo)
                .count(),
            usize::from(state == State::Reopened)
        );
    }
    let old = db.generate("daily", ReportKind::Daily, at, now()).unwrap();
    assert!(old.body.sources.iter().any(|s| s.reference == "adv-v1"));
    let span = Interval {
        event_id: q.event_id.clone(),
        from: at,
        to: at + Duration::minutes(3),
        current_rules: false,
    };
    let diff = db.compare(&span, now()).unwrap();
    assert_eq!(diff.added, ["adv-v2"]);
    assert_eq!((diff.tasks.len(), diff.reference_only), (1, 1));
    assert!(diff.changes.iter().any(|x| x.field == "rules"));
    assert!(
        diff.tasks
            .iter()
            .any(|x| x.after.as_ref().unwrap().state == State::Reopened)
    );
    let new = db.add_difference("append", &old.id, &span, now()).unwrap();
    assert_eq!(old.revision + 1, new.revision);
    assert_eq!(old, db.report(&old.id).unwrap());
    assert_eq!(
        new,
        db.add_difference("append-b", &old.id, &span, now())
            .unwrap()
    );
    let rev = GraphQuery {
        focus: Node::revision("adv-v1").id,
        ..q
    };
    let edges = db.graph(&rev, None, now()).unwrap().edges;
    assert!(
        edges
            .iter()
            .any(|e| e.from.kind == NodeKind::Report && e.reference == "adv-v1")
    );
    let newest = edges
        .iter()
        .find(|e| e.relation == Relation::Supersedes)
        .unwrap();
    assert_eq!(newest.valid_from, Some(t("2026-12-29T08:25:00+11:00")));
    assert_eq!(newest.observed_at, t("2026-12-29T08:30:00+11:00"));
    assert_eq!(alerts, db.notifications().unwrap());
}
#[test]
fn two_projects_one_exposed_version_and_candidate() {
    let mut b = offline_example().unwrap();
    b.articles.truncate(1);
    b.components.truncate(2);
    let a = &mut b.articles[0];
    a.related.push("CVE-2099-0101".into());
    a.aliases.push("AC-11".into());
    let mut db = Store::open(Path::new(":memory:")).unwrap();
    for (n, c) in b.components.iter_mut().enumerate() {
        c.platform = "macos".into();
        c.scope = "source".into();
        c.asset = format!("project-{n}");
        c.version = Some(format!("4.8.{}", n + 2));
    }
    db.ingest("in", "stream", &b, now()).unwrap();
    let q = view("SC-042");
    let page = db.graph(&q, None, now()).unwrap();
    let risks: Vec<_> = page
        .edges
        .iter()
        .filter(|e| e.relation == Relation::AppliesTo)
        .collect();
    assert_eq!(risks.len(), 1);
    assert_eq!(risks[0].asset.as_deref(), Some("project-0"));
    assert_eq!(risks[0].input_refs, ["adv-v1", "inv-1"]);
    assert_eq!(risks[0].rule_version.as_deref(), Some(RULE_VERSION));
    assert!(
        page.edges
            .iter()
            .any(|e| e.relation == Relation::Mentions && e.status == EvidenceState::Candidate)
    );
    let pkg = page
        .edges
        .iter()
        .find(|e| e.relation == Relation::Involves)
        .unwrap()
        .to
        .clone();
    let mut family = GraphQuery { focus: pkg.id, ..q };
    for frame in [None, Some(now())] {
        let g = db.graph(&family, frame, now()).unwrap();
        assert_eq!(
            g.edges
                .iter()
                .filter(|e| e.relation == Relation::Uses)
                .count(),
            2
        );
        assert_eq!(
            g.edges
                .iter()
                .filter(|e| e.relation == Relation::HasVersion)
                .count(),
            2
        );
    }
    family.asset = "project-1".into();
    for frame in [None, Some(now())] {
        let g = db.graph(&family, frame, now()).unwrap();
        assert_eq!(
            g.edges
                .iter()
                .filter(|e| e.relation == Relation::Uses)
                .count(),
            1
        );
        assert!(!g.nodes.iter().any(|n| n.key == "project-0"));
    }
    assert!(!Relation::AppliesTo.accepts(NodeKind::Revision, NodeKind::Asset));
}
#[test]
fn withdrawal_respects_known_time_and_retains_older_references() {
    let mut db = load();
    let mut article = offline_example().unwrap().articles.pop().unwrap();
    article.revision += 1;
    article.withdrawn = true;
    article.evidence_id = "withdraw".into();
    article.observed_at = now();
    article.published_at = Some(now() - Duration::minutes(2));
    db.ingest(
        "withdrawal",
        "stream",
        &Batch {
            articles: vec![article],
            components: vec![],
        },
        now(),
    )
    .unwrap();
    let q = view("SC-042");
    let old = db
        .graph(&q, Some(now() - Duration::minutes(1)), now())
        .unwrap();
    let latest = db.graph(&q, None, now()).unwrap();
    assert!(
        old.edges
            .iter()
            .any(|e| e.reference == "adv-v2" && e.status == EvidenceState::Confirmed)
    );
    assert!(
        latest
            .edges
            .iter()
            .any(|e| e.reference == "adv-v2" && e.status == EvidenceState::Withdrawn)
    );
    assert!(
        latest
            .edges
            .iter()
            .all(|e| e.relation != Relation::AppliesTo)
    );
    assert!(
        db.tasks(10)
            .unwrap()
            .iter()
            .all(|t| t.applicability == Applicability::Withdrawn)
    );
    let cmp = db
        .compare(
            &Interval {
                event_id: q.event_id,
                from: now() - Duration::hours(1),
                to: now(),
                current_rules: false,
            },
            now(),
        )
        .unwrap();
    assert_eq!(cmp.withdrawn, ["withdraw"]);
}
#[test]
fn bounded_expansion_no_infinite_cycles_and_cursor_binding() {
    let mut db = Store::open(Path::new(":memory:")).unwrap();
    let mut b = offline_example().unwrap();
    let copy = b.articles[1].clone();
    for n in 0..322 {
        let mut a = copy.clone();
        a.source = format!("mock-{n}");
        a.evidence_id = format!("copy-n-{n}");
        b.articles.push(a);
    }
    db.ingest("in", "stream", &b, now()).unwrap();
    let mut q = view("SC-042");
    let mut seen = HashSet::new();
    let mut pages = 0;
    loop {
        let g = db.graph(&q, None, now()).unwrap();
        pages += 1;
        assert!(g.edges.len() <= 240 && g.nodes.len() <= 120 && g.duplicate_nodes > 0);
        assert!(pages < 8);
        for e in g.edges {
            assert!(seen.insert(e.id));
        }
        if let Some(cursor) = g.next {
            assert_eq!(g.truncated.as_deref(), Some("node_limit"));
            q.cursor = Some(cursor);
            let altered = GraphQuery {
                compact: true,
                ..q.clone()
            };
            assert_eq!(
                db.graph(&altered, None, now()).unwrap_err().code,
                "stale_cursor"
            );
        } else {
            break;
        }
    }
    assert!(pages >= 3 && seen.len() > 322);
    let compact = GraphQuery {
        compact: true,
        ..view("SC-042")
    };
    assert!(
        db.graph(&compact, None, now())
            .unwrap()
            .edges
            .iter()
            .any(|e| e.relation == Relation::Supports)
    );
    assert!(
        db.graph(&compact, None, now())
            .unwrap()
            .edges
            .iter()
            .all(Edge::brief)
    );
}
#[test]
fn rebuild_lost_projections_preserves_evidence_and_notifications() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("local.sqlite");
    let mut db = Store::open(&path).unwrap();
    db.ingest("seed", "stream", &offline_example().unwrap(), now())
        .unwrap();
    let g = view("SC-042");
    let before = db.graph(&g, None, now()).unwrap();
    let query = Query {
        q: "星橙云盘".into(),
        ..Default::default()
    };
    let results = db.events(&query, now()).unwrap();
    let alerts = db.notifications().unwrap();
    let body = db.detail("SC-042", now(), false).unwrap().articles;
    let count = db.edge_count().unwrap();
    drop(db);
    let disposable = rusqlite::Connection::open(&path).unwrap();
    disposable.execute_batch("DELETE FROM edge;DELETE FROM search;DELETE FROM event_ref;DELETE FROM event_view;DELETE FROM task;DELETE FROM assessment;DELETE FROM affected_product;").unwrap();
    drop(disposable);
    let mut db = Store::open(&path).unwrap();
    assert_eq!(db.edge_count().unwrap(), 0);
    db.rebuild("repair", now()).unwrap();
    assert_eq!(db.graph(&g, None, now()).unwrap(), before);
    assert_eq!(db.edge_count().unwrap(), count);
    assert_eq!(db.events(&query, now()).unwrap().items, results.items);
    assert_eq!(db.notifications().unwrap(), alerts);
    assert_eq!(db.detail("SC-042", now(), false).unwrap().articles, body);
}
#[test]
fn utc_equivalence_and_daylight_fold_round_trip() {
    let early = t("2026-04-05T02:05:00+11:00");
    let late = t("2026-04-05T02:05:00+10:00");
    assert_eq!(early, t("2026-04-04T15:05:00Z"));
    let mut b = offline_example().unwrap();
    b.articles.retain(|a| a.kind == Kind::Advisory);
    b.components.clear();
    for (a, at) in b.articles.iter_mut().zip([early, late]) {
        a.observed_at = at;
        a.published_at = Some(at)
    }
    b.articles.reverse();
    let mut db = Store::open(Path::new(":memory:")).unwrap();
    db.ingest("fold", "stream", &b, now()).unwrap();
    let cmp = db
        .compare(
            &Interval {
                event_id: "SC-042".into(),
                from: early,
                to: late,
                current_rules: false,
            },
            now(),
        )
        .unwrap();
    assert_eq!(cmp.before.as_ref().unwrap().current, "adv-v1");
    assert_eq!(cmp.after.as_ref().unwrap().current, "adv-v2");
    let json = serde_json::to_string(&cmp).unwrap();
    let read: Difference = serde_json::from_str(&json).unwrap();
    assert_eq!(read.to - read.from, Duration::hours(1));
    assert!(json.contains("+11:00") && json.contains("+10:00"));
}
