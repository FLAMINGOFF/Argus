use argus_application::{ImportOptions, Previews, Store};
use argus_domain::{State, Task, Time};
use std::path::Path;

#[test]
fn documented_files_use_the_same_preview_and_commit_as_the_desktop() {
    let files = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/quickstart")
        .canonicalize()
        .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("workspace.sqlite");
    let when: Time = "2025-09-03T01:00:00Z".parse().unwrap();
    let previews = Previews::default();
    let lookup =
        |rows: &[Task], name: &str| rows.iter().find(|row| row.asset == name).unwrap().clone();
    for (step, file) in [
        "01-advisory.json",
        "02-inventory.csv",
        "03-follow-up.csv",
        "02-inventory.csv",
    ]
    .into_iter()
    .enumerate()
    {
        let now = when + chrono::Duration::seconds(step as i64);
        let mut store = Store::open(&path).unwrap();
        let opts = ImportOptions {
            format: if step == 0 { "vendor" } else { "device_csv" }.into(),
            ..Default::default()
        };
        let p = previews
            .preview(&store, &opts, Some(files.join(file)), now)
            .unwrap();
        assert!(p.issues.is_empty());
        let stats = (p.articles, p.components, p.unknown, p.duplicates);
        assert_eq!(
            stats,
            [(1, 0, 0, 0), (0, 3, 1, 0), (0, 3, 0, 0), (0, 3, 1, 3)][step]
        );
        previews
            .commit(
                &mut store,
                &format!("quickstart-{step}"),
                &p.id,
                &p.hash,
                now,
            )
            .unwrap();
        let rows = store.tasks(10).unwrap();
        if step == 0 {
            assert!(rows.is_empty());
            continue;
        }
        assert_eq!(rows.len(), 3);
        let red = lookup(&rows, "lab-red");
        assert_eq!(red.fixed.as_deref(), Some("1.3.0"));
        assert_eq!(lookup(&rows, "lab-blue").state, State::Unaffected);
        if step == 1 {
            assert_eq!(red.state, State::Open);
            assert_eq!(red.priority, "P1");
            assert_eq!(lookup(&rows, "lab-green").state, State::NeedsReview);
        } else {
            assert_eq!(red.state, State::Verified);
            assert_eq!(red.installed.as_deref(), Some("1.3.0"));
            assert_eq!(lookup(&rows, "lab-green").state, State::Unaffected);
        }
    }
}
