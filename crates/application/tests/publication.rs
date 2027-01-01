use argus_application::*;
use argus_domain::*;
use serde_json::json;
use std::path::{Path, PathBuf};
use tempfile::tempdir;

struct Files(PathBuf);
impl Host for Files {
    fn save_as(&self, name: &str) -> Result<PathBuf> {
        Ok(self.0.join(name))
    }
}
struct Full;
impl Host for Full {
    fn save_as(&self, _: &str) -> Result<PathBuf> {
        Err(std::io::Error::from(std::io::ErrorKind::StorageFull).into())
    }
}
fn at() -> Time {
    "2027-01-01T00:10:00+11:00".parse().unwrap()
}
fn report(path: &Path) -> (Store, Report) {
    let mut s = Store::open(path).unwrap();
    let now = demo_clock().unwrap();
    let params = ImportOptions {
        format: "vendor".into(),
        allow_exchange: true,
        allow_analysis: true,
        ..Default::default()
    };
    let mut data=decode_import(&params,json!([
        {"id":"A-101","title":"公开版本 <script> & [标题](malicious)","url":"https://example.org/advisory/101"},
        {"id":"A-102","title":"RESTRICTED_title","text":"sensitive marker"},
        {"id":"A-103","title":"PRIVATE_title","text":"Authorization: Bearer marker"},
        {"id":"A-104","title":"Should not share","url":"https://internal.example.org/abc?token=omit"}
    ]).to_string().as_bytes(),now).unwrap().batch;
    data.articles[1].redistributable = false;
    s.ingest("import", "vendor", &data, now).unwrap();
    s.note(
        "private",
        "A-101",
        &data.articles[0].evidence_id,
        "OnlyMeHost",
        "note",
        now,
    )
    .unwrap();
    let r = s
        .generate("monthly", ReportKind::Monthly, at(), at())
        .unwrap();
    (s, r)
}
#[test]
fn public_formats_atomic_failure_retry_and_permissions() {
    let dir = tempdir().unwrap();
    let (mut s, r) = report(&dir.path().join("data.db"));
    let doc = s.publication(&r.id).unwrap();
    assert_eq!((doc.included, doc.excluded), (1, 3));
    let md = String::from_utf8(doc.render(Format::Markdown).unwrap()).unwrap();
    assert!(md.contains("公开版本") && md.contains("https://example.org/advisory/101"));
    for marker in [
        "OnlyMeHost",
        "PRIVATE_title",
        "RESTRICTED_title",
        "Should not share",
        "token=",
        "<script>",
        "[标题](",
    ] {
        assert!(!md.contains(marker))
    }
    let out = dir.path().join("导出 测试");
    std::fs::create_dir(&out).unwrap();
    let previous = out.join("old.pdf");
    atomic_new(&previous, b"valid previous").unwrap();
    let sink = Files(out.clone());
    let file = &doc.fingerprint;
    let failed = s
        .export_report("fail", &r.id, Format::Pdf, file, at(), &Full)
        .unwrap_err();
    assert_eq!(failed.code, "disk_full");
    assert_eq!(s.artifacts().unwrap()[0].result, "disk_full");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
    let mut items = vec![];
    for kind in [Format::Pdf, Format::Docx, Format::Markdown] {
        let id = format!("save-{}", kind.ext());
        let success = s
            .export_report(&id, &r.id, kind, file, at(), &sink)
            .unwrap();
        assert_eq!(success.result, "saved");
        assert_eq!(
            s.export_report(&id, &r.id, kind, file, at(), &Full)
                .unwrap()
                .digest,
            success.digest
        );
        let path = out.join(format!("Argus-monthly-2026-12-zh-CN-v1.{}", kind.ext()));
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(success.digest, Some(hash(&bytes)));
        items.push(success);
    }
    assert_eq!(
        s.export_report("conflict", &r.id, Format::Pdf, file, at(), &sink)
            .unwrap_err()
            .code,
        "file_exists"
    );
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 4);
    assert_eq!(std::fs::read(&previous).unwrap(), b"valid previous");
    assert_eq!(s.report(&r.id).unwrap(), r);
    let id = &r
        .body
        .sources
        .iter()
        .find(|x| x.event_id == "A-101")
        .unwrap()
        .reference;
    let controls = s.restrict("revoke", id, true, true, at()).unwrap();
    assert!(controls.block_ai && controls.block_copy && controls.analysis);
    assert_eq!(
        s.export_report("stale", &r.id, Format::Pdf, file, at(), &sink)
            .unwrap_err()
            .code,
        "preview_changed"
    );
    assert_eq!(s.publication(&r.id).unwrap().included, 0);
    println!(
        "{}",
        serde_json::to_string(&s.artifacts().unwrap()).unwrap()
    );
}
#[test]
fn after_preview_recheck_while_dialog_open() {
    struct Withdraw(PathBuf);
    impl Host for Withdraw {
        fn save_as(&self, name: &str) -> Result<PathBuf> {
            let mut s = Store::open(&self.0.join("main.db"))?;
            let new = decode_import(
                &ImportOptions {
                    format: "vendor".into(),
                    ..Default::default()
                },
                br#"{"id":"A-101","title":"Withdrawn","revision":4,"withdrawn":true}"#,
                at(),
            )?;
            s.ingest("withdraw", "vendor", &new.batch, at())?;
            Ok(self.0.join(name))
        }
    }
    let dir = tempdir().unwrap();
    let (mut s, r) = report(&dir.path().join("main.db"));
    let doc = s.publication(&r.id).unwrap();
    let result = s
        .export_report(
            "publish",
            &r.id,
            Format::Docx,
            &doc.fingerprint,
            at(),
            &Withdraw(dir.path().into()),
        )
        .unwrap_err();
    assert_eq!(result.code, "preview_changed");
    assert_eq!(s.publication(&r.id).unwrap().included, 0);
    assert!(!std::fs::read_dir(dir.path()).unwrap().any(|p| {
        p.unwrap()
            .path()
            .extension()
            .is_some_and(|ext| ext == "docx")
    }));
}
