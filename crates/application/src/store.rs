use crate::*;
use argus_domain::*;
use rusqlite::backup::Backup;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::Path,
    time::Duration,
};

pub struct Store {
    pub(crate) db: Connection,
}
pub const SCHEMA: i64 = 8;
pub(crate) const MIGRATIONS: &[&str] = &[
    include_str!("../../../migrations/sqlite/001.sql"),
    include_str!("../../../migrations/sqlite/002.sql"),
    include_str!("../../../migrations/sqlite/003.sql"),
    include_str!("../../../migrations/sqlite/004.sql"),
    include_str!("../../../migrations/sqlite/005.sql"),
    include_str!("../../../migrations/sqlite/006.sql"),
    include_str!("../../../migrations/sqlite/007.sql"),
    include_str!("../../../migrations/sqlite/008.sql"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Stats {
    pub added: usize,
    pub components: usize,
    pub duplicates: usize,
    pub skipped: usize,
    pub alerts: usize,
    pub events: usize,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Issue {
    pub row: usize,
    pub code: String,
}
#[derive(Debug, Default)]
pub(crate) struct Run<'a> {
    pub source: &'a str,
    pub raw_hash: &'a str,
    pub cursor: Option<&'a str>,
    pub etag: Option<&'a str>,
    pub issues: &'a [Issue],
    pub next_due: Option<i64>,
    pub lease: Option<&'a jobs::Lease<'a>>,
    pub job: Option<&'a ImportJob>,
    pub pdf: Option<&'a [u8]>,
}
pub(crate) fn integrity(db: &Connection) -> Result<()> {
    if db.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))? != "ok"
        || db.prepare("PRAGMA foreign_key_check")?.exists([])?
    {
        return Err(err("corrupt_backup"));
    }
    Ok(())
}
pub(crate) fn online_copy(src: &Connection, path: &Path) -> Result<()> {
    let mut dst = Connection::open(path)?;
    Backup::new(src, &mut dst)?.run_to_completion(128, Duration::from_millis(5), None)?;
    integrity(&dst)
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if path.is_symlink() {
            return Err(err("unsafe_path"));
        }
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(8))?;
        db.execute_batch(
            "PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY;",
        )?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if !(0..=SCHEMA).contains(&version) {
            return Err(err("newer_schema"));
        }
        let snapshot = if version != 0 && version < SCHEMA {
            let backup = path.with_extension(format!("pre-v{version}-{}.sqlite", Uuid::new_v4()));
            online_copy(&db, &backup)?;
            // Only a successful migration can authorize future removal of
            // this exact snapshot. Failed migrations leave it untouched.
            let name = backup
                .file_name()
                .ok_or_else(|| err("unsafe_path"))?
                .to_string_lossy();
            Some((
                format!("migration_copy/{name}"),
                (backup.metadata()?.len(), file_hash(&backup)?),
            ))
        } else {
            None
        };
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON;",
        )?;
        if version < SCHEMA {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let actual: usize = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
            for migration in MIGRATIONS.iter().skip(actual) {
                tx.execute_batch(migration)?;
            }
            if let Some((key, stamp)) = snapshot {
                put(&tx, &key, &stamp)?;
            }
            if actual == 0 {
                put(&tx, "workspace_id", &Uuid::new_v4().to_string())?;
            }
            if actual > 0 && actual < 3 {
                migrate_graph(&tx)?
            }
            if actual > 0 && actual < 4 {
                migrate_claims(&tx)?
            }
            if actual > 0 && actual < 5 {
                migrate_papers(&tx)?
            }
            integrity(&tx)?;
            tx.commit()?;
        }
        recover_objects(&mut db)?;
        db.set_prepared_statement_cache_capacity(96);
        Ok(Self { db })
    }
    pub fn id(&self) -> Result<String> {
        setting(&self.db, "workspace_id")
    }
    pub fn ingest(&mut self, id: &str, source: &str, batch: &Batch, now: Time) -> Result<Stats> {
        self.accept(
            id,
            batch,
            Run {
                source,
                ..Run::default()
            },
            now,
        )
    }
    pub(crate) fn accept(
        &mut self,
        id: &str,
        batch: &Batch,
        run: Run<'_>,
        now: Time,
    ) -> Result<Stats> {
        let request = digest(
            "ingest",
            &(run.source, run.raw_hash, run.cursor, batch, run.issues),
        )?;
        let pdf = run.pdf.is_some();
        let result = once(&mut self.db, id, &request, now, |tx| {
            apply_batch(tx, id, batch, run, now)
        });
        if pdf {
            // The receipt (or rollback) is final. Interrupted cleanup will
            // resume at the next open without changing the business result.
            if recover_objects(&mut self.db).is_err() {
                let _ = audit(&self.db, now, "attachment_cleanup", "workspace", "retry");
            }
        }
        result
    }
    pub fn refresh_due(&mut self, now: Time) -> Result<usize> {
        let expired:Vec<String>=rows(&self.db,
           "SELECT DISTINCT json_quote(t.event_id) FROM task t JOIN event_view e ON e.id=t.event_id WHERE
           ((json_extract(t.body,'$.state')='deferred' OR json_extract(t.body,'$.selected_ref') IS NOT NULL) AND unixepoch(json_extract(t.body,'$.until'))<=?1)
           OR (instr(t.body,'epss_percentile')>0 AND unixepoch(json_extract(e.body,'$.signals.score_date'),'+8 days')<=?1)",
           [now.timestamp()])?;
        if !expired.is_empty() {
            let tx = self
                .db
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            for id in &expired {
                project(&tx, id, now, true)?;
            }
            audit(&tx, now, "refresh_due", "tasks", "ok")?;
            tx.commit()?;
        }
        Ok(expired.len())
    }
    pub fn notifications(&self) -> Result<Vec<Alert>> {
        rows(
            &self.db,
            "SELECT body FROM notification ORDER BY at DESC,key",
            [],
        )
    }
    pub fn rebuild(&mut self, request: &str, now: Time) -> Result<usize> {
        once(&mut self.db, request, "rebuild", now, |tx| {
            tx.execute_batch(
                "DELETE FROM study_identifier; DELETE FROM search; DELETE FROM evidence_claim; DELETE FROM task; DELETE FROM assessment; DELETE FROM edge;
                DELETE FROM event_ref; DELETE FROM affected_product; DELETE FROM event_view;",
            )?;
            let mut ids = BTreeSet::new();
            let mut q = tx.prepare("SELECT seq,body FROM revision ORDER BY seq")?;
            let mut r = q.query([])?;
            while let Some(row) = r.next()? {
                let mut a: Article = decode(&row.get::<_, String>(1)?)?;
                if let Some(mapped) = mapping(tx, &a.evidence_id, now)? {
                    a.event_id = mapped;
                }
                index_article(tx, &a, row.get(0)?)?;
                ids.insert(a.event_id);
            }
            rebuild_other_graphs(tx)?;
            for id in &ids {
                project(tx, id, now, false)?;
            }
            audit(tx, now, "rebuild", "workspace", "ok")?;
            Ok(ids.len())
        })
    }
    pub fn decide(&mut self, mut d: Decision, now: Time) -> Result<Task> {
        d.actor = "local".into();
        let id = d.request_id.clone();
        let h = digest(
            "decision",
            &(
                &d.task_id,
                d.expected_version,
                d.action,
                &d.reason,
                &d.owner,
                d.until,
                &d.evidence_refs,
                &d.selected_ref,
            ),
        )?;
        d.at = now;
        once(&mut self.db, &id, &h, now, |tx| {
            let t = stored_task(tx, &d.task_id)?;
            if t.row_version != d.expected_version {
                return Err(error_detail("version_conflict", json!({"current":t})));
            }
            transition(&t, &d).map_err(err)?;
            tx.execute(
                "INSERT INTO decision(request,task_id,event_id,at,body) VALUES(?,?,?,?,?)",
                params![
                    d.request_id,
                    t.id,
                    t.event_id,
                    now.timestamp_micros(),
                    encode(&d)?
                ],
            )?;
            project(tx, &t.event_id, now, true)?;
            let updated = stored_task(tx, &t.id)?;
            if updated.row_version <= t.row_version {
                return Err(err("invalid_evidence"));
            }
            audit(tx, now, "decision", &t.id, "ok")?;
            Ok(updated)
        })
    }
}

pub(crate) fn stored_task(db: &Connection, id: &str) -> Result<Task> {
    let b: Option<String> = db
        .query_row("SELECT body FROM task WHERE id=?", [id], |r| r.get(0))
        .optional()?;
    decode(&b.ok_or_else(|| err("not_found"))?)
}
pub(crate) fn mapping(db: &Connection, id: &str, at: Time) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT target FROM event_link WHERE ref=? AND at<=? ORDER BY at DESC,seq DESC LIMIT 1",
            params![id, at.timestamp_micros()],
            |r| r.get(0),
        )
        .optional()?)
}
pub(crate) fn index_article(db: &Connection, a: &Article, seq: i64) -> Result<()> {
    index_paper(db, a)?;
    index_claims(db, a)?;
    db.prepare_cached("INSERT OR IGNORE INTO event_ref VALUES(?,?)")?
        .execute(params![a.evidence_id, a.event_id])?;
    let text = format!(
        "{} {} {} {} {} {} {}",
        a.event_id,
        a.external_id,
        a.product,
        a.title,
        a.text,
        a.aliases.join(" "),
        a.related.join(" ")
    );
    db.prepare_cached("INSERT INTO search(rowid,ref,content) VALUES(?,?,?)")?
        .execute(params![seq, a.evidence_id, text])?;
    for product in a.products() {
        db.prepare_cached("INSERT OR IGNORE INTO affected_product VALUES(?,?)")?
            .execute(params![product, a.event_id])?;
    }
    Ok(())
}

fn apply_batch(
    tx: &Transaction<'_>,
    id: &str,
    batch: &Batch,
    run: Run<'_>,
    now: Time,
) -> Result<Stats> {
    let mut stats = Stats {
        skipped: run.issues.len(),
        ..Stats::default()
    };
    let mut affected = BTreeSet::new();
    let time = now.timestamp_micros();
    if let Some(lease) = run.lease {
        lease.complete(tx, id)?;
    }
    tx.execute(
        "INSERT INTO sync_run VALUES(?,?,?,'ok',?,0,0,?)",
        params![id, run.source, time, run.cursor, stats.skipped],
    )?;
    for issue in run.issues {
        tx.prepare_cached("INSERT OR IGNORE INTO quarantine VALUES(?,?,?)")?
            .execute(params![id, issue.row, issue.code])?;
    }

    let total = batch.articles.len() + batch.components.len();
    let mut written = 0;
    for a in &batch.articles {
        if let Some(job) = run.job {
            job.advance("writing", written, total)?;
        }
        written += 1;
        if !valid_id(&a.evidence_id)
            || !valid_id(&a.event_id)
            || !valid_id(&a.external_id)
            || a.title.trim().is_empty()
            || a.text.len() > 1_048_576
            || a.title.len() > 8192
            || a.observed_at > now
        {
            return Err(err("invalid_article"));
        }
        if let Some(bytes) = run.pdf {
            if a.kind != Kind::Paper
                || a.meta["pdf"].as_str() != Some(run.raw_hash)
                || batch.articles.len() != 1
            {
                return Err(err("invalid_pdf"));
            }
            store_pdf(tx, run.raw_hash, bytes)?;
        }
        let raw = encode(a)?;
        let raw_hash = if run.raw_hash.is_empty() {
            hash(&raw)
        } else {
            run.raw_hash.into()
        };
        let key = a.document();
        let digest = a.content_hash();
        let mut lookup=tx.prepare_cached("SELECT id,document,digest FROM revision WHERE id=?1 OR (document=?2 AND digest=?3) ORDER BY id=?1 DESC LIMIT 1")?;
        let existing = lookup
            .query_row(params![a.evidence_id, key, digest], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .optional()?;
        let reference = match existing {
            Some((actual, d, h)) => {
                if d != key || digest != h {
                    return Err(err("id_conflict"));
                }
                stats.duplicates += 1;

                actual
            }
            None => {
                tx.prepare_cached("INSERT INTO revision(id,event_id,document,source,external,observed,published,digest,raw_hash,body) VALUES(?,?,?,?,?,?,?,?,?,?)")?
                   .execute(params![a.evidence_id,a.event_id,key,a.source,a.external_id,a.observed_at.timestamp_micros(),
                         a.published_at.map(|t|t.timestamp_micros()),digest,raw_hash,raw])?;
                let seq = tx.last_insert_rowid();
                let prior:Option<String>=tx.prepare_cached(
                    "SELECT l.target FROM event_link l JOIN revision r ON r.id=l.ref WHERE r.document=?1 AND l.at<=?2 ORDER BY l.at DESC,l.seq DESC LIMIT 1"
                )?.query_row(params![key,time],|r|r.get(0)).optional()?;
                if a.kind == Kind::Paper
                    && let Some(digest) = a.meta["pdf"].as_str()
                {
                    let data = load_pdf(tx, digest)?;
                    tx.execute(
                        "INSERT OR IGNORE INTO attachment VALUES(?,?,?,'application/pdf')",
                        params![a.evidence_id, digest, data.len()],
                    )?;
                }
                let prior = prior.or(paper_target(tx, a)?);
                if let Some(target) = prior.filter(|v| v != &a.event_id) {
                    tx.execute("INSERT INTO event_link(ref,original,target,at,reason,request) VALUES(?,?,?,?,?,?)",params![a.evidence_id,a.event_id,target,time,"follow_document",id])?;
                    let mut mapped = a.clone();
                    mapped.event_id = target;
                    index_article(tx, &mapped, seq)?;
                    affected.insert(mapped.event_id);
                } else {
                    index_article(tx, a, seq)?;
                    affected.insert(a.event_id.clone());
                }
                stats.added += 1;
                a.evidence_id.clone()
            }
        };
        tx.prepare_cached("INSERT OR IGNORE INTO observation VALUES(?,?,?,?,?)")?
            .execute(params![id, reference, a.evidence_id, raw_hash, time])?;
    }
    let mut snapshots: BTreeMap<&str, Vec<&Component>> = BTreeMap::new();
    for c in &batch.components {
        if !valid_id(&c.snapshot)
            || !valid_id(&c.asset)
            || !valid_id(&c.product)
            || c.observed_at > now
            || c.collected_at > c.observed_at
        {
            return Err(err("invalid_inventory"));
        }
        snapshots.entry(&c.snapshot).or_default().push(c);
    }
    let mut products = HashSet::new();
    for (snapshot, items) in snapshots {
        let c = items[0];
        let fingerprint = if inventory_format(run.source) {
            // Import snapshot IDs bind file bytes, project, scope and column map.
            hash(snapshot)
        } else {
            hash(encode(&items)?)
        };
        if let Some(existing) = tx
            .prepare_cached("SELECT digest FROM snapshot WHERE id=?")?
            .query_row([snapshot], |r| r.get::<_, String>(0))
            .optional()?
        {
            if existing != fingerprint {
                return Err(err("snapshot_conflict"));
            }
            written += items.len();
            stats.duplicates += items.len();
            continue;
        }
        tx.prepare_cached("INSERT INTO snapshot VALUES(?,?,?,?,?,?)")?
            .execute(params![
                snapshot,
                c.observed_at.timestamp_micros(),
                c.collected_at.timestamp_micros(),
                c.coverage,
                run.source,
                fingerprint
            ])?;
        let mut keys = HashSet::new();
        for c in items {
            if let Some(job) = run.job {
                job.advance("writing", written, total)?;
            }
            written += 1;
            let k = c.key();
            if !keys.insert(k.clone()) {
                return Err(err("ambiguous_component"));
            }
            let general = product_key("", &c.product);
            let package = c.product_key();
            tx.prepare_cached("INSERT INTO component(snapshot,component_key,product,package,observed,collected,body) VALUES(?,?,?,?,?,?,?)")?
                .execute(params![snapshot,k,general,package,c.observed_at.timestamp_micros(),c.collected_at.timestamp_micros(),encode(c)?])?;
            index_inventory_graph(tx, &k)?;
            products.insert(general);
            products.insert(package);
            stats.components += 1;
        }
    }
    if let Some(job) = run.job {
        job.advance("writing", total, total)?;
    }
    let projection = std::time::Instant::now();
    for product in products {
        for item in tx
            .prepare_cached("SELECT event_id FROM affected_product WHERE product=?")?
            .query_map([&product], |r| r.get::<_, String>(0))?
        {
            affected.insert(item?);
        }
    }
    stats.events = affected.len();
    for (index, event_id) in affected.into_iter().enumerate() {
        if let Some(job) = run.job {
            job.advance("recomputing", index, stats.events)?;
        }
        stats.alerts += project(tx, &event_id, now, true)?;
    }
    if let Some(job) = run.job {
        job.commit_gate(projection)?;
    }
    tx.execute(
        "UPDATE sync_run SET added=?,duplicates=? WHERE id=?",
        params![stats.added + stats.components, stats.duplicates, id],
    )?;
    // A file import may use the same format as an enabled subscription.
    // Only an authenticated job lease can advance that subscription's health.
    if run.lease.is_some() {
        tx.execute(
            "UPDATE source SET last_success=?1,cursor=coalesce(?2,cursor),etag=coalesce(?3,etag),
            failures=0,error=NULL,isolated=isolated+?4,next_due=?5 WHERE id=?6",
            params![
                time,
                run.cursor,
                run.etag,
                stats.skipped,
                run.next_due,
                run.source
            ],
        )?;
    }
    audit(tx, now, "import", id, "ok")?;
    Ok(stats)
}
pub(crate) fn event_batch(db: &Connection, id: &str, at: Time, historical: bool) -> Result<Batch> {
    let mut articles: Vec<Article> = if historical {
        rows(db,"SELECT r.body FROM revision r WHERE (r.event_id=?1 OR r.id IN (SELECT ref FROM event_link WHERE target=?1)) AND r.observed<=?2
            AND coalesce((SELECT target FROM event_link l WHERE l.ref=r.id AND l.at<=?2 ORDER BY l.at DESC,l.seq DESC LIMIT 1),r.event_id)=?1 ORDER BY r.observed,r.seq",params![id,at.timestamp_micros()])?
    } else {
        rows(
            db,
            "SELECT r.body FROM event_ref f JOIN revision r ON r.id=f.ref WHERE f.event_id=? AND r.observed<=? ORDER BY r.observed,r.seq",
            params![id, at.timestamp_micros()],
        )?
    };
    let mut products = BTreeSet::new();
    for a in &mut articles {
        a.event_id = id.to_string();
        products.extend(a.products());
        if let Some(r) = &a.cites
            && let Some(actual) = db
                .prepare_cached("SELECT o.revision FROM observation o JOIN revision r ON r.id=o.revision WHERE o.ref=? AND r.observed<=? ORDER BY o.at LIMIT 1")?
                .query_row(params![r,at.timestamp_micros()], |row| row.get(0))
                .optional()?
        {
            a.cites = Some(actual)
        }
    }
    let mut components: Vec<Component> = vec![];
    let mut seen = HashSet::new();
    for product in products {
        let items: Vec<Component> = rows(
            db,
            "SELECT body FROM component WHERE (product=?1 OR package=?1) AND observed<=?2 ORDER BY observed,seq",
            params![product, at.timestamp_micros()],
        )?;
        for c in items {
            if seen.insert((c.key(), c.snapshot.clone())) {
                components.push(c)
            }
        }
    }
    Ok(Batch {
        articles,
        components,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Detail {
    pub articles: Vec<Article>,
    pub components: Vec<Component>,
    pub frame: Frame,
    pub decisions: Vec<Decision>,
    pub notes: Vec<Value>,
    pub policies: Vec<Policy>,
}
pub(crate) fn detail_at(
    db: &Connection,
    id: &str,
    at: Time,
    historical: bool,
    latest_rules: bool,
) -> Result<Detail> {
    let batch = event_batch(db, id, at, historical)?;
    let decisions = rows(
        db,
        "SELECT body FROM decision WHERE event_id=? AND at<=? ORDER BY at,seq",
        params![id, at.timestamp_micros()],
    )?;
    let mut policies: Vec<Policy> = rows(
        db,
        "SELECT body FROM policy WHERE at<=? ORDER BY at,seq",
        [at.timestamp_micros()],
    )?;
    if latest_rules
        && let Some(mut p) = rows::<Policy, _>(
            db,
            "SELECT body FROM policy ORDER BY at DESC,seq DESC LIMIT 1",
            [],
        )?
        .pop()
    {
        p.at = at;
        policies.push(p);
    }
    let notes = rows(
        db,
        "SELECT json_object('id',id,'ref',ref,'text',text,'kind',kind,'at',at) FROM note WHERE event_id=? AND at<=? ORDER BY at DESC,rowid DESC",
        params![id, at.timestamp_micros()],
    )?;
    let mut effective = None;
    if db
        .prepare_cached("SELECT 1 FROM event_link WHERE target=? AND at<=? LIMIT 1")?
        .exists(params![id, at.timestamp_micros()])?
    {
        let mut linked = batch.clone();
        for a in &mut linked.articles {
            if let Some(t)=db.prepare_cached("SELECT at FROM event_link WHERE ref=? AND target=? AND at<=? ORDER BY seq DESC LIMIT 1")?
                .query_row(params![a.evidence_id,id,at.timestamp_micros()],|r|r.get::<_,i64>(0)).optional()?{
                a.observed_at=a.observed_at.max(from_micros(t)?);
            }
        }
        effective = Some(linked);
    }
    let frame = replay(
        effective.as_ref().unwrap_or(&batch),
        &decisions,
        &policies,
        at,
    );
    Ok(Detail {
        articles: batch.articles,
        components: batch.components,
        decisions,
        frame,
        notes,
        policies,
    })
}

pub(crate) fn project(db: &Connection, id: &str, at: Time, notify: bool) -> Result<usize> {
    let d = detail_at(db, id, at, false, false)?;
    for sql in [
        "DELETE FROM event_view WHERE id=?",
        "DELETE FROM task WHERE event_id=?",
        "DELETE FROM assessment WHERE event_id=?",
        "DELETE FROM edge WHERE event_id=?",
    ] {
        db.prepare_cached(sql)?.execute([id])?;
    }
    for e in &d.frame.events {
        db.prepare_cached("INSERT INTO event_view VALUES(?,?,?,?)")?
            .execute(params![
                e.id,
                e.latest.timestamp_micros(),
                e.current,
                encode(e)?
            ])?;
    }
    for task in &d.frame.tasks {
        db.prepare_cached("INSERT INTO task VALUES(?,?,?,?,?)")?
            .execute(params![
                task.id,
                id,
                rank(&task.priority),
                task.updated_at.timestamp_micros(),
                encode(task)?
            ])?;
    }
    for task in &d.frame.history {
        db.prepare_cached("INSERT INTO assessment VALUES(?,?,?,?,?)")?
            .execute(params![
                task.id,
                task.row_version,
                id,
                task.updated_at.timestamp_micros(),
                encode(task)?
            ])?;
    }
    index_event_graph(db, &d)?;
    let mut count = 0;
    if notify {
        for a in &d.frame.alerts {
            count+=db.prepare_cached("INSERT OR IGNORE INTO notification(key,task_id,channel,at,body,event_id) VALUES(?,?,?,?,?,?)")?
                .execute(params![a.key,a.task_id,a.channel,a.at.timestamp_micros(),encode(a)?,id])?;
        }
    }
    Ok(count)
}

#[cfg(test)]
mod recovery {
    use super::*;
    #[test]
    fn terminate_mid_batch_and_resume() {
        let now = "2027-01-01T00:00:00Z".parse().unwrap();
        let first = offline_example().unwrap();
        let mut batch = Batch::default();
        for n in 0..180 {
            let mut doc = first.articles[0].clone();
            doc.external_id = format!("BX-{n}");
            doc.evidence_id = format!("source-{n}");
            doc.event_id = doc.external_id.clone();
            doc.product = format!("item-{n}");
            batch.articles.push(doc);
        }
        const KEY: &str = "ARGUS_TEST_ABRUPT_EXIT_DIR";
        if let Some(dir) = std::env::var_os(KEY) {
            let mut db = Store::open(&Path::new(&dir).join("recovery.db")).unwrap();
            db.db
                .update_hook(Some(
                    |_: rusqlite::hooks::Action, _: &str, table: &str, row: i64| {
                        if table == "revision" && row == 90 {
                            std::process::exit(74)
                        }
                    },
                ))
                .unwrap();
            let _ = db.ingest("second", "offline", &batch, now);
            panic!("fault was not triggered")
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.db");
        let mut db = Store::open(&path).unwrap();
        db.ingest("first", "offline", &first, now).unwrap();
        drop(db);
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "store::recovery::terminate_mid_batch_and_resume"])
            .env(KEY, dir.path())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(74));
        let mut recovered = Store::open(&path).unwrap();
        integrity(&recovered.db).unwrap();
        assert_eq!(
            recovered
                .events(&Query::default(), now)
                .unwrap()
                .items
                .len(),
            1
        );
        assert!(
            !recovered
                .db
                .prepare("SELECT 1 FROM sync_run WHERE id='second'")
                .unwrap()
                .exists([])
                .unwrap()
        );
        let mut baseline = Store::open(&dir.path().join("clean.db")).unwrap();
        baseline.ingest("first", "offline", &first, now).unwrap();
        assert_eq!(
            baseline.ingest("second", "offline", &batch, now).unwrap(),
            recovered.ingest("second", "offline", &batch, now).unwrap()
        );
        let q = Query {
            limit: Some(200),
            ..Default::default()
        };
        assert_eq!(
            recovered.events(&q, now).unwrap().items,
            baseline.events(&q, now).unwrap().items
        );
        assert_eq!(
            recovered.notifications().unwrap(),
            baseline.notifications().unwrap()
        );
    }
}

#[cfg(test)]
mod paginated_recovery {
    use super::*;
    use url::Url;

    /// Deterministic HTTP-shaped responses, with the same offset rules as FIRST.
    struct Pages;
    impl Transport for Pages {
        fn fetch(&self, url: &Url, tag: Option<&str>) -> Result<Download> {
            assert_eq!(url.host_str(), Some("api.first.org"));
            assert!(tag.is_none());
            let offset: usize = url
                .query_pairs()
                .find(|(k, _)| k == "offset")
                .map(|(_, v)| v.parse().unwrap())
                .unwrap_or(0);
            assert!(matches!(offset, 0 | 10 | 20));
            let data = (offset..offset + 10)
                .map(|n| {
                    json!({
                        "cve":format!("CVE-2099-{}",4000+n),"date":"2026-12-29",
                        "epss":"0.013","percentile":"0.50"
                    })
                })
                .collect::<Vec<_>>();
            Ok(Download {
                status: 200,
                bytes: serde_json::to_vec(&json!({"data":data,"offset":offset,"total":30}))
                    .unwrap(),
                etag: Some("\"training\"".into()),
                next: None,
                content_type: "application/json".into(),
                retry_after: None,
            })
        }
    }
    fn create(path: &Path, at: Time) -> Store {
        let mut db = Store::open(path).unwrap();
        db.save_preferences(
            "online",
            Preferences {
                online: true,
                ..Default::default()
            },
            at,
        )
        .unwrap();
        let mut source = catalog().into_iter().find(|s| s.id == "epss").unwrap();
        source.enabled = true;
        db.configure_source("settings", source, at).unwrap();
        let first = db.sync("page1", "epss", at, &Pages).unwrap();
        assert_eq!(first.stats.unwrap().added, 10);
        db
    }
    fn state(db: &Store) -> (usize, usize, usize, Option<String>) {
        let counts = |table: &str| {
            db.db
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
                .unwrap()
        };
        (
            counts("revision"),
            counts("observation"),
            counts("sync_run"),
            db.sources()
                .unwrap()
                .into_iter()
                .find(|h| h.config.id == "epss")
                .unwrap()
                .cursor,
        )
    }
    #[test]
    fn interrupted_network_page_retains_committed_offset_and_resumes_in_place() {
        let at: Time = "2026-12-29T15:30:00+11:00".parse().unwrap();
        let second = at + chrono::Duration::seconds(20);
        let retry = second + chrono::Duration::seconds(120);
        let end = retry + chrono::Duration::seconds(20);
        const CHILD: &str = "ARGUS_TEST_INTERRUPTED_PAGE";
        if let Some(path) = std::env::var_os(CHILD) {
            let mut db = Store::open(Path::new(&path)).unwrap();
            db.db
                .update_hook(Some(
                    |_: rusqlite::hooks::Action, _: &str, table: &str, row: i64| {
                        if table == "revision" && row == 15 {
                            std::process::exit(75)
                        }
                    },
                ))
                .unwrap();
            let _ = db.sync("page2", "epss", second, &Pages);
            panic!("exit hook was not reached")
        }
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("interrupted.sqlite");
        let first = create(&path, at);
        assert_eq!(state(&first), (10, 10, 1, Some("10".to_owned())));
        drop(first);
        let status=std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact","store::paginated_recovery::interrupted_network_page_retains_committed_offset_and_resumes_in_place"])
            .env(CHILD,&path).status().unwrap();
        assert_eq!(status.code(), Some(75));
        let mut resumed = Store::open(&path).unwrap();
        integrity(&resumed.db).unwrap();
        assert_eq!(state(&resumed), (10, 10, 1, Some("10".to_owned())));
        assert_eq!(
            resumed.due_syncs(retry).unwrap(),
            vec![("page2".to_owned(), "epss".to_owned())]
        );
        let mut baseline = create(&temp.path().join("uninterrupted.sqlite"), at);
        for db in [&mut baseline, &mut resumed] {
            assert_eq!(
                db.sync("page2", "epss", retry, &Pages)
                    .unwrap()
                    .stats
                    .unwrap()
                    .added,
                10
            );
            assert_eq!(state(db), (20, 20, 2, Some("20".to_owned())));
            assert_eq!(
                db.sync("page3", "epss", end, &Pages)
                    .unwrap()
                    .stats
                    .unwrap()
                    .added,
                10
            );
            assert_eq!(state(db), (30, 30, 3, Some(String::new())));
        }
        let query = Query::default();
        assert_eq!(
            resumed.events(&query, end).unwrap().items,
            baseline.events(&query, end).unwrap().items
        );
        let evidence = |store: &Store| -> Vec<Article> {
            rows(&store.db, "SELECT body FROM revision ORDER BY id", []).unwrap()
        };
        assert_eq!(evidence(&resumed), evidence(&baseline));
        println!(
            "After exit 75 on row 15, committed offset 10. Retried offsets 10, 20. All 30 events and source revisions match the uninterrupted database."
        );
    }
}
