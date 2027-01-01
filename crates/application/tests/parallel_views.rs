//! The report screen receives independent IPC calls for the archive,
//! current report, public preview and export history. Exercise the same
//! mix as concurrent requests against a real, repeatedly reopened file.
use argus_application::*;
use serde_json::{Value, json};
use std::sync::{Arc, Barrier};

struct Offline;
impl Host for Offline {}

fn open_request(mut input: Value, key: &str) -> Request {
    input["workspace"] = json!("demo");
    input["request_id"] = json!(key);
    serde_json::from_value(input).expect("valid desktop request")
}

#[test]
fn report_preview_survives_overlapping_window_requests() {
    exercise(false);
}

#[test]
fn report_preview_with_an_open_reader() {
    exercise(true);
}

fn exercise(reader: bool) {
    let temp = tempfile::tempdir().unwrap();
    let root = WorkspaceRoot::new(temp.path()).unwrap();
    root.create(
        "example",
        "应用 自检",
        true,
        "2027-01-01T08:00:00+11:00".parse().unwrap(),
    )
    .unwrap();
    let app = Desktop::new(root, Arc::new(Offline));
    let report = app
        .execute(open_request(
            json!({"op":"generate", "kind":"daily"}),
            "initial-report",
        ))
        .unwrap();
    let id = report["id"].as_str().unwrap();
    let _reader = reader.then(|| app.root.open("demo").unwrap());
    let requests = [
        json!({"op":"publication","id":id}),
        json!({"op":"artifacts"}),
        json!({"op":"report_index"}),
        json!({"op":"report","id":id}),
        json!({"op":"home"}),
        json!({"op":"generate","kind":"daily"}),
    ];
    let gate = Barrier::new(requests.len());
    const ROUNDS: usize = 36;
    let results = std::thread::scope(|scope| {
        let workers: Vec<_> = requests
            .iter()
            .enumerate()
            .map(|(worker, input)| {
                let app = &app;
                let gate = &gate;
                scope.spawn(move || {
                    let mut responses = Vec::new();
                    for turn in 0..ROUNDS {
                        let call = open_request(input.clone(), &format!("tab-{worker}-{turn}"));
                        gate.wait();
                        responses.push(app.execute(call));
                    }
                    responses
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect::<Vec<_>>()
    });
    let failures = results
        .iter()
        .enumerate()
        .flat_map(|(i, batch)| {
            batch.iter().enumerate().filter_map(move |(turn, result)| {
                result.as_ref().err().map(|reason| (i, turn, &reason.code))
            })
        })
        .collect::<Vec<_>>();
    assert!(
        failures.is_empty(),
        "desktop operation, iteration, code: {failures:?}"
    );
    let preview = results[0][0].as_ref().unwrap();
    assert_eq!(preview["fingerprint"].as_str().unwrap().len(), 64);
    assert!(results.iter().all(|batch| batch.len() == ROUNDS));
    for (turn, first) in results[0].iter().enumerate() {
        let get = |i: usize| results[i][turn].as_ref().unwrap();
        assert_eq!(first.as_ref().unwrap(), preview);
        assert_eq!(get(1), &json!([]));
        assert_eq!(get(2)["items"].as_array().unwrap().len(), 1);
        assert_eq!(get(2)["items"][0]["id"], id);
        assert_eq!(get(3), &report);
        assert_eq!(get(4)["events"], 1);
        assert_eq!(get(5), &report);
    }
    assert_eq!(app.root.open("demo").unwrap().reports().unwrap().len(), 1);
    println!(
        "PASS {ROUNDS} rounds x {} concurrent desktop requests, one report, fixed public preview, open reader={reader}",
        requests.len()
    );
}

#[test]
fn leaving_and_deleting_release_the_last_connection() {
    struct Vault;
    impl Host for Vault {
        fn clear_key(&self, _: &str) -> Result<()> {
            Ok(())
        }
    }
    let temp = tempfile::tempdir().unwrap();
    let root = WorkspaceRoot::new(temp.path()).unwrap();
    let when = demo_clock().unwrap();
    let personal = root.create("test", "工作 目录", false, when).unwrap();
    let other = root.create("other", "Other", false, when).unwrap();
    let app = Desktop::new(root, Arc::new(Vault));
    let run = |input| app.execute(serde_json::from_value(input).unwrap());
    let home = |id: &str| run(json!({"op":"home","workspace":id})).unwrap();
    let base = temp.path().join("workspaces");
    let wal = |id: &str| base.join(id).join("workspace.sqlite-wal").is_file();

    // On this bundled SQLite build, a clean last close removes the WAL.
    home(&personal.id);
    assert!(wal(&personal.id));
    home(&other.id);
    assert!(!wal(&personal.id));
    assert!(wal(&other.id));
    run(json!({"op":"list"})).unwrap();
    assert!(!wal(&other.id));

    home(&personal.id);
    run(json!({
        "op":"delete_workspace","workspace":personal.id,
        "request_id":"confirmed","confirmation":personal.name
    }))
    .unwrap();
    assert!(!base.join(&personal.id).exists());
    assert_eq!(app.root.list().unwrap().len(), 1);
    home(&other.id);
    assert!(wal(&other.id));
    app.shutdown().unwrap();
    assert!(!wal(&other.id));
    assert_eq!(app.root.open(&other.id).unwrap().id().unwrap(), other.id);
}
