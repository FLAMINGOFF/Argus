use argus_application::*;
use argus_domain::*;
use rusqlite::Connection;
use std::{
    fs,
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::tempdir;

fn clock() -> Time {
    "2026-12-30T09:00:00+11:00".parse().unwrap()
}
fn seed(s: &mut Store) {
    let now = clock();
    let mut data = offline_example().unwrap();
    data.components.truncate(2);
    s.ingest("in", "stream", &data, now).unwrap();
    let t = s
        .tasks(10)
        .unwrap()
        .into_iter()
        .find(|t| t.platform == "macos")
        .unwrap();
    let t = s
        .decide(
            Decision {
                task_id: t.id,
                expected_version: t.row_version,
                request_id: "claim".into(),
                action: Action::Claim,
                actor: String::new(),
                owner: "reviewer".into(),
                reason: "Checking".into(),
                at: now,
                evidence_refs: vec!["adv-v2".into()],
                until: None,
                selected_ref: None,
            },
            now,
        )
        .unwrap();
    let result = s
        .decide(
            Decision {
                task_id: t.id,
                expected_version: t.row_version,
                request_id: "submit".into(),
                action: Action::Submit,
                actor: String::new(),
                owner: String::new(),
                reason: "Review pending".into(),
                at: now,
                evidence_refs: vec!["adv-v2".into()],
                until: None,
                selected_ref: None,
            },
            now,
        )
        .unwrap();
    assert_eq!(result.state, State::PendingVerification);
    s.note("memo", "SC-042", "adv-v2", "PrivateMarker", "note", now)
        .unwrap();
    s.save_preferences(
        "prefs",
        Preferences {
            theme: "dark".into(),
            online: true,
            ..Default::default()
        },
        now,
    )
    .unwrap();
}
fn check(s: &Store) {
    let d = s.detail("SC-042", clock(), false).unwrap();
    assert_eq!(d.articles.len(), 5);
    assert_eq!(d.notes[0]["text"], "PrivateMarker");
    assert_eq!(d.components.len(), 2);
    assert!(
        d.frame
            .tasks
            .iter()
            .any(|t| t.state == State::PendingVerification)
    );
    assert_eq!(s.preferences().unwrap().theme, "dark");
    assert_eq!(
        s.events(
            &Query {
                q: "SC-042".to_string(),
                ..Default::default()
            },
            clock()
        )
        .unwrap()
        .items
        .len(),
        1
    );
}
#[test]
fn encrypted_restore_attachments_wrong_secret_tamper_and_offline() {
    let dir = tempdir().unwrap();
    let root = WorkspaceRoot::new(dir.path()).unwrap();
    let w = root
        .create("personal", "Archive test", false, clock())
        .unwrap();
    let mut db = root.open(&w.id).unwrap();
    seed(&mut db);
    let p = Previews::default();
    let opts = ImportOptions {
        format: "paper_pdf".into(),
        paper: PaperMeta {
            title: "A study".into(),
            doi: "10.9999/example".into(),
            retain_text: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let path = dir.path().join("paper.pdf");
    fs::write(&path, include_bytes!("../../../examples/two-column.pdf")).unwrap();
    let preview = p
        .preview_with(&db, &opts, Some(path), clock(), extract_pdf)
        .unwrap();
    p.commit(&mut db, "paper", &preview.id, &preview.hash, clock())
        .unwrap();
    let copy = dir.path().join("完整备份 data.age");
    assert_eq!(
        db.backup("weak", "short".into(), &copy, clock())
            .unwrap_err()
            .code,
        "weak_passphrase"
    );
    let secret = uuid::Uuid::new_v4().to_string();
    let info = db.backup("backup", secret.clone(), &copy, clock()).unwrap();
    assert_eq!(info.files, 1);
    let mut bytes = fs::read(&copy).unwrap();
    assert!(bytes.starts_with(b"age-encryption.org/v1"));
    assert_eq!(hash(&bytes), info.digest);
    assert!(!bytes.windows(13).any(|s| s == b"PrivateMarker"));
    assert_eq!(
        root.restore(
            "bad",
            "New",
            &copy,
            uuid::Uuid::new_v4().to_string(),
            clock()
        )
        .unwrap_err()
        .code,
        "backup_unlock"
    );
    let damaged = dir.path().join("damaged.age");
    *bytes.last_mut().unwrap() ^= 0x80;
    fs::write(&damaged, &bytes).unwrap();
    assert_eq!(
        root.restore("broken", "New", &damaged, secret.clone(), clock())
            .unwrap_err()
            .code,
        "corrupt_backup"
    );
    assert_eq!(root.list().unwrap().len(), 1);
    check(&db);
    let new = root
        .restore("restore", "Recovered", &copy, secret, clock())
        .unwrap();
    assert_ne!(w.id, new.id);
    let restored = root.open(&new.id).unwrap();
    check(&restored);
    assert!(!restored.preferences().unwrap().online);
    assert!(db.preferences().unwrap().online);
    assert_eq!(
        restored.study("doi:10.9999/example", clock()).unwrap()["damaged"],
        serde_json::json!([])
    );
    let counts = restored.diagnostic_counts(clock()).unwrap();
    assert_eq!(counts["attachments"], 1);
    for disallowed in ["PrivateMarker", "adv-v2", "SC-042", "Archive test"] {
        assert!(!counts.to_string().contains(disallowed))
    }
    println!(
        "{} byte encrypted archive, rejected wrong phrase + damaged tag, retained old store. Restored {}",
        info.bytes, counts
    );
}

#[test]
fn confirmed_removal_refuses_foreign_files_and_preserves_siblings() {
    struct Vault(AtomicBool);
    impl Host for Vault {
        fn clear_key(&self, _: &str) -> Result<()> {
            if !self.0.swap(true, Ordering::SeqCst) {
                return Err(err("credential_unavailable"));
            }
            Ok(())
        }
    }
    let vault = Vault(AtomicBool::new(false));
    let temp = tempdir().unwrap();
    let root = WorkspaceRoot::new(temp.path()).unwrap();
    let w = root.create("a", "备份 副本", false, clock()).unwrap();
    let sibling = root.create("b", "保留", false, clock()).unwrap();
    let demo = root.create("c", "demo", true, clock()).unwrap();
    let path = temp.path().join("workspaces").join(&w.id);
    let unknown = path.join("foreign");
    let safe = temp.path().join("foreign");
    fs::write(&unknown, "unrelated text").unwrap();
    seed(&mut root.open(&w.id).unwrap());
    for (id, name, code) in [
        (&w.id, "wrong", "confirmation_required"),
        (&demo.id, "demo", "confirmation_required"),
        (&w.id, &w.name, "unexpected_file"),
    ] {
        assert_eq!(
            root.remove_personal(id, name, &vault).unwrap_err().code,
            code
        )
    }
    assert!(!vault.0.load(Ordering::SeqCst));
    fs::rename(&unknown, &safe).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&safe, &unknown).unwrap();
        assert_eq!(
            root.remove_personal(&w.id, &w.name, &vault)
                .unwrap_err()
                .code,
            "unexpected_file"
        );
        fs::remove_file(unknown).unwrap();
    }
    assert_eq!(
        root.remove_personal(&w.id, &w.name, &vault)
            .unwrap_err()
            .code,
        "credential_unavailable"
    );
    check(&root.open(&w.id).unwrap());
    root.remove_personal(&w.id, &w.name, &vault).unwrap();
    assert!(!path.exists());
    assert_eq!(fs::read_to_string(safe).unwrap(), "unrelated text");
    assert!(root.open(&sibling.id).is_ok());
    assert!(root.open(&demo.id).is_ok());
    assert_eq!(root.list().unwrap().len(), 2);
}

#[test]
fn upgrade_copy_rollback_and_future_schema_guard() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    // Build a populated schema-5 fixture in a private test directory.
    let original = dir.join("reference.sqlite");
    seed(&mut Store::open(&original).unwrap());
    let db = Connection::open(&original).unwrap();
    db.execute_batch("DROP INDEX sync_lease; DROP INDEX sync_by_source; ALTER TABLE job DROP COLUMN lease_owner;
        DROP INDEX unread; DROP INDEX notification_page; DROP INDEX report_page; DROP INDEX assessment_window;
        ALTER TABLE notification DROP COLUMN event_id; ALTER TABLE notification DROP COLUMN opened_at;
        DROP TABLE use_control; DROP TABLE archive_entry;
        ALTER TABLE artifact DROP COLUMN request_hash; ALTER TABLE artifact DROP COLUMN bytes; PRAGMA user_version=5;").unwrap();
    drop(db);
    let prior = fs::read(&original).unwrap();
    let copy = dir.join("workspace.sqlite");
    fs::copy(&original, &copy).unwrap();
    let upgraded = Store::open(&copy).unwrap();
    check(&upgraded);
    let counts = upgraded.diagnostic_counts(clock()).unwrap();
    drop(upgraded);
    let backup = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .find(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("workspace.pre-v5-")
        })
        .unwrap()
        .path();
    let counts_before = |file: &std::path::Path| {
        let db =
            Connection::open_with_flags(file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            5
        );
        assert!(
            !db.prepare("SELECT 1 FROM sqlite_master WHERE name='use_control'")
                .unwrap()
                .exists([])
                .unwrap()
        );
        assert!(
            !db.prepare("SELECT 1 FROM pragma_table_info('artifact') WHERE name='request_hash'")
                .unwrap()
                .exists([])
                .unwrap()
        );
        [
            "revision", "task", "snapshot", "note", "search", "edge", "decision",
        ]
        .map(|table| {
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
        })
    };
    let expected = counts_before(&original);
    assert_eq!(counts_before(&backup), expected);
    let broken = dir.join("interrupted.sqlite");
    fs::copy(&original, &broken).unwrap();
    Connection::open(&broken)
        .unwrap()
        .execute_batch("CREATE TABLE archive_entry(existing TEXT)")
        .unwrap();
    assert!(Store::open(&broken).is_err());
    assert_eq!(counts_before(&broken), expected);
    let rolled = dir.join("rollback.sqlite");
    fs::copy(&backup, &rolled).unwrap();
    assert_eq!(counts_before(&rolled), expected);
    let recovered = Store::open(&rolled).unwrap();
    check(&recovered);
    assert_eq!(recovered.diagnostic_counts(clock()).unwrap(), counts);
    drop(recovered);
    Connection::open(&rolled)
        .unwrap()
        .execute_batch("PRAGMA user_version=999")
        .unwrap();
    let future = fs::read(&rolled).unwrap();
    assert!(matches!(Store::open(&rolled),Err(e) if e.code=="newer_schema"));
    assert_eq!(fs::read(&rolled).unwrap(), future);
    assert_eq!(fs::read(&original).unwrap(), prior);
    println!(
        "schema 5 -> {SCHEMA}, DDL failure rolled back, restored from schema 5 copy. Revision/task/snapshot/note/search/edge/decision counts {expected:?}. Future schema untouched."
    );
}

#[test]
fn snapshot_and_object_names_alone_never_authorize_removal() {
    #[derive(Default)]
    struct Vault(AtomicBool);
    impl Host for Vault {
        fn clear_key(&self, _: &str) -> Result<()> {
            self.0.store(true, Ordering::SeqCst);
            Ok(())
        }
    }
    let temp = tempdir().unwrap();
    let root = WorkspaceRoot::new(temp.path()).unwrap();
    let w = root.create("home", "Local", false, clock()).unwrap();
    let other = root.create("second", "Other", false, clock()).unwrap();
    let dir = temp.path().join("workspaces").join(&w.id);
    let foreign = temp
        .path()
        .join("workspaces")
        .join(&other.id)
        .join("workspace.sqlite");
    let vault = Vault::default();
    let refuse = |path: &std::path::Path| {
        let original = fs::read(path).unwrap();
        let error = root.remove_personal(&w.id, &w.name, &vault).unwrap_err();
        assert_eq!(error.code, "unexpected_file");
        assert!(!vault.0.load(Ordering::SeqCst));
        assert_eq!(fs::read(path).unwrap(), original);
        assert!(root.open(&w.id).is_ok());
    };
    let objects = dir.join("objects");
    fs::create_dir_all(&objects).unwrap();
    let object = objects.join(hash("unrelated"));
    fs::write(&object, b"unrelated").unwrap();
    refuse(&object);
    fs::rename(object, temp.path().join("kept")).unwrap();
    let fallback = dir.join(format!("workspace.pre-v5-{}.sqlite", uuid::Uuid::new_v4()));
    fs::copy(&foreign, &fallback).unwrap();
    Connection::open(&fallback)
        .unwrap()
        .execute_batch("PRAGMA user_version=5")
        .unwrap();
    refuse(&fallback);
    fs::rename(&fallback, temp.path().join("unrelated.sqlite")).unwrap();
    // An independent copy with the same owner is still not a managed file.
    let db = dir.join("workspace.sqlite");
    fs::copy(&db, &fallback).unwrap();
    refuse(&fallback);
    fs::rename(&fallback, temp.path().join("independent.sqlite")).unwrap();
    // Recreate schema 7. Opening the workspace migrates it and records the
    // snapshot name, size and hash. Replacing even one byte stops removal.
    Connection::open(&db)
        .unwrap()
        .execute_batch(
            "DROP INDEX sync_lease; DROP INDEX sync_by_source;
         ALTER TABLE job DROP COLUMN lease_owner; PRAGMA user_version=7;",
        )
        .unwrap();
    drop(root.open(&w.id).unwrap());
    let backup = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .find(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("workspace.pre-v7-")
        })
        .unwrap()
        .path();
    let bytes = fs::read(&backup).unwrap();
    let mut altered = bytes.clone();
    altered[512] ^= 1;
    fs::write(&backup, altered).unwrap();
    refuse(&backup);
    fs::write(&backup, bytes).unwrap();
    // Verify the registry too. A changed PDF with its old digest as the
    // filename must survive, even if the file length did not change.
    let pdf = include_bytes!("../../../examples/two-column.pdf");
    let original = temp.path().join("original.pdf");
    fs::write(&original, pdf).unwrap();
    let mut store = root.open(&w.id).unwrap();
    let options = ImportOptions {
        format: "paper_pdf".into(),
        paper: PaperMeta {
            title: "Scoped cleanup".into(),
            doi: "10.9999/cleanup".into(),
            retain_text: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let previews = Previews::default();
    let preview = previews
        .preview_with(
            &store,
            &options,
            Some(original.clone()),
            clock(),
            extract_pdf,
        )
        .unwrap();
    previews
        .commit(&mut store, "pdf", &preview.id, &preview.hash, clock())
        .unwrap();
    drop(store);
    let managed = objects.join(hash(pdf));
    let mut changed = pdf.to_vec();
    changed[4] ^= 1;
    fs::write(&managed, changed).unwrap();
    refuse(&managed);
    fs::write(&managed, pdf).unwrap();
    root.remove_personal(&w.id, &w.name, &vault).unwrap();
    assert_eq!(fs::read(original).unwrap(), pdf);
    assert!(vault.0.load(Ordering::SeqCst));
    assert!(!dir.exists());
    assert!(root.open(&other.id).is_ok());
}
