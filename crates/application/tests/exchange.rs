use argus_application::*;
use argus_domain::*;
use serde_json::json;
use std::fs;
use tempfile::tempdir;
fn vendor() -> ImportOptions {
    ImportOptions {
        format: "vendor".into(),
        allow_exchange: true,
        ..Default::default()
    }
}
#[test]
fn tracegraph_boundaries_skip_explanations_and_idempotency() {
    let at = demo_clock().unwrap();
    let dir = tempdir().unwrap();
    let dest = dir.path().join("Cedar Exchange");
    fs::create_dir(&dest).unwrap();
    let dest = dest.canonicalize().unwrap();
    let mut s = Store::open(&dir.path().join("personal.db")).unwrap();
    let mut batch = decode_import(
        &vendor(),
        include_bytes!("../../../examples/exchange.json"),
        at,
    )
    .unwrap()
    .batch;
    let input = json!([
        {"id":"EXPIRED","title":"Expired","url":"https://example.org/old","indicator":{"kind":"filename","value":"demo.txt","verified":true,"valid_from":"2019-01-01T00:00:00Z","valid_until":"2020-02-01T00:00:00Z"}},
        {"id":"NOT-AN-INDICATOR","title":"Fake detection","url":"https://example.org/bad","indicator":{"kind":"filename","value":"CVE-2099-1005","verified":true,"valid_from":"2019-01-01T00:00:00Z"}},
        {"id":"UNTRUSTED","title":"Untrusted data","url":"https://example.org/log","text":"token=private","indicator":{"kind":"filename","value":"sensitive-data.txt","verified":true,"valid_from":"2019-01-01T00:00:00Z"}},
        {"id":"PATH","title":"Private path","url":"https://example.org/path","indicator":{"kind":"filename","value":"/sensitive/identity.txt","verified":true,"valid_from":"2019-01-01T00:00:00Z"}}
    ]);
    batch.articles.extend(
        decode_import(&vendor(), input.to_string().as_bytes(), at)
            .unwrap()
            .batch
            .articles,
    );
    let mut snapshot = offline_example().unwrap().components;
    snapshot[0].asset = "SensitiveHostName".into();
    batch.components = snapshot;
    let ids: Vec<_> = batch
        .articles
        .iter()
        .map(|a| a.evidence_id.clone())
        .collect();
    s.ingest("records", "local", &batch, at).unwrap();
    s.note(
        "private-note",
        "CEDAR-012",
        &ids[0],
        "PrivateAnnotation",
        "note",
        at,
    )
    .unwrap();
    let plan = s.trace_preview(&ids, at).unwrap();
    assert_eq!(plan.included, 2);
    assert_eq!(plan.skipped, 8);
    assert_eq!(
        plan.rows
            .iter()
            .map(|r| r.reason.as_str())
            .collect::<Vec<_>>(),
        [
            "included",
            "included",
            "advisory_only",
            "unsupported_pattern",
            "withdrawn",
            "unverified",
            "expired",
            "unsupported_pattern",
            "restricted",
            "unsupported_pattern"
        ]
    );
    let delivery = s
        .export_trace("deliver", &ids, &plan.fingerprint, &dest, at)
        .unwrap();
    let other = s
        .export_trace("deliver", &ids, &plan.fingerprint, &dest, at)
        .unwrap();
    assert_eq!(delivery.name, other.name);
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 1);
    for (file, digest) in &delivery.files {
        let bytes = fs::read(dest.join(&delivery.name).join(file)).unwrap();
        assert_eq!(&hash(&bytes), digest);
        let data = String::from_utf8(bytes).unwrap();
        for marker in [
            "SensitiveHostName",
            "PrivateAnnotation",
            "token=",
            "/sensitive/",
            "sensitive-data",
            "CVE-2099",
            "inv-2",
        ] {
            assert!(!data.contains(marker), "{file} included private marker")
        }
    }
    s.restrict("deny", &ids[0], true, true, at).unwrap();
    assert_eq!(
        s.export_trace("stale", &ids, &plan.fingerprint, &dest, at)
            .unwrap_err()
            .code,
        "preview_changed"
    );
    assert_eq!(
        s.trace_preview(&vec![ids[1].clone(); 2049], at)
            .unwrap_err()
            .code,
        "batch_size"
    );
    println!(
        "{} · {} included, {} skipped, three files verified against seven private markers",
        plan.fingerprint, plan.included, plan.skipped
    );
}
#[test]
fn aether_collision_partial_pair_revoke_and_recovery() {
    let at = demo_clock().unwrap();
    let dir = tempdir().unwrap();
    let dest = dir.path().join("资料 共享");
    fs::create_dir(&dest).unwrap();
    let dest = dest.canonicalize().unwrap();
    let mut s = Store::open(&dir.path().join("personal.db")).unwrap();
    let opts = ImportOptions {
        format: "paper_json".into(),
        paper: PaperMeta {
            retain_text: true,
            ..Default::default()
        },
        allow_exchange: true,
        ..Default::default()
    };
    let data=decode_import(&opts,json!({"title":"Cloud maintenance observations","version":"v1","doi":"10.9999/cedar","authors":["Example Laboratory"],"fields":{"question":"How are observations kept?"}}).to_string().as_bytes(),at).unwrap();
    s.ingest("research", "paper_json", &data.batch, at).unwrap();
    let id = &data.batch.articles[0].evidence_id;
    let p = s.archive_preview(id).unwrap();
    let folders = ArchiveFolders::default();
    let workspace = s.id().unwrap();
    let user = dest.join(format!("{}.pdf", p.stem));
    fs::write(&user, b"user original").unwrap();
    assert_eq!(
        s.archive_paper("refused", id, &p.fingerprint, at, &folders)
            .unwrap_err()
            .code,
        "folder_required"
    );
    folders.allow(&workspace, &dest).unwrap();
    let first = s
        .archive_paper("archive", id, &p.fingerprint, at, &folders)
        .unwrap();
    assert_eq!(first.name, format!("{}-1", p.stem));
    assert_eq!(
        s.archive_paper("repeated", id, &p.fingerprint, at, &folders)
            .unwrap()
            .result,
        "duplicate"
    );
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 3);
    let card = dest.join(format!("{}.pdf", first.name));
    let side = dest.join(format!("{}.json", first.name));
    let meta = fs::read(&side).unwrap();
    let original = fs::read(&card).unwrap();
    // A completed index with an absent PDF models an interrupted pair.
    fs::rename(&card, dir.path().join("held-copy.pdf")).unwrap();
    let next = at + chrono::Duration::minutes(2);
    let repaired = s
        .archive_paper("recover", id, &p.fingerprint, next, &folders)
        .unwrap();
    assert_eq!(first.files, repaired.files);
    assert_eq!(fs::read(&side).unwrap(), meta);
    assert_eq!(fs::read(&card).unwrap(), original);
    assert_eq!(fs::read(&user).unwrap(), b"user original");
    folders.revoke(&workspace).unwrap();
    assert_eq!(
        s.archive_paper("reject", id, &p.fingerprint, next, &folders)
            .unwrap_err()
            .code,
        "folder_required"
    );
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 3);
    assert_eq!(s.study("doi:10.9999/cedar", at).unwrap()["current"], *id);
    println!(
        "same-name user PDF preserved, one complete pair, SHA-256 {}, grant revoked",
        hash(original)
    );
}
