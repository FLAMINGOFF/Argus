//! Personal source queue. Each attempt holds a distinct (owner, attempt)
//! lease. No database lock is held while the remote source is contacted.
use crate::*;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

#[derive(Debug)]
pub(crate) struct Worker {
    id: String,
    closing: AtomicBool,
}
impl Default for Worker {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            closing: AtomicBool::new(false),
        }
    }
}
impl Worker {
    pub(crate) fn stop(&self) {
        self.closing.store(true, Ordering::Release)
    }
    pub(crate) fn ready(&self) -> Result<()> {
        if self.closing.load(Ordering::Acquire) {
            return Err(err("interrupted"));
        }
        Ok(())
    }
}

const LEASE_US: i64 = 90_000_000;
#[derive(Debug)]
pub(crate) struct Lease<'a> {
    owner: &'a Worker,
    id: &'a str,
    attempt: u32,
    start: Instant,
    clock: Time,
}
fn stale(db: &Connection, id: &str) -> Result<Error> {
    let (cancelled, reason): (bool, Option<String>) =
        db.query_row("SELECT cancelled,error FROM job WHERE id=?", [id], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
    Ok(err(if reason.as_deref() == Some("access_revoked") {
        "access_revoked"
    } else if cancelled {
        "cancelled"
    } else {
        "lease_expired"
    }))
}
impl Lease<'_> {
    fn now(&self) -> i64 {
        self.clock.timestamp_micros() + self.start.elapsed().as_micros() as i64
    }
    fn checkpoint(&self, db: &Connection, progress: u32) -> Result<()> {
        self.owner.ready()?;
        let now = self.now();
        if db.execute("UPDATE job SET heartbeat=?1,lease_until=?2,progress=?3
            WHERE id=?4 AND lease_owner=?5 AND attempt=?6 AND status='running' AND cancelled=0 AND lease_until>=?1",
            params![now,now+LEASE_US,progress,self.id,self.owner.id,self.attempt])?!=1{
            return Err(stale(db,self.id)?)
        }
        Ok(())
    }
    pub(crate) fn complete(&self, tx: &Transaction<'_>, id: &str) -> Result<()> {
        self.owner.ready()?;
        if self.id!=id || tx.execute("UPDATE job SET status='done',progress=100,heartbeat=?1,lease_until=NULL,lease_owner=NULL,next_run=NULL
               WHERE id=?2 AND lease_owner=?3 AND attempt=?4 AND status='running' AND cancelled=0 AND lease_until>=?1",
               params![self.now(),id,self.owner.id,self.attempt])?!=1 {
            return Err(stale(tx,id)?);
        }
        let p: Preferences = setting(tx, "preferences")?;
        if !p.online {
            return Err(err("offline"));
        }
        Ok(())
    }
    fn failure(
        &self,
        db: &mut Connection,
        source: &str,
        e: Error,
        retry_after: u64,
    ) -> Result<SyncResult> {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let retry = e.retryable && self.attempt < 4;
        let jitter = u64::from(hash(self.id).as_bytes()[0]) % 11;
        let wait =
            (30 * (1u64 << self.attempt.min(5)) + jitter).max(retry_after.min(u32::MAX as u64));
        let due = from_micros(self.now() + wait as i64 * 1_000_000)?;
        let status = if retry { "retry" } else { "failed" };
        if tx.execute(
            "UPDATE job SET status=?1,error=?2,lease_until=NULL,lease_owner=NULL,next_run=?3,heartbeat=?4
             WHERE id=?5 AND lease_owner=?6 AND attempt=?7 AND status='running' AND cancelled=0 AND lease_until>=?4",
            params![status,e.code,due.timestamp_micros(),self.now(),self.id,self.owner.id,self.attempt])?!=1{
            return Err(stale(&tx,self.id)?);
        }
        tx.execute(
            "UPDATE source SET failures=failures+1,error=?,next_due=? WHERE id=?",
            params![e.code, due.timestamp_micros(), source],
        )?;
        audit(&tx, self.clock, "sync", source, &e.code)?;
        tx.commit()?;
        Ok(SyncResult {
            job_id: self.id.into(),
            status: status.into(),
            stats: None,
            error: Some(e.code),
            next: retry.then_some(due),
        })
    }
}

struct Observed<'a, T> {
    inner: &'a T,
    db: &'a Connection,
    lease: &'a Lease<'a>,
}
impl<T: Transport> Transport for Observed<'_, T> {
    fn fetch(&self, url: &url::Url, tag: Option<&str>) -> Result<Download> {
        self.lease.checkpoint(self.db, 10)?;
        let response = self.inner.fetch(url, tag)?;
        self.lease.checkpoint(self.db, 60)?;
        Ok(response)
    }
}
pub(crate) fn revoke(tx: &Transaction<'_>, source: Option<&str>) -> Result<()> {
    tx.execute(
        "UPDATE job SET status='cancelled',cancelled=1,error='access_revoked',lease_owner=NULL,lease_until=NULL,next_run=NULL
         WHERE kind='sync' AND status IN ('retry','running') AND (?1 IS NULL OR subject=?1)",[source])?;
    Ok(())
}

impl Store {
    pub fn job_log(&self) -> Result<Value> {
        let jobs:Vec<Value>=rows(&self.db,
            "SELECT json_object('id',id,'source',subject,'status',status,'attempt',attempt,'progress',progress,
             'heartbeat',heartbeat,'next_run',next_run,'error',error,'at',at) FROM job ORDER BY at DESC,rowid DESC LIMIT 100",[])?;
        let issues: Vec<Value> = rows(
            &self.db,
            "SELECT json_object('run',run,'row',row_no,'code',code) FROM quarantine ORDER BY rowid DESC LIMIT 100",
            [],
        )?;
        Ok(json!({"jobs":jobs,"issues":issues}))
    }
    pub fn cancel(&mut self, request: &str, job: &str, at: Time) -> Result<Value> {
        once(&mut self.db, request, &digest("cancel", &job)?, at, |tx| {
            let changed=tx.execute(
                "UPDATE job SET cancelled=1,status='cancelled',error='cancelled',lease_owner=NULL,lease_until=NULL,next_run=NULL
                 WHERE id=? AND status IN ('running','retry')",[job])?;
            if changed > 0 {
                // Only this attempt chain is cancelled. Do not immediately
                // restart on the next tick or override a longer server delay.
                tx.execute("UPDATE source SET next_due=max(coalesce(next_due,0),?1+60000000*json_extract(config,'$.interval_minutes'))
                     WHERE id=(SELECT subject FROM job WHERE id=?2)",params![at.timestamp_micros(),job])?;
                audit(tx, at, "cancel", job, "cancelled")?;
            }
            Ok(json!({"cancelled":changed>0}))
        })
    }

    pub fn sync(
        &mut self,
        id: &str,
        source: &str,
        at: Time,
        transport: &impl Transport,
    ) -> Result<SyncResult> {
        self.sync_for(id, source, at, transport, &Worker::default())
    }
    pub(crate) fn sync_for(
        &mut self,
        id: &str,
        source: &str,
        at: Time,
        transport: &impl Transport,
        worker: &Worker,
    ) -> Result<SyncResult> {
        if !valid_id(id) {
            return Err(err("missing_request_id"));
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        worker.ready()?;
        let now = at.timestamp_micros();
        let old: Option<(String, String, Option<i64>, Option<String>)> = tx
            .query_row(
                "SELECT subject,status,next_run,error FROM job WHERE id=?",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        let resuming = old.is_some();
        if let Some((original, status, next, error)) = old {
            if original != source {
                return Err(err("request_conflict"));
            }
            if status != "retry" || next.is_some_and(|next| next > now) {
                let stats = if status == "done" {
                    rows(&tx, "SELECT body FROM receipt WHERE id=?", [id])?.pop()
                } else {
                    None
                };
                return Ok(SyncResult {
                    job_id: id.into(),
                    status,
                    stats,
                    error,
                    next: next.map(from_micros).transpose()?,
                });
            }
        }
        if tx
            .prepare("SELECT 1 FROM receipt WHERE id=?")?
            .exists([id])?
        {
            return Err(err("request_conflict"));
        }
        if !setting::<Preferences>(&tx, "preferences")?.online || setting::<bool>(&tx, "demo")? {
            return Err(err("offline"));
        }
        let (config, cursor, etag) = tx
            .query_row(
                "SELECT config,cursor,etag FROM source WHERE id=?",
                [source],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, Option<String>>(2)?,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| err("source_disabled"))?;
        let cfg: Source = decode(&config)?;
        if !cfg.enabled || !cfg.save {
            return Err(err("source_disabled"));
        }
        validate_source(&cfg)?;
        if resuming {
            tx.execute("UPDATE job SET attempt=attempt+1,status='running',error=NULL,progress=1,next_run=NULL,
                lease_until=?1,heartbeat=?2,lease_owner=?3 WHERE id=?4",params![now+LEASE_US,now,worker.id,id])?;
        } else {
            if tx
                .prepare("SELECT 1 FROM source WHERE id=? AND error='rate_limited' AND next_due>?")?
                .exists(params![source, now])?
            {
                return Err(err("rate_limited"));
            }
            if tx
                .prepare("SELECT 1 FROM job WHERE subject=? AND status IN ('running','retry')")?
                .exists([source])?
            {
                return Err(err("busy"));
            }
            tx.execute("INSERT INTO job(id,kind,subject,status,at,attempt,lease_until,heartbeat,lease_owner,progress)
                VALUES(?1,'sync',?2,'running',?3,1,?4,?3,?5,1)",params![id,source,now,now+LEASE_US,worker.id])?;
        }
        let attempt = tx.query_row("SELECT attempt FROM job WHERE id=?", [id], |r| r.get(0))?;
        tx.commit()?;
        let lease = Lease {
            owner: worker,
            id,
            attempt,
            start: Instant::now(),
            clock: at,
        };
        let mut retry_after = 0;
        let run = || -> Result<(Stats, Time)> {
            let cursor = cursor.as_deref().filter(|s| !s.is_empty());
            let fetch = Observed {
                inner: transport,
                db: &self.db,
                lease: &lease,
            };
            let SourcePage {
                next,
                parsed,
                response,
            } = collect_page(&cfg, cursor, etag.as_deref(), at, &fetch, &mut retry_after)?;
            lease.checkpoint(&self.db, 85)?;
            let delay = if next.is_empty() {
                i64::from(cfg.interval_minutes) * 60
            } else {
                15
            };
            let due = at + chrono::Duration::seconds(delay);
            let stats = self.accept(
                id,
                &parsed.batch,
                Run {
                    source,
                    raw_hash: &hash(&response.bytes),
                    cursor: Some(&next),
                    etag: if cursor.is_none() {
                        response.etag.as_deref()
                    } else {
                        None
                    },
                    issues: &parsed.issues,
                    next_due: Some(due.timestamp_micros()),
                    lease: Some(&lease),
                    ..Run::default()
                },
                at,
            )?;
            Ok((stats, due))
        };
        let mut run = run;
        match run() {
            Ok((stats, next)) => Ok(SyncResult {
                job_id: id.into(),
                status: "done".into(),
                stats: Some(stats),
                error: None,
                next: Some(next),
            }),
            Err(e) => lease.failure(&mut self.db, source, e, retry_after),
        }
    }

    pub(crate) fn release(&self, worker: &Worker, now: Time) -> Result<usize> {
        Ok(self.db.execute(
            "UPDATE job SET status=CASE WHEN attempt<4 THEN 'retry' ELSE 'failed' END,
             error='interrupted',next_run=?1,lease_owner=NULL,lease_until=NULL
             WHERE kind='sync' AND status='running' AND lease_owner=?2",
            params![now.timestamp_micros(), worker.id],
        )?)
    }

    pub fn due_syncs(&mut self, at: Time) -> Result<Vec<(String, String)>> {
        if self.is_demo()? || !self.preferences()?.online {
            return Ok(vec![]);
        }
        let now = at.timestamp_micros();
        self.db.execute(
            "UPDATE job SET status=CASE WHEN attempt<4 THEN 'retry' ELSE 'failed' END,
            error='interrupted',next_run=?1,lease_owner=NULL,lease_until=NULL
            WHERE kind='sync' AND status='running' AND lease_until<?1",
            [now],
        )?;
        let mut due = vec![];
        for h in self.sources()? {
            if !h.config.enabled || h.next_due.is_some_and(|t| t > at) {
                continue;
            }
            if let Some((id, status)) = self
                .db
                .query_row(
                    "SELECT id,status FROM job WHERE subject=? ORDER BY rowid DESC LIMIT 1",
                    [&h.config.id],
                    |r| Ok((r.get(0)?, r.get::<_, String>(1)?)),
                )
                .optional()?
            {
                if status == "retry" {
                    due.push((id, h.config.id));
                    continue;
                }
                if matches!(status.as_str(), "failed" | "running") {
                    continue;
                }
            }
            due.push((Uuid::new_v4().to_string(), h.config.id));
        }
        Ok(due)
    }
}
