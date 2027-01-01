use argus_application::*;
use argus_domain::*;
use serde_json::json;
use std::path::Path;
fn at() -> Time {
    "2026-12-30T11:00:00+11:00".parse().unwrap()
}
fn opts(format: &str) -> ImportOptions {
    ImportOptions {
        format: format.into(),
        project: "client".into(),
        scope: "source".into(),
        ..Default::default()
    }
}
fn parse(format: &str, value: serde_json::Value) -> Parsed {
    decode_import(&opts(format), &serde_json::to_vec(&value).unwrap(), at()).unwrap()
}
#[test]
fn equivalent_sboms_remain_independently_traceable() {
    let cdx = json!({"bomFormat":"CycloneDX","specVersion":"1.6","components":[{"type":"library","name":"Ink","version":"1.2.9","purl":"pkg:npm/ink@1.2.9","bom-ref":"library-1","licenses":[{"license":{"id":"MIT"}}]}],"dependencies":[{"ref":"library-1","dependsOn":["lib-core"]}]});
    let spdx = json!({"spdxVersion":"SPDX-2.3","packages":[{"name":"ink","SPDXID":"SPDXRef-lib","versionInfo":"1.2.9","licenseConcluded":"MIT","externalRefs":[{"referenceType":"purl","referenceLocator":"pkg:npm/ink@1.2.9"}]}],"relationships":[{"spdxElementId":"SPDXRef-lib","relationshipType":"DEPENDS_ON","relatedSpdxElement":"SPDXRef-core"}]});
    let first = parse("cyclonedx", cdx.clone()).batch;
    let second = parse("spdx", spdx).batch;
    let a = &first.components[0];
    let b = &second.components[0];
    assert_eq!(a.key(), b.key());
    assert_ne!(a.snapshot, b.snapshot);
    assert_eq!(a.product, "ink");
    assert_eq!(a.license, b.license);
    assert_eq!(a.dependencies, ["lib-core"]);
    assert_eq!(b.dependencies, ["SPDXRef-core"]);
    let mut cfg = opts("cyclonedx");
    cfg.project = "another".into();
    let other = decode_import(&cfg, &serde_json::to_vec(&cdx).unwrap(), at()).unwrap();
    assert_ne!(other.batch.components[0].key(), a.key());
    let mut db = Store::open(Path::new(":memory:")).unwrap();
    db.ingest("a", "cyclonedx", &first, at()).unwrap();
    db.ingest("b", "spdx", &second, at()).unwrap();
    assert_eq!(db.inventory(at(), "", 0).unwrap().len(), 1);
}
#[test]
fn lock_graphs_and_no_scripts() {
    let lock = json!({"lockfileVersion":3,"packages":{"":{"dependencies":{"a":"1"},"devDependencies":{"d":"2"},"scripts":{"postinstall":"should never run"}},"node_modules/a":{"version":"1.2.0","dependencies":{"b":"1"}},"node_modules/b":{"version":"1.1.2"},"node_modules/d":{"version":"2","dev":true}}});
    let pkg = parse("npm_lock", lock).batch;
    let b = pkg.components.iter().find(|c| c.product == "b").unwrap();
    assert_eq!(b.dependency, "transitive");
    assert_eq!(b.path, ["client", "a", "b"]);
    assert!(
        pkg.components
            .iter()
            .any(|c| c.product == "d" && c.dependency == "development")
    );
    let cargo = br#"version=4
[[package]]
name="client"
version="0.1.0"
dependencies=["ink"]
[[package]]
name="ink"
source="registry+https://example.invalid/index"
version="1.0.0"
dependencies=["core 1.2.9"]
[[package]]
name="core"
source="registry+https://example.invalid/index"
version="1.2.9""#;
    let rust = decode_import(&opts("cargo_lock"), cargo, at()).unwrap();
    assert_eq!(
        rust.batch
            .components
            .iter()
            .find(|c| c.product == "core")
            .unwrap()
            .path,
        ["client", "ink", "core"]
    );
    let uv = br#"version=1
[[package]]
name="client"
source={editable="."}
dependencies=[{name="ink"}]
[[package]]
name="ink"
version="1.2.3"
source={registry="https://example.invalid"}
"#;
    let python = decode_import(&opts("uv_lock"), uv, at()).unwrap();
    assert_eq!(python.batch.components[0].ecosystem, "pypi");
    assert_eq!(python.batch.components[0].dependency, "direct");
    assert!(decode_import(&opts("unsupported_lock"), b"scripts", at()).is_err());
    assert!(decode_import(&opts("npm_lock"), br#"{"lockfileVersion":1}"#, at()).is_err());
}
#[test]
fn mapping_and_incomplete_rows() {
    let mut opt = opts("device_csv");
    opt.mapping.insert("asset".into(), "id".into());
    let parsed=decode_import(&opt,b"id,product,platform,version,collected_at,coverage\nMAC,Ink,macos,,2026-12-30T00:00:00Z,complete\n,Ink,unknown,2.0,2026-12-30T00:00:00Z,partial",at()).unwrap();
    assert!(parsed.batch.components[0].version.is_none());
    assert_eq!(parsed.issues.len(), 1);
    assert_eq!(parsed.issues[0].row, 3);
    assert_eq!(parsed.batch.components[0].asset, "MAC");
}
#[test]
fn priorities_late_snapshots_and_transition_idempotency() {
    let mut db = Store::open(Path::new(":memory:")).unwrap();
    let mut first = offline_example().unwrap();
    let late = first.components.split_off(2);
    first.articles.last_mut().unwrap().signals.kev = Some(true);
    db.ingest("initial", "stream", &first, at()).unwrap();
    let mac = db.tasks(20).unwrap().remove(0);
    assert_eq!(mac.priority, "P0");
    assert_eq!(mac.state, State::Reopened);
    assert!(mac.reasons.contains(&"kev".into()));
    let mut d = Decision {
        task_id: mac.id.clone(),
        action: Action::Claim,
        actor: "ignored".into(),
        owner: "A".into(),
        reason: "planned".into(),
        at: at(),
        until: None,
        request_id: "plan".into(),
        evidence_refs: mac.evidence_refs.clone(),
        expected_version: mac.row_version,
        selected_ref: None,
    };
    let plan = db.decide(d.clone(), at()).unwrap();
    assert_eq!(plan.state, State::InProgress);
    assert_eq!(db.decide(d.clone(), at()).unwrap(), plan);
    d.request_id = "stale".into();
    assert_eq!(
        db.decide(d.clone(), at()).unwrap_err().code,
        "version_conflict"
    );
    d.expected_version = plan.row_version;
    d.request_id = "done".into();
    d.action = Action::Submit;
    let before = db.decide(d, at()).unwrap();
    assert_eq!(before.state, State::PendingVerification);
    let newer = at() + chrono::Duration::minutes(1);
    let mut repaired = late.clone();
    for c in &mut repaired {
        c.observed_at = newer;
    }
    db.ingest(
        "fix",
        "stream",
        &Batch {
            components: repaired,
            articles: vec![],
        },
        newer,
    )
    .unwrap();
    let mut old = first.components[0].clone();
    old.snapshot = "late".into();
    old.observed_at = newer + chrono::Duration::minutes(30);
    db.ingest(
        "late",
        "stream",
        &Batch {
            components: vec![old.clone()],
            articles: vec![],
        },
        old.observed_at,
    )
    .unwrap();
    let history = db.detail("SC-042", old.observed_at, false).unwrap();
    let current = history
        .frame
        .tasks
        .iter()
        .find(|v| v.platform == "macos")
        .unwrap();
    assert_eq!(current.state, State::Verified);
    assert_eq!(current.installed.as_deref(), Some("4.8.4"));
    assert_eq!(db.notifications().unwrap().len(), 1);
    assert_eq!(history.decisions.len(), 2)
}

#[test]
fn offline_ecosystem_zip_quarantines_invalid_members_and_rejects_traversal() {
    use std::io::{Cursor, Write};
    let archive = |name: &str| {
        let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (key, body) in [
            (
                name,
                r#"{"id":"FL-129","affected":[{"package":{"ecosystem":"PyPI","name":"ink"},"ranges":[{"type":"ECOSYSTEM","events":[{"introduced":"1.0"},{"fixed":"2.0"},{"introduced":"4.0"},{"fixed":"4.1"}]}]}]}"#,
            ),
            ("bad.json", "{"),
        ] {
            out.start_file(key, zip::write::SimpleFileOptions::default())
                .unwrap();
            out.write_all(body.as_bytes()).unwrap();
        }
        out.finish().unwrap().into_inner()
    };
    let mut data = osv_archive(&archive("PyPI/FL-129.json"), at()).unwrap();
    assert_eq!(data.issues.len(), 1);
    assert_eq!(data.issues[0].row, 2);
    assert_eq!(data.batch.articles[0].rules.len(), 2);
    let mut dev = offline_example().unwrap().components.remove(0);
    dev.product = "Ink".into();
    dev.ecosystem = "pypi".into();
    dev.version = Some("4.1rc1".into());
    data.batch.components.push(dev);
    let t = replay(&data.batch, &[], &[], at()).tasks.remove(0);
    assert_eq!(t.fixed.as_deref(), Some("4.1"));
    assert_eq!(t.state, State::Open);
    assert_eq!(
        osv_archive(&archive("../bad.json"), at()).unwrap_err().code,
        "unsafe_archive"
    );
}
#[test]
fn priority_evidence_expiry_and_deferral() {
    let mut b = offline_example().unwrap();
    b.components.truncate(2);
    let doc = b.articles.last_mut().unwrap();
    doc.signals.percentile = Some(0.97);
    doc.signals.epss = Some(0.01);
    doc.signals.score_date = Some("2026-12-27".into());
    let mut db = Store::open(Path::new(":memory:")).unwrap();
    db.ingest("risk", "stream", &b, at()).unwrap();
    let t = db.tasks(8).unwrap().remove(0);
    assert_eq!(t.priority, "P1");
    assert!(t.reasons.contains(&"epss_percentile".into()));
    let tomorrow = at() + chrono::Duration::days(1);
    let mut d = Decision {
        task_id: t.id.clone(),
        expected_version: t.row_version,
        request_id: "waiting".into(),
        action: Action::Defer,
        actor: "local".into(),
        owner: "a".into(),
        reason: "scheduled downtime".into(),
        at: at(),
        evidence_refs: t.evidence_refs.clone(),
        until: None,
        selected_ref: None,
    };
    assert!(db.decide(d.clone(), at()).is_err());
    d.until = Some(tomorrow);
    assert_eq!(db.decide(d, at()).unwrap().state, State::Deferred);
    assert_eq!(db.refresh_due(at()).unwrap(), 0);
    assert_eq!(db.refresh_due(tomorrow).unwrap(), 1);
    assert_eq!(db.tasks(8).unwrap()[0].state, State::Open);
    assert_eq!(db.refresh_due(at() + chrono::Duration::days(6)).unwrap(), 1);
    let aged = db.tasks(8).unwrap().remove(0);
    assert_eq!(aged.priority, "P2");
    assert!(aged.reasons.contains(&"epss_stale".into()));
    b.articles.last_mut().unwrap().signals = Signals::default();
    let unscored = replay(&b, &[], &[], at()).tasks.remove(0);
    assert_eq!(unscored.priority, "P2");
    assert!(unscored.reasons.contains(&"epss_missing".into()));
    b.articles.last_mut().unwrap().signals.kev = Some(true);
    let mac = b
        .components
        .iter_mut()
        .find(|c| c.platform == "macos")
        .unwrap();
    mac.critical = true;
    mac.version = None;
    let uncertain = replay(&b, &[], &[], at()).tasks.remove(0);
    assert_eq!(uncertain.state, State::NeedsReview);
    assert_eq!(uncertain.priority, "review_first");
    b.components.clear();
    assert!(replay(&b, &[], &[], at()).tasks.is_empty());
}
#[test]
fn identical_names_in_independent_workspaces_never_share_state() {
    let mut left = Store::open(Path::new(":memory:")).unwrap();
    let mut right = Store::open(Path::new(":memory:")).unwrap();
    let mut b = offline_example().unwrap();
    let fixed = b.components.split_off(2);
    for db in [&mut left, &mut right] {
        db.ingest("same-id", "stream", &b, at()).unwrap();
    }
    let before = right.tasks(20).unwrap();
    let alerts = right.notifications().unwrap();
    left.ingest(
        "update",
        "stream",
        &Batch {
            articles: vec![],
            components: fixed,
        },
        at(),
    )
    .unwrap();
    assert_ne!(left.tasks(20).unwrap(), before);
    assert_eq!(right.tasks(20).unwrap(), before);
    assert_eq!(right.notifications().unwrap(), alerts);
    assert_ne!(
        left.snapshots(at(), 0).unwrap(),
        right.snapshots(at(), 0).unwrap()
    );
}

#[test]
fn repair_advice_follows_the_observed_maintenance_line() {
    let mut batch = parse(
        "osv",
        json!({
            "id":"LAB-LINES", "summary":"Separate release branches",
            "affected":[{"package":{"ecosystem":"npm","name":"willow"},"ranges":[{
                "type":"SEMVER","events":[{"introduced":"1.2.0"},{"fixed":"1.2.8"},
                    {"introduced":"2.1.0"},{"fixed":"2.1.9"}]}]}]
        }),
    )
    .batch;
    batch.components = parse("device_json",json!([
        {"asset":"A","platform":"linux","product":"willow","ecosystem":"npm","version":"1.2.9","collected_at":"2026-12-27T10:00:00Z","coverage":"complete"},
        {"asset":"B","platform":"linux","product":"willow","ecosystem":"npm","version":"2.1.0","collected_at":"2026-12-27T10:00:00Z","coverage":"complete"},
        {"asset":"C","platform":"linux","product":"willow","ecosystem":"npm","version":"2.1.9","collected_at":"2026-12-27T10:00:00Z","coverage":"complete"}
    ])).batch.components;
    for _ in 0..2 {
        let f = replay(&batch, &[], &[], at());
        for (asset, state, fixed) in [
            ("A", State::Unaffected, "1.2.8"),
            ("B", State::Open, "2.1.9"),
            ("C", State::Unaffected, "2.1.9"),
        ] {
            let row = f.tasks.iter().find(|r| r.asset == asset).unwrap();
            assert_eq!(row.state, state);
            assert_eq!(row.fixed.as_deref(), Some(fixed), "{asset}");
        }
        batch.articles[0].rules.reverse();
    }
}

#[test]
fn debian_backports_require_the_correct_distribution_and_revision() {
    let mut batch = parse(
        "osv",
        json!({
            "id":"LAB-BACKPORT","summary":"Backported fix in revision 3",
            "affected":[{"package":{"ecosystem":"Debian:12","name":"cedar-lab"},"ranges":[{
                "type":"ECOSYSTEM","events":[{"introduced":"0"},{"fixed":"1:2.4.1-2+deb12u3"}]}]}]
        }),
    )
    .batch;
    batch.components = parse("device_json",json!([
        {"asset":"before","platform":"linux","purl":"pkg:deb/debian/cedar-lab@1%3A2.4.1-2%2Bdeb12u2?arch=amd64&distro=bookworm","collected_at":"2026-12-27T10:00:00Z","coverage":"complete"},
        {"asset":"after","platform":"linux","product":"cedar-lab","ecosystem":"deb","distro":"Debian:12","version":"1:2.4.1-2+deb12u3","collected_at":"2026-12-27T10:00:00Z","coverage":"complete"},
        {"asset":"other","platform":"linux","product":"cedar-lab","ecosystem":"deb","distro":"debian-13","version":"1:2.4.1-2","collected_at":"2026-12-27T10:00:00Z","coverage":"complete"},
        {"asset":"check","platform":"linux","purl":"pkg:deb/debian/cedar-lab@1%3A2.4.1-2","collected_at":"2026-12-27T10:00:00Z","coverage":"complete"}
    ])).batch.components;
    assert_eq!(batch.components.len(), 4);
    let f = replay(&batch, &[], &[], at());
    assert_eq!(f.tasks.len(), 3);
    for (asset, state) in [
        ("before", State::Open),
        ("after", State::Unaffected),
        ("check", State::NeedsReview),
    ] {
        let row = f.tasks.iter().find(|r| r.asset == asset).unwrap();
        assert_eq!(row.state, state);
        if asset != "check" {
            assert!(row.comparator.contains("debversion"));
        }
    }
    assert_eq!(
        compare("debian", "2:1.0~rc2-3", "1:9.9-2"),
        Some(std::cmp::Ordering::Greater)
    );
    assert_eq!(
        compare("debian", "1.2~rc2-1", "1.2-1"),
        Some(std::cmp::Ordering::Less)
    );
    assert_eq!(
        compare("debian", "1.2-1+deb12u10", "1.2-1+deb12u9"),
        Some(std::cmp::Ordering::Greater)
    );
    assert_eq!(compare("debian", "unknown", "1.2-1"), None);
}

#[test]
fn github_exact_match_cannot_expand_into_all_versions_below_the_fix() {
    let mut batch = parse(
        "ghsa",
        json!([{
            "ghsa_id":"GHSA-lab1-2222-3333","summary":"One release only",
            "vulnerabilities":[{"package":{"ecosystem":"npm","name":"willow"},
               "vulnerable_version_range":"= 1.5.2", "first_patched_version":"1.5.3"}]
        }]),
    )
    .batch;
    batch.components = parse("device_json",json!([
        {"asset":"A","platform":"linux","product":"willow","ecosystem":"npm","version":"1.5.1","collected_at":"2026-12-27T10:00:00Z","coverage":"complete"},
        {"asset":"B","platform":"linux","product":"willow","ecosystem":"npm","version":"1.5.2","collected_at":"2026-12-27T10:00:00Z","coverage":"complete"}
    ])).batch.components;
    let f = replay(&batch, &[], &[], at());
    assert_eq!(
        f.tasks.iter().find(|t| t.asset == "A").unwrap().state,
        State::Unaffected
    );
    assert_eq!(
        f.tasks.iter().find(|t| t.asset == "B").unwrap().state,
        State::Open
    );
}
