//! Deterministic, offline load fixture. All rows go through the product ingestion path.
use argus_application::*;
use argus_domain::{Article, Batch, Component, Time};
use chrono::Duration;
use rusqlite::Connection;
use serde_json::json;
use std::{
    fs,
    io::{self, BufRead},
    path::Path,
    sync::Arc,
    time::Instant,
};

const SEED: u32 = 764203;
const NAME: &str = "离线性能测试";
const EPOCH: &str = "2026-12-01T08:00:00+11:00";

fn elapsed(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}
fn article(n: u32, revision: u32, date: Time) -> Article {
    let special = n == 0;
    let code = format!("LAB-{n:05}");
    let topic = (n * 7919 + SEED) % 97;
    let kind = if special || revision == 0 || revision == 4 {
        "advisory"
    } else {
        "reprint"
    };
    let product = if !special && (revision > 0 || n <= 883) {
        format!("Orchid-{n:05}")
    } else {
        String::new()
    };
    let source = if kind == "reprint" {
        format!("mirror-{revision}")
    } else {
        "lab-vendor".to_owned()
    };
    let seen = date - Duration::seconds(((19_999 - n) * 20 + (4 - revision)) as i64);
    let mut item:Article=serde_json::from_value(json!({
        "event_id":code, "evidence_id":format!("{code}-R{revision}"),"external_id":code,
        "source":source,"kind":kind, "product":product,
        "title":format!("更新通告 {topic:02} · Orchid {n:05} / revision {revision}"),
        "text":format!("系统维护与兼容性 · 通告组{topic:02}。 Release notes {topic:02}. Package {code} edition {revision}. No network needed."),
        "revision":revision+1,"observed_at":seen,"published_at":seen-Duration::minutes(20),
        "public":true, "redistributable":false
    })).unwrap();
    if special {
        // 5 supporting revisions + 114 common identifiers + center = 120 nodes.
        // Each revision independently mentions 47 identifiers = 240 incident edges.
        item.related = (0..47)
            .map(|i| format!("REF-{:03}", (i + 47 * revision) % 114))
            .collect()
    } else {
        if kind == "reprint" {
            item.cites = Some(format!("{code}-R0"));
        }
        if revision == 4 && n <= 3000 {
            item.rules.push(argus_domain::Rule {
                introduced: Some("1.0.0".into()),
                fixed: Some("1.2.0".into()),
                ..Default::default()
            });
        }
        if revision == 4 && n == 1 {
            item.aliases.push("LAB-ALIAS-A".into());
        }
    }
    item
}
fn component(n: u32, date: Time) -> Component {
    let seen = date - Duration::days(6);
    let product = if n <= 3000 {
        format!("Orchid-{n:05}")
    } else {
        format!("Birch-{n:05}")
    };
    serde_json::from_value(json!({
        "snapshot":"lab-seed","asset":format!("lab-host-{:03}", n%500),
        "platform":"linux","product":product,"version":"1.1.0","critical":n%10==1,
        "observed_at":seen,"collected_at":seen,"coverage":"complete"
    }))
    .unwrap()
}
fn prepare(dir: &Path) -> Result<()> {
    fs::create_dir(dir)?;
    let now = EPOCH.parse::<Time>().unwrap();
    let start = Instant::now();
    let root = WorkspaceRoot::new(dir)?;
    let w = root.create("benchmark-764203", NAME, false, now)?;
    let mut db = root.open(&w.id)?;
    let first_db_ms = elapsed(start);
    db.ingest(
        "inventory",
        "lab",
        &Batch {
            components: (1..=20_000).map(|n| component(n, now)).collect(),
            ..Default::default()
        },
        now,
    )?;
    for chunk in 0..20 {
        let batch = Batch {
            articles: (chunk * 1000..(chunk + 1) * 1000)
                .flat_map(|n| (0..5).map(move |rev| article(n, rev, now)))
                .collect(),
            ..Default::default()
        };
        let stats = db.ingest(&format!("import-{chunk}"), "lab", &batch, now)?;
        assert_eq!(stats.added, 5000);
        eprintln!(
            "{} revisions, {} edges, {:.2}s",
            (chunk + 1) * 5000,
            db.edge_count()?,
            elapsed(start) / 1000.
        );
    }
    drop(db);
    let mut record = check(dir)?;
    record["first_db_ms"] = json!(first_db_ms);
    record["prepare_ms"] = json!(elapsed(start));
    fs::write(
        dir.join("fixture.json"),
        serde_json::to_vec_pretty(&record)?,
    )?;
    println!("{record}");
    Ok(())
}
fn workspace(dir: &Path) -> Result<(WorkspaceRoot, Workspace)> {
    let root = WorkspaceRoot::new(dir)?;
    let list = root.list()?;
    assert_eq!(list.len(), 1);
    let w = list[0].clone();
    assert_eq!(w.name, NAME);
    Ok((root, w))
}
fn check(dir: &Path) -> Result<serde_json::Value> {
    let (root, w) = workspace(dir)?;
    let store = root.open(&w.id)?;
    let path = dir.join("workspaces").join(&w.id).join("workspace.sqlite");
    let db = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut sizes = json!({});
    for (table, expected) in [
        ("component", 20000),
        ("revision", 100000),
        ("event_view", 20000),
        ("task", 3000),
        ("edge", 300000),
        ("search", 100000),
    ] {
        let count = db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
            r.get::<_, u32>(0)
        })?;
        eprintln!("{table} {count}");
        assert_eq!(count, expected, "{table}");
        sizes[table] = json!(count);
    }
    let graph = store.graph(
        &GraphQuery {
            event_id: "LAB-00000".into(),
            ..Default::default()
        },
        None,
        EPOCH.parse().unwrap(),
    )?;
    assert_eq!((graph.nodes.len(), graph.edges.len()), (120, 240));
    let prefs = store.preferences()?;
    assert!(!prefs.online);
    Ok(
        json!({"seed":SEED,"counts":sizes,"graph":[graph.nodes.len(),graph.edges.len()],"bytes":fs::metadata(path)?.len(),"date":EPOCH,"workspace":w.id,"online":prefs.online}),
    )
}
fn bulk(dir: &Path, count: usize) -> Result<()> {
    use std::fmt::Write;
    let (_, w) = workspace(dir)?;
    let seed = dir.join("workspaces").join(&w.id).join("workspace.sqlite");
    assert!(
        seed.with_extension("sqlite-wal").metadata().is_err()
            || seed.with_extension("sqlite-wal").metadata()?.len() == 0
    );
    let t: Time = EPOCH.parse().unwrap();
    let at = t + Duration::days(1);
    for iteration in 1..=count {
        let sample = tempfile::tempdir_in(dir)?;
        let mut csv = String::from("asset,product,platform,version,collected_at,coverage\n");
        for n in 1..=10_000 {
            let product = if n <= 3000 { "Orchid" } else { "Birch" };
            writeln!(
                csv,
                "new-{n:05},{product}-{n:05},linux,1.2.0,2026-12-01T09:40:00+11:00,complete"
            )
            .unwrap();
        }
        let inventory = sample.path().join("年度 样本.csv");
        fs::write(&inventory, csv)?;
        let path = sample.path().join("snapshot.sqlite");
        fs::copy(&seed, &path)?;
        let mut db = Store::open(&path)?;
        let previews = Previews::default();
        let options = ImportOptions {
            format: "device_csv".into(),
            ..Default::default()
        };
        let before = Instant::now();
        let p = previews.preview(&db, &options, Some(inventory), at)?;
        let preview_ms = elapsed(before);
        assert_eq!((p.components, p.duplicates, p.issues.len()), (10000, 0, 0));
        let result = previews.commit(&mut db, "bulk", &p.id, &p.hash, at)?;
        let elapsed_ms = elapsed(before);
        let status = previews.status(&w.id, &p.id)?;
        assert_eq!(status.phase, "done");
        assert_eq!((result.components, result.events), (10_000, 3000));
        drop(db);
        let verify = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        assert_eq!(
            verify.query_row("SELECT count(*) FROM component", [], |r| r.get::<_, i64>(0))?,
            30000
        );
        assert_eq!(
            verify.query_row("SELECT count(*) FROM task", [], |r| r.get::<_, i64>(0))?,
            6000
        );
        println!(
            "{}",
            json!({"scenario":"bulk","iteration":iteration,"elapsed_ms":elapsed_ms,
            "preview_ms":preview_ms,"projection_ms":status.projection_ms,
            "excluding_projection_ms":elapsed_ms-status.projection_ms,
            "rows":result.components,"events":result.events})
        );
    }
    Ok(())
}
fn setup(dir: &Path) -> Result<()> {
    for iteration in 1..=20 {
        let tmp = tempfile::tempdir_in(dir)?;
        let path = tmp.path().join("fresh.sqlite");
        let before = Instant::now();
        drop(Store::open(&path)?);
        println!(
            "{}",
            json!({"scenario":"create","iteration":iteration,"elapsed_ms":elapsed(before)})
        );
        let path = tmp.path().join("v5.sqlite");
        let c = Connection::open(&path)?;
        for script in [
            include_str!("../../../migrations/sqlite/001.sql"),
            include_str!("../../../migrations/sqlite/002.sql"),
            include_str!("../../../migrations/sqlite/003.sql"),
            include_str!("../../../migrations/sqlite/004.sql"),
            include_str!("../../../migrations/sqlite/005.sql"),
        ] {
            c.execute_batch(script)?;
        }
        drop(c);
        let before = Instant::now();
        drop(Store::open(&path)?);
        println!(
            "{}",
            json!({"scenario":"migrate","iteration":iteration,"elapsed_ms":elapsed(before)})
        );
    }
    Ok(())
}
struct BenchHost;
impl Host for BenchHost {}
fn serve(dir: &Path) -> Result<()> {
    let (root, _) = workspace(dir)?;
    let app = Desktop::new(root, Arc::new(BenchHost));
    for line in io::stdin().lock().lines() {
        let result = app.execute(serde_json::from_str(&line?)?);
        println!("{}", serde_json::to_string(&result)?);
    }
    Ok(())
}
fn main() -> Result<()> {
    let args = std::env::args_os().collect::<Vec<_>>();
    assert_eq!(
        args.len(),
        3,
        "benchmark prepare|check|serve|bulk|setup PATH"
    );
    let dir = Path::new(&args[2]);
    match args[1].to_str().unwrap() {
        "prepare" => prepare(dir),
        "check" => {
            println!("{}", check(dir)?);
            Ok(())
        }
        "serve" => serve(dir),
        "bulk" => bulk(dir, 20),
        "trial" => bulk(dir, 1),
        "setup" => setup(dir),
        _ => panic!("unknown operation"),
    }
}
