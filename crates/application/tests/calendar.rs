use argus_application::*;
use argus_domain::*;
use tempfile::tempdir;
fn t(s: &str) -> Time {
    s.parse().unwrap()
}
#[test]
fn daylight_time_and_calendar_edges() {
    let p = Preferences::default();
    for (date, hours) in [
        ("2026-04-05T08:00:00+10:00", 25),
        ("2026-10-04T08:00:00+11:00", 23),
    ] {
        let x = due_period(ReportKind::Daily, t(date), &p).unwrap();
        assert_eq!((x.cutoff - x.start).num_hours(), hours);
    }
    let early = due_period(ReportKind::Daily, t("2026-12-29T07:59:59+11:00"), &p).unwrap();
    assert_eq!(early.key, "daily/2026-12-28/zh-CN");
    assert_eq!(early.due, t("2026-12-27T21:00:00Z"));
    let weekly = due_period(ReportKind::Weekly, t("2027-01-01T09:00:00+11:00"), &p).unwrap();
    assert_eq!(weekly.start, t("2026-12-25T09:00:00+11:00"));
    let draft = due_period(ReportKind::Monthly, t("2027-01-01T00:09:59+11:00"), &p).unwrap();
    let final_report = due_period(ReportKind::Monthly, t("2027-01-01T00:10:00+11:00"), &p).unwrap();
    assert_eq!(draft.key, final_report.key);
    assert_eq!(draft.stage, "draft");
    assert_eq!(draft.cutoff, t("2026-12-31T20:00:00+11:00"));
    assert_eq!(final_report.cutoff, t("2027-01-01T00:00:00+11:00"));
    assert_eq!(final_report.start, t("2026-12-01T00:00:00+11:00"));
}
#[test]
fn restart_catch_up_and_archive() {
    let dir = tempdir().unwrap();
    let root = WorkspaceRoot::new(dir.path()).unwrap();
    let w = root
        .create("workspace", "A", false, t("2026-12-28T07:58:00+11:00"))
        .unwrap();
    let mut db = root.open(&w.id).unwrap();
    assert_eq!(db.catch_up(t("2026-12-28T07:59:00+11:00")).unwrap(), 0);
    assert_eq!(db.catch_up(t("2026-12-28T08:00:00+11:00")).unwrap(), 1);
    assert_eq!(db.reports().unwrap()[0].body.new_events, 0);
    let sample = offline_example().unwrap();
    db.ingest("import", "example", &sample, demo_clock().unwrap())
        .unwrap();
    let old = t("2026-12-29T08:00:00+11:00");
    let report = db
        .generate("old", ReportKind::Daily, old, demo_clock().unwrap())
        .unwrap();
    assert_eq!(report.body.sources[0].reference, "adv-v1");
    drop(db);
    let mut db = root.open(&w.id).unwrap();
    let later = t("2026-12-31T08:30:00+11:00");
    assert_eq!(db.catch_up(later).unwrap(), 2);
    assert_eq!(db.catch_up(later).unwrap(), 0);
    assert_eq!(db.report(&report.id).unwrap(), report);
    assert_eq!(
        db.generate("duplicate", ReportKind::Daily, old, later)
            .unwrap(),
        report
    );
    let after = t("2027-01-01T00:15:00+11:00");
    let month = db
        .generate("month", ReportKind::Monthly, after, after)
        .unwrap();
    assert_eq!(month.body.new_events, 1);
    assert_eq!(month.body.changed, 1);
    assert_eq!(month.body.gaps.len(), 30);
    assert_eq!(month.body.sources[0].reference, "adv-v2");
}

#[test]
fn long_gap_continues_across_restarts_and_manual_reports() {
    let dir = tempdir().unwrap();
    let root = WorkspaceRoot::new(dir.path()).unwrap();
    let created = t("2026-09-01T07:59:59+10:00");
    let now = t("2026-12-31T09:00:00+11:00");
    let w = root.create("gap", "Backfill", false, created).unwrap();
    let mut db = root.open(&w.id).unwrap();
    let prefs = Preferences {
        weekly: false,
        monthly: false,
        ..Default::default()
    };
    db.save_preferences("daily", prefs, created).unwrap();
    let manual = db.generate("manual", ReportKind::Daily, now, now).unwrap();
    assert_eq!(db.catch_up(now).unwrap(), 32);
    drop(db);
    let mut db = root.open(&w.id).unwrap();
    assert_eq!(db.catch_up(now).unwrap(), 32);
    assert_eq!(db.catch_up(t("2026-10-01T09:00:00+10:00")).unwrap(), 0);
    assert_eq!(db.catch_up(now).unwrap(), 32);
    assert_eq!(db.catch_up(now).unwrap(), 25);
    assert_eq!(db.catch_up(now).unwrap(), 0);
    assert_eq!(db.report(&manual.id).unwrap(), manual);
    assert_eq!(db.diagnostic_counts(now).unwrap()["reports"], 122);
    let mut page = db.report_index(None).unwrap();
    assert_eq!(page.items.len(), 25);
    assert_eq!(page.items[0].id, manual.id);
    let other = root.create("other", "Other", false, created).unwrap();
    assert_eq!(
        root.open(&other.id)
            .unwrap()
            .report_index(page.next.as_deref())
            .unwrap_err()
            .code,
        "stale_cursor"
    );
    assert_eq!(
        db.report_index(Some("???")).unwrap_err().code,
        "invalid_cursor"
    );
    // New backfilled reports never move an existing page boundary.
    let between = t("2026-11-20T09:00:00+11:00");
    let extra = db
        .generate("extra", ReportKind::Weekly, between, now)
        .unwrap();
    let mut ids = std::collections::BTreeSet::new();
    let mut oldest = now;
    let mut pages = 0;
    loop {
        pages += 1;
        for row in page.items {
            let detail = db.report(&row.id).unwrap();
            assert_eq!(row.title, detail.body.title);
            assert_eq!(row.key, detail.body.period.key);
            assert_eq!(row.revision, detail.revision);
            assert!(ids.insert(row.id));
            assert!(detail.body.period.cutoff < oldest);
            oldest = detail.body.period.cutoff;
        }
        let Some(token) = page.next else { break };
        page = db.report_index(Some(&token)).unwrap();
    }
    assert_eq!((pages, ids.len()), (5, 122));
    assert_eq!(oldest, t("2026-09-01T08:00:00+10:00"));
    assert!(!ids.contains(&extra.id));
    println!(
        "122 calendar days including DST change and one manual issue, no duplicate or gap. Five stable pages under concurrent backfill."
    );
}

#[test]
fn first_day_draft_and_final_are_independent() {
    let dir = tempdir().unwrap();
    let root = WorkspaceRoot::new(dir.path()).unwrap();
    let created = t("2026-12-31T20:00:00+11:00");
    let w = root.create("monthly", "Monthly", false, created).unwrap();
    let mut db = root.open(&w.id).unwrap();
    db.save_preferences(
        "monthly",
        Preferences {
            weekly: false,
            daily: false,
            ..Default::default()
        },
        created,
    )
    .unwrap();
    let now = t("2027-03-01T00:10:00+11:00");
    assert_eq!(db.catch_up(now).unwrap(), 6);
    assert_eq!(db.catch_up(now).unwrap(), 0);
    let reports = db.reports().unwrap();
    for pair in reports.chunks(2) {
        assert_eq!(pair[0].body.period.key, pair[1].body.period.key);
        assert_eq!(pair[0].body.period.stage, "final");
        assert_eq!(pair[1].body.period.stage, "draft");
        assert!(pair[1].revision < pair[0].revision);
    }
}
