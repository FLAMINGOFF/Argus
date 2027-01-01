use argus_domain::*;
use serde_json::{Value, json};

fn input(case: &Value, events: Value) -> Batch {
    parse_stream(&json!({
        "advisory_id": case["advisory_id"], "product":case["product"], "events": events
    }))
    .unwrap()
}

fn check(batch: &Batch, expected: &[Value]) {
    let mut previous_alerts = 0;
    for cp in expected {
        let time = cp["as_of"].as_str().unwrap().parse().unwrap();
        let frame = replay(batch, &[], &[], time);
        assert_eq!(
            frame.events.len(),
            cp["event_count"].as_u64().unwrap() as usize
        );
        let event = &frame.events[0];
        assert_eq!(event.revisions, cp["official_revisions"]);
        assert_eq!(event.reprints, cp["reprint_count"]);
        assert_eq!(event.origins, cp["independent_origins"]);
        assert_eq!(event.current, cp["advisory_ref"]);
        let mut new = vec![];
        for task in &frame.tasks {
            assert_eq!(task.advisory_ref, cp["advisory_ref"]);
            assert_eq!(task.inventory_ref, cp["inventory_ref"]);
            let actual =
                json!({"installed":task.installed, "fixed":task.fixed, "state":task.state});
            assert_eq!(actual, cp[&task.platform], "{}", cp["id"]);
            if task.state == State::NeedsReview {
                assert!(task.outstanding)
            }
        }
        assert_eq!(frame.tasks.len(), 2);
        for alert in &frame.alerts[previous_alerts..] {
            new.push(alert.platform.clone());
        }
        assert_eq!(json!(new), cp["new_upgrade_alerts"]);
        previous_alerts = frame.alerts.len();
    }
}

#[test]
fn fixture_and_missing_branch() {
    let case: Value = serde_json::from_str(include_str!("../../../fixtures/sc-042.json")).unwrap();
    let expected = case["checkpoints"].as_array().unwrap();
    let batch = input(&case, case["events"].clone());
    check(&batch, expected);
    let mut events = case["events"].as_array().unwrap().clone();
    events.retain(|e| e["observed_at"].as_str() <= expected[2]["as_of"].as_str());
    events.push(case["missing_version_case"]["event"].clone());
    let mut branch = expected[..3].to_vec();
    branch.push(case["missing_version_case"]["checkpoint"].clone());
    check(&input(&case, json!(events)), &branch);
    check(&batch, expected);
    assert_eq!(
        replay(
            &batch,
            &[],
            &[],
            "2026-12-29T08:27:00+11:00".parse().unwrap()
        )
        .events[0]
            .current,
        "adv-v1"
    );
}

#[test]
fn every_permutation_and_duplicates() {
    let case: Value = serde_json::from_str(include_str!("../../../examples/offline.json")).unwrap();
    let mut xs = case["events"].as_array().unwrap().clone();
    let at = "2030-01-01T00:00:00Z".parse().unwrap();
    let baseline = replay(&input(&case, json!(xs)), &[], &[], at);
    fn permute(case: &Value, xs: &mut [Value], n: usize, at: Time, base: &Frame) {
        if n == 1 {
            let mut v = xs.to_vec();
            v.extend_from_slice(xs);
            let current = replay(&input(case, json!(v)), &[], &[], at);
            assert_eq!(current.tasks, base.tasks);
            assert_eq!(current.alerts, base.alerts);
            return;
        }
        for i in 0..n {
            xs.swap(i, n - 1);
            permute(case, xs, n - 1, at, base);
            xs.swap(i, n - 1);
        }
    }
    let n = xs.len();
    permute(&case, &mut xs, n, at, &baseline);
}

#[test]
fn different_product_platform_and_branch() {
    let mut sample: Value =
        serde_json::from_str(include_str!("../../../examples/offline.json")).unwrap();
    sample["advisory_id"] = json!("QN-9");
    sample["product"] = json!("Quill");
    let data = sample
        .to_string()
        .replace("macos", "freebsd")
        .replace("windows", "android")
        .replace("4.8.3", "12.1.9")
        .replace("4.8.4", "12.1.10");
    let batch = parse_stream(&serde_json::from_str(&data).unwrap()).unwrap();
    let frame = replay(
        &batch,
        &[],
        &[],
        "2026-12-29T08:31:00+11:00".parse().unwrap(),
    );
    assert_eq!(frame.tasks[0].platform, "freebsd");
    assert_eq!(frame.tasks[0].state, State::Reopened);
    assert_eq!(frame.tasks[1].state, State::Unaffected);
    assert_eq!(frame.events[0].id, "QN-9");
}
