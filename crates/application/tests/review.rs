use argus_application::*;
use argus_domain::*;
use chrono::Duration;
use std::path::Path;
fn now() -> Time {
    "2026-12-30T08:00:00+11:00".parse().unwrap()
}
fn first() -> Store {
    let mut db = Store::open(Path::new(":memory:")).unwrap();
    let mut b = offline_example().unwrap();
    b.components.truncate(2);
    db.ingest("first", "stream", &b, now()).unwrap();
    db
}
fn study() -> Article {
    let mut a = offline_example().unwrap().articles.remove(0);
    a.source = "reviewer".into();
    a.external_id = "CLOUD-93".into();
    a.event_id = "CLOUD-93".into();
    a.kind = Kind::Independent;
    a.evidence_id = "external-a".into();
    a.text = "macOS desktops fixed in 4.8.3".into();
    a.observed_at = now();
    a.published_at = Some(now() - Duration::hours(3));
    a.rules.retain(|r| r.platform == "macos");
    a
}
fn independent(db: &mut Store, a: Article, id: &str) {
    db.ingest(
        id,
        "study",
        &Batch {
            articles: vec![a.clone()],
            components: vec![],
        },
        a.observed_at,
    )
    .unwrap();
}
fn align() -> Regroup {
    Regroup {
        reference: "external-a".into(),
        expected_event: "CLOUD-93".into(),
        target: "SC-042".into(),
        reason: "Matched release and platform".into(),
    }
}
fn mac(db: &Store) -> Task {
    db.tasks(20)
        .unwrap()
        .into_iter()
        .find(|v| v.event_id == "SC-042" && v.platform == "macos")
        .unwrap()
}

#[test]
fn independent_lineages_revisions_and_reversible_link() {
    let mut db = first();
    let start = now();
    let link = start + Duration::minutes(1);
    let check = db.check_sources("SC-042", start, false).unwrap();
    assert_eq!(check.independent, 1);
    let v1 = check.lineages.iter().find(|s| s.root == "adv-v1").unwrap();
    assert_eq!(v1.copies.len(), 3);
    assert_eq!(v1.status, EvidenceState::Superseded);
    assert_eq!(
        v1.claims[0].quote_hash,
        hash(offline_example().unwrap().articles[0].text.as_bytes())
    );
    assert!(check.disputes.is_empty());
    independent(&mut db, study(), "paper1");
    assert_eq!(
        db.check_sources("SC-042", start, false)
            .unwrap()
            .candidates
            .len(),
        1
    );
    let records = db.regroup("associate", align(), link).unwrap();
    assert_eq!(db.regroup("associate", align(), link).unwrap(), records);
    assert_eq!(
        db.regroup("stale", align(), link).unwrap_err().code,
        "version_conflict"
    );
    assert_eq!(db.resolve_event("CLOUD-93", link).unwrap(), "SC-042");
    assert_eq!(db.resolve_event("CLOUD-93", start).unwrap(), "CLOUD-93");
    let check = db.check_sources("SC-042", link, false).unwrap();
    assert_eq!(check.independent, 2);
    assert_eq!(check.disputes.len(), 1);
    assert_eq!(check.disputes[0].platform, "macos");
    assert_eq!(mac(&db).applicability, Applicability::Conflict);
    assert_eq!(mac(&db).state, State::NeedsReview);
    assert_eq!(mac(&db).fixed, None);
    assert_eq!(mac(&db).updated_at, link);
    assert_eq!(db.detail("SC-042", start, false).unwrap().articles.len(), 5);
    let mut revised = study();
    revised.rules[0].fixed = Some("4.8.4".into());
    revised.revision = 2;
    revised.evidence_id = "external-b".into();
    revised.observed_at = link + Duration::minutes(10);
    revised.text = "Updated fix: 4.8.4".into();
    independent(&mut db, revised.clone(), "paper2");
    assert_eq!(mac(&db).fixed.as_deref(), Some("4.8.4"));
    let at = revised.observed_at + Duration::minutes(1);
    let split = Regroup {
        reference: "external-a".into(),
        target: "CLOUD-93".into(),
        expected_event: "SC-042".into(),
        reason: "Scope differs".into(),
    };
    assert_eq!(db.regroup("split", split, at).unwrap().len(), 2);
    let body = db.detail("CLOUD-93", at, false).unwrap().articles;
    assert_eq!(body, vec![study(), revised]);
    db.rebuild("indices", at).unwrap();
    let old = db.check_sources("SC-042", link, true).unwrap();
    assert_eq!(old.independent, 2);
    assert_eq!(old.disputes.len(), 1);
    assert_eq!(
        db.check_sources("SC-042", at, false).unwrap().independent,
        1
    );
    assert_eq!(db.events(&Query::default(), at).unwrap().items.len(), 2);
}
fn manual(t: &Task, at: Time) -> Decision {
    Decision {
        task_id: t.id.clone(),
        expected_version: t.row_version,
        request_id: "human".into(),
        action: Action::Review,
        owner: "ops".into(),
        actor: "ignored".into(),
        reason: "Validated a different release channel".into(),
        evidence_refs: t.evidence_refs.clone(),
        selected_ref: Some("external-a".into()),
        at,
        until: Some(at + Duration::days(3)),
    }
}
#[test]
fn human_judgment_expiry_and_explicit_correction_preserve_history() {
    for correct in [false, true] {
        let mut db = first();
        let at = now() + Duration::minutes(5);
        independent(&mut db, study(), "paper");
        db.regroup("join", align(), at).unwrap();
        let task = mac(&db);
        let chosen = manual(&task, at);
        let reviewed = db.decide(chosen.clone(), at).unwrap();
        assert_eq!(reviewed.fixed.as_deref(), Some("4.8.3"));
        assert_eq!(reviewed.state, State::Unaffected);
        let later = at + Duration::minutes(10);
        db.rebuild("rebuild", later).unwrap();
        assert_eq!(mac(&db), reviewed);
        if correct {
            let correction = Decision {
                action: Action::Correct,
                selected_ref: None,
                until: None,
                expected_version: reviewed.row_version,
                reason: "Recheck".into(),
                request_id: "correction".into(),
                ..chosen
            };
            db.decide(correction, later).unwrap();
        } else {
            assert_eq!(db.refresh_due(at + Duration::days(3)).unwrap(), 1);
        }
        assert_eq!(mac(&db).state, State::NeedsReview);
        assert_eq!(mac(&db).applicability, Applicability::Conflict);
        assert_eq!(mac(&db).selected_ref, None);
        let old = db.detail("SC-042", at, false).unwrap();
        assert_eq!(old.decisions.len(), 1);
        assert_eq!(old.decisions[0].actor, "local");
        assert_eq!(old.decisions[0].selected_ref.as_deref(), Some("external-a"));
    }
}
#[test]
fn source_preference_and_threshold_round_trip_no_history_overwrite() {
    let mut db = first();
    let mut extra = study();
    extra.event_id = "SC-042".into();
    extra.rules[0].fixed = Some("4.8.4".into());
    extra.signals.cvss = Some(8.4);
    independent(&mut db, extra, "study");
    let base = mac(&db);
    assert_eq!(base.priority, "P2");
    let initial = db.detail("SC-042", now(), false).unwrap();
    let first = now() + Duration::minutes(1);
    let low = PolicyEdit {
        expected_version: RULE_VERSION.into(),
        cvss: 8.0,
        percentile: 0.9,
        preferred_source: Some("reviewer".into()),
    };
    let changed = db.set_policy("prefer", low.clone(), first).unwrap();
    assert_eq!(changed.changed, 1);
    assert_eq!(
        db.set_policy("prefer", low.clone(), first).unwrap(),
        changed
    );
    assert_eq!(
        db.set_policy("stale", low, first).unwrap_err().code,
        "version_conflict"
    );
    assert_eq!(mac(&db).priority, "P1");
    assert_eq!(mac(&db).advisory_ref, "external-a");
    let history = db.detail("SC-042", now(), false).unwrap();
    assert_eq!(history.frame, initial.frame);
    let adjusted = db.detail("SC-042", now(), true).unwrap();
    assert_eq!(adjusted.frame.tasks[0].priority, "P1");
    let restore = PolicyEdit {
        expected_version: changed.policy.version,
        cvss: 9.0,
        percentile: 0.95,
        preferred_source: None,
    };
    let second = first + Duration::minutes(1);
    db.set_policy("restore", restore, second).unwrap();
    let current = mac(&db);
    assert_ne!(current.rule_version, base.rule_version);
    assert_eq!(current.advisory_ref, base.advisory_ref);
    assert_eq!(current.priority, base.priority);
    assert_eq!(current.fixed, base.fixed);
    assert_eq!(
        db.detail("SC-042", first, false).unwrap().frame.tasks[0].priority,
        "P1"
    );
    assert_eq!(
        initial.articles,
        db.detail("SC-042", second, false).unwrap().articles
    );
}
#[test]
fn separate_publishers_and_different_platforms_do_not_contradict() {
    let a=parse_feed("vendor",br#"[{"publisher":"A","id":"REF","title":"Same","product":"one"},{"publisher":"B","id":"REF","title":"Same","product":"two"}]"#,now()).unwrap();
    assert_ne!(a.batch.articles[0].event_id, a.batch.articles[1].event_id);
    let mut db = first();
    let mut extra = study();
    extra.event_id = "SC-042".into();
    extra.rules[0].platform = "freebsd".into();
    independent(&mut db, extra, "addition");
    assert!(
        db.check_sources("SC-042", now(), false)
            .unwrap()
            .disputes
            .is_empty()
    );
    assert_eq!(mac(&db).state, State::Reopened);
}
