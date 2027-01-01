use argus_application::*;
use argus_domain::*;
use serde_json::json;
use tempfile::tempdir;

const SAMPLE: &[u8] = include_bytes!("../../../examples/two-column.pdf");
fn t(value: &str) -> Time {
    value.parse().unwrap()
}
fn opts(format: &str) -> ImportOptions {
    ImportOptions {
        format: format.to_string(),
        paper: PaperMeta {
            retain_text: true,
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn two_columns_citations_unknowns_and_original() {
    let now = demo_clock().unwrap();
    let dir = tempdir().unwrap();
    let path = dir.path().join("cloud.pdf");
    std::fs::write(&path, SAMPLE).unwrap();
    let mut store = Store::open(&dir.path().join("app.db")).unwrap();
    let mut input = opts("paper_pdf");
    input.paper.title = "Time Windows for Cloud Change Reviews".to_owned();
    input.paper.arxiv = "2612.99999v2".into();
    let previews = Previews::default();
    let read = previews
        .preview_with(&store, &input, Some(path.clone()), now, extract_pdf)
        .unwrap();
    assert_eq!(read.sample["articles"][0]["pages"], 2);
    assert_eq!(read.sample["articles"][0]["warnings"][0], "check_columns");
    std::fs::write(&path, b"changed").unwrap();
    assert_eq!(
        previews
            .commit(&mut store, "changed", &read.id, &read.hash, now)
            .unwrap_err()
            .code,
        "file_changed"
    );
    assert!(!dir.path().join("objects").exists());
    std::fs::write(&path, SAMPLE).unwrap();
    let result = previews
        .commit(&mut store, "save", &read.id, &read.hash, now)
        .unwrap();
    assert_eq!(result.added, 1);
    assert_eq!(
        previews
            .commit(&mut store, "save2", &read.id, &read.hash, now)
            .unwrap()
            .duplicates,
        1
    );
    let object = dir.path().join("objects").join(hash(SAMPLE));
    assert_eq!(std::fs::read(&object).unwrap(), SAMPLE);
    let event = "arxiv:2612.99999";
    let state = store.study(event, now).unwrap();
    let paper = &state["articles"][0]["meta"];
    assert_eq!(paper["version"], "v2");
    assert_eq!(paper["pages"][1]["layout"], "two_columns");
    for (item, page, words) in [
        ("question", 1, "Can a fixed review window"),
        ("method", 1, "Group change observations"),
        ("dataset", 1, "Cedar Ledger"),
        ("scope", 1, "batch delivery"),
        ("limitations", 2, "two simulated projects"),
        ("conclusion", 2, "duplicate notices"),
        ("practice", 2, "Keep a separate arrival timestamp"),
        ("reproduction", 2, "Replay the local journal"),
    ] {
        let f = &paper["fields"][item];
        let cited: Passage =
            serde_json::from_value(f.clone()).unwrap_or_else(|_| panic!("missing {item}"));
        assert_eq!(cited.physical, Some(page));
        assert_eq!(cited.printed, Some((page + 100).to_string()));
        let original = paper["pages"][page as usize - 1]["text"].as_str().unwrap();
        let fragment: String = original
            .chars()
            .skip(cited.start)
            .take(cited.end - cited.start)
            .collect();
        assert_eq!(fragment, cited.text);
        assert_eq!(hash(&fragment), cited.quote_hash);
        assert!(fragment.contains(words));
        println!(
            "{item} physical={page} printed={} {} sha256={}",
            100 + page,
            cited.locator,
            cited.quote_hash
        );
    }
    for missing in ["baseline", "metrics", "priority"] {
        assert!(paper["fields"][missing].is_null());
    }
    std::fs::write(&object, b"damaged").unwrap();
    assert_eq!(
        store.study(event, now).unwrap()["damaged"][0],
        state["current"]
    );
    assert_eq!(
        previews
            .commit(&mut store, "broken", &read.id, &read.hash, now)
            .unwrap_err()
            .code,
        "broken_attachment"
    );
    assert_eq!(std::fs::read(&path).unwrap(), SAMPLE);
}
#[test]
fn metadata_only_and_bounded_parser() {
    let now = demo_clock().unwrap();
    let mut o = opts("paper_json");
    o.paper.retain_text = false;
    o.allow_analysis = true;
    let input = json!({"title":"Cloud example","doi":"10.9999/EXAMPLE","retain_text":true,"summary":"do not retain","fields":{"metrics":"do not retain"}});
    let parsed = decode_import(&o, input.to_string().as_bytes(), now).unwrap();
    let a = &parsed.batch.articles[0];
    assert_eq!(a.external_id, "doi:10.9999/example");
    assert!(!a.public);
    assert!(!serde_json::to_string(a).unwrap().contains("do not retain"));
    o.format = "paper_pdf".into();
    assert_eq!(
        decode_import(&o, SAMPLE, now).err().unwrap().code,
        "license_required"
    );
    assert_eq!(extract_pdf(b"nonsense").unwrap_err().code, "invalid_pdf");
    let synthetic = Extracted {
        pages: vec![PhysicalPage {
            physical: 1,
            text: "Dataset: this cannot be trusted".into(),
            warnings: vec!["check_reading_order".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(extract_fields(&synthetic).is_empty());
    for (value, prefix) in [
        ("https://doi.org/10.9876/test", "doi:10.9876/test"),
        ("arXiv:2411.12345v2", "arxiv:2411.12345"),
        ("https://example.org/new", "url:"),
    ] {
        let data = decode_import(&opts("paper_id"), value.as_bytes(), now).unwrap();
        assert!(data.batch.articles[0].external_id.starts_with(prefix))
    }
    assert!(
        decode_import(&opts("paper_id"), b"javascript:alert(1)", now)
            .unwrap()
            .batch
            .articles
            .is_empty()
    );
    assert!(
        decode_import(
            &opts("bibliography"),
            b"@article{x, title=another_macro}",
            now
        )
        .is_err()
    );
}
#[test]
fn editions_suggestions_favorites_and_friday_review() {
    let first = t("2026-12-28T10:00:00+11:00");
    let later = t("2026-12-30T14:00:00+11:00");
    let friday = t("2027-01-01T09:00:00+11:00");
    let dir = tempdir().unwrap();
    let root = WorkspaceRoot::new(dir.path()).unwrap();
    let w = root.create("workspace", "Library", false, first).unwrap();
    let mut db = root.open(&w.id).unwrap();
    db.save_preferences(
        "pref",
        Preferences {
            topics: vec!["云安全".into(), "系统安全".into()],
            daily: false,
            monthly: false,
            ..Default::default()
        },
        first,
    )
    .unwrap();
    let input = json!([
        {"arxiv":"2612.10001v2","title":"Evidence Retention in Cloud Systems","summary":"Draft."},
        {"doi":"10.9999/cloud-second","title":"Evidence Retention in Cloud Systems II"},
        {"doi":"10.9999/spam","title":"Sponsored Content for Cloud Systems"},
        {"doi":"10.9999/other","title":"Pencils in watercolor"},
        {"doi":"10.9999/history","title":"Cloud History","published_at":"2021-01-01T08:00:00Z"}
    ]);
    let rows = decode_import(&opts("paper_json"), input.to_string().as_bytes(), first).unwrap();
    assert!(rows.issues.is_empty());
    db.ingest("import", "paper_json", &rows.batch, first)
        .unwrap();
    let formal=decode_import(&opts("bibliography"),br#"@article{Cedar, title = {Evidence Retention in {Cloud} Systems},
    author = "Cedar, A and Birch, B", doi={10.9999/cloud-first}, eprint={2612.10001}, abstract="Updates the draft.", journal="Fictional Studies"}"#,later).unwrap();
    assert_eq!(
        db.ingest("formal", "bibliography", &formal.batch, later)
            .unwrap()
            .added,
        1
    );
    assert_eq!(
        db.ingest("repeat", "bibliography", &formal.batch, later)
            .unwrap()
            .duplicates,
        1
    );
    db.rebuild("index", later).unwrap();
    let list = db.studies("retention", false, 0).unwrap();
    assert_eq!(list.len(), 2);
    let item = list
        .iter()
        .find(|x| x.event_id == "arxiv:2612.10001")
        .unwrap();
    assert_eq!(item.versions, 2);
    assert_eq!(item.authors, ["Cedar, A", "Birch, B"]);
    let s = db.study(&item.event_id, later).unwrap();
    assert_eq!(s["articles"][0]["text"], "Draft.");
    assert_eq!(s["articles"][1]["text"], "Updates the draft.");
    assert_eq!(s["similar"][0][1], "doi:10.9999/cloud-second");
    db.note(
        "like",
        &item.event_id,
        &item.reference,
        "star",
        "star",
        later,
    )
    .unwrap();
    assert_eq!(db.studies("", true, 0).unwrap().len(), 1);
    db.note(
        "dislike",
        &item.event_id,
        &item.reference,
        "unstar",
        "unstar",
        later,
    )
    .unwrap();
    assert!(db.studies("", true, 0).unwrap().is_empty());
    assert_eq!(
        db.catch_up(friday - chrono::Duration::seconds(1)).unwrap(),
        0
    );
    assert_eq!(db.catch_up(friday).unwrap(), 1);
    assert_eq!(db.catch_up(friday).unwrap(), 0);
    let report = db.reports().unwrap().pop().unwrap();
    assert_eq!(report.body.sources.len(), 2);
    assert_eq!(report.body.new_events, 2);
    let sections = serde_json::to_string(&report.body.sections).unwrap();
    for term in [
        "Evidence Retention",
        "优先理由",
        "系统安全",
        "云安全",
        "工程核对",
        "阅读提示",
    ] {
        assert!(sections.contains(term), "{term}")
    }
    assert_eq!(
        report,
        db.generate("duplicate", ReportKind::Weekly, friday, friday)
            .unwrap()
    );
    println!("{}", serde_json::to_string(&report).unwrap());
}
