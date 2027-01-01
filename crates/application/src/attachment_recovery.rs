use crate::*;
use rusqlite::hooks::Action;
use std::{fs, path::Path, process::Command};

const SAMPLE: &[u8] = include_bytes!("../../../examples/two-column.pdf");

fn import(dir: &Path, db: &mut Store, id: &str) -> Result<Stats> {
    let previews = Previews::default();
    let options = ImportOptions {
        format: "paper_pdf".into(),
        paper: PaperMeta {
            title: "Test evidence".into(),
            retain_text: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let now = demo_clock()?;
    let item =
        previews.preview_with(db, &options, Some(dir.join("source.pdf")), now, extract_pdf)?;
    previews.commit(db, id, &item.id, &item.hash, now)
}

#[test]
fn interrupted_attachment_has_no_unowned_cleanup() {
    const CHILD: &str = "ARGUS_TEST_PDF_EXIT_DIR";
    if let Some(dir) = std::env::var_os(CHILD) {
        let dir = Path::new(&dir);
        let mut db = Store::open(&dir.join("workspace.sqlite")).unwrap();
        db.db
            .update_hook(Some(|_: Action, _: &str, table: &str, _: i64| {
                if table == "attachment" {
                    std::process::exit(73)
                }
            }))
            .unwrap();
        import(dir, &mut db, "interrupted").unwrap();
        panic!("exit hook did not run");
    }
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let path = root.join("workspace.sqlite");
    let origin = root.join("source.pdf");
    fs::write(&origin, SAMPLE).unwrap();
    let mut first = Store::open(&path).unwrap();
    let objects = managed_objects(&first.db).unwrap();
    let object = objects.join(hash(SAMPLE));
    let foreign = objects.join(hash(b"unrelated"));
    fs::write(&foreign, b"unrelated").unwrap();
    // Rejected and conflicting requests must not publish new evidence files.
    first
        .ingest(
            "occupied",
            "offline",
            &offline_example().unwrap(),
            demo_clock().unwrap(),
        )
        .unwrap();
    assert_eq!(
        import(root, &mut first, "occupied").unwrap_err().code,
        "request_conflict"
    );
    assert!(
        !object.exists(),
        "conflicting request left a PDF in managed objects"
    );
    drop(first);
    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "attachment_recovery::interrupted_attachment_has_no_unowned_cleanup",
        ])
        .env(CHILD, root)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(73));
    assert_eq!(fs::read(&object).unwrap(), SAMPLE);
    let mut reopened = Store::open(&path).unwrap();
    assert!(!object.exists(), "orphan not reclaimed on restart");
    assert_eq!(fs::read_dir(&objects).unwrap().count(), 1);
    assert_eq!(
        reopened.diagnostic_counts(demo_clock().unwrap()).unwrap()["attachments"],
        0
    );
    assert_eq!(import(root, &mut reopened, "interrupted").unwrap().added, 1);
    assert_eq!(fs::read_dir(&objects).unwrap().count(), 2);
    drop(reopened);
    let db = Store::open(&path).unwrap();
    assert_eq!(
        db.diagnostic_counts(demo_clock().unwrap()).unwrap()["attachments"],
        1
    );
    assert_eq!(fs::read(&object).unwrap(), SAMPLE);
    assert_eq!(fs::read(&origin).unwrap(), SAMPLE);
    assert_eq!(fs::read(&foreign).unwrap(), b"unrelated");
    println!(
        "Process exit during attachment insertion: rolled back metadata, reclaimed orphan and retained independent inputs. Retry committed a single object."
    );
}
