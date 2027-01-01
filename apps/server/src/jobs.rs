//! Database-backed leases. Neither HTTP calls nor parsing hold a database lock.
use super::*;
use crate::team::{Scope, Window, query};
use argus_application::{Https, Source, SourcePage, catalog, collect_page};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Configure {
    enabled: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sync {
    cursor: Option<String>,
}
fn source(id: &str) -> Result<Source> {
    let mut s = catalog()
        .into_iter()
        .find(|s| s.id == id && s.mode == "api")
        .ok_or_else(missing)?;
    s.enabled = true;
    Ok(s)
}
impl Scope<'_, '_> {
    pub async fn job_api(&self, op: &str, id: &str, body: Value, q: &str) -> Result<Value> {
        match op {
            "sources" => {
                let health:BTreeMap<String,Value>=self.tx.query("SELECT id,jsonb_build_object('enabled',enabled,'last_success',last_success,'error',error,'cursor',cursor_value) FROM argus_source WHERE ws=$1",&[&self.ws]).await?.into_iter().map(|r|(r.get(0),r.get(1))).collect();
                let rows: Vec<_> = catalog()
                    .into_iter()
                    .filter(|s| s.mode == "api")
                    .map(|s| json!({"config":s,"health":health.get(&s.id)}))
                    .collect();
                Ok(json!({"items":rows}))
            }
            "sources.configure" => {
                let _: Source = source(id)?;
                let settings: Configure = parse(body)?;
                self.tx.execute("INSERT INTO argus_source(ws,id,enabled) VALUES($1,$2,$3) ON CONFLICT(ws,id) DO UPDATE SET enabled=excluded.enabled",&[&self.ws,&id,&settings.enabled]).await?;
                if !settings.enabled {
                    self.tx.execute("UPDATE argus_job SET status='cancelled',lease=NULL,lease_until=NULL,error='source_disabled' WHERE ws=$1 AND source=$2 AND status IN ('running','queued','retry')",&[&self.ws,&id]).await?;
                }
                Ok(json!({"id":id,"enabled":settings.enabled}))
            }
            "sources.sync" | "jobs.retry" => {
                let sync: Sync = parse(body)?;
                let name: String = if op == "jobs.retry" {
                    let job = Uuid::parse_str(id).map_err(|_| missing())?;
                    let r=self.tx.query_opt("SELECT source FROM argus_job WHERE ws=$1 AND id=$2 AND status IN ('failed','cancelled')",&[&self.ws,&job]).await?.ok_or_else(missing)?;
                    r.get(0)
                } else {
                    id.to_owned()
                };
                let _ = source(&name)?;
                let state = self
                    .tx
                    .query_opt(
                        "SELECT cursor_value FROM argus_source WHERE ws=$1 AND id=$2 AND enabled",
                        &[&self.ws, &name],
                    )
                    .await?
                    .ok_or_else(|| conflict("source_disabled"))?;
                if sync.cursor.is_some() && sync.cursor != state.get::<_, Option<String>>(0) {
                    return Err(conflict("stale_cursor"));
                }
                let job_id = Uuid::new_v4();
                self.tx.execute("INSERT INTO argus_job(ws,id,source,actor,session_digest,status) VALUES($1,$2,$3,$4,$5,'queued')",&[&self.ws,&job_id,&name,&self.actor,&self.session]).await?;
                Ok(json!({"job_id":job_id,"status":"queued","source":name}))
            }
            "jobs.cancel" => {
                let job = Uuid::parse_str(id).map_err(|_| missing())?;
                let n=self.tx.execute("UPDATE argus_job SET status='cancelled',lease=NULL,lease_until=NULL WHERE ws=$1 AND id=$2 AND status IN ('queued','running','retry')",&[&self.ws,&job]).await?;
                if n == 0 {
                    return Err(missing());
                }
                Ok(json!({"job_id":job,"status":"cancelled"}))
            }
            _ => {
                let page: Window = query(q)?;
                let n = page.size()?;
                let job = if id.is_empty() {
                    None
                } else {
                    Some(Uuid::parse_str(id).map_err(|_| missing())?)
                };
                let mut rows:Vec<Value>=self.tx.query("SELECT jsonb_build_object('job_id',id,'status',status,'attempt',attempt,'progress',progress,'error',error,'source',source,
                    'next_run',next_run,'heartbeat',heartbeat,'result',result) FROM argus_job WHERE ws=$1 AND ($2::uuid IS NULL OR id=$2) ORDER BY created_at DESC,id LIMIT $3 OFFSET $4",&[&self.ws,&job,&(n+1),&page.offset]).await?.into_iter().map(|r|r.get(0)).collect();
                if job.is_some() {
                    return rows.pop().ok_or_else(missing);
                }
                let more = rows.len() > n as usize;
                rows.truncate(n as usize);
                Ok(json!({"items":rows,"more":more}))
            }
        }
    }
}
struct Job {
    ws: Uuid,
    id: Uuid,
    actor: String,
    session: String,
    source: String,
    attempt: i32,
    lease: Uuid,
}
impl Job {
    async fn access<'a, 'b>(&'a self, tx: &'a Tx<'b>) -> Result<Scope<'a, 'b>> {
        if current(tx, &self.session, false).await? != self.actor {
            return Err(denied());
        }
        let scope = Scope::authorize(
            tx,
            self.ws,
            &self.actor,
            &self.session,
            true,
            "sources.sync",
        )
        .await?;
        if tx
            .query_opt(
                "SELECT id FROM argus_source WHERE ws=$1 AND id=$2 AND enabled",
                &[&self.ws, &self.source],
            )
            .await?
            .is_none()
        {
            return Err(denied());
        }
        Ok(scope)
    }
    async fn cancel_if_unauthorized(&self, tx: &Tx<'_>, e: Fault) -> Result<()> {
        if e.0.is_server_error() {
            return Err(e);
        }
        tx.execute("UPDATE argus_job SET status='cancelled',error='access_denied',lease=NULL,lease_until=NULL WHERE ws=$1 AND id=$2 AND status IN ('queued','running','retry') AND (lease=$3 OR lease IS NULL OR lease_until<now())",&[&self.ws,&self.id,&self.lease]).await?;
        audit(
            tx,
            Some(self.ws),
            &self.actor,
            "jobs.authorization",
            &self.id.to_string(),
            "access_denied",
        )
        .await?;
        Ok(())
    }
    async fn finish(&self, app: &App, page: Result<SourcePage>, delay: u64) -> Result<()> {
        let mut db = app.pool.get().await?;
        let tx = db.transaction().await?;
        let scope = match self.access(&tx).await {
            Ok(s) => s,
            Err(e) => {
                self.cancel_if_unauthorized(&tx, e).await?;
                tx.commit().await?;
                return Ok(());
            }
        };
        if tx.query_opt("SELECT id FROM argus_job WHERE ws=$1 AND id=$2 AND status='running' AND lease=$3 AND lease_until>now() FOR UPDATE",&[&self.ws,&self.id,&self.lease]).await?.is_none(){return Ok(())}
        tx.batch_execute("SAVEPOINT ingest").await?;
        let outcome=async{
            let page=page?;
            let skipped=page.parsed.issues.len();
            let mut stats=if page.parsed.batch.articles.is_empty(){json!({"added":0})}else{scope.apply(page.parsed.batch).await?};
            stats["skipped"]=json!(skipped);
            tx.execute("UPDATE argus_source SET cursor_value=$3,etag=CASE WHEN coalesce(cursor_value,'')='' THEN coalesce($4,etag) ELSE etag END,last_success=now(),error=NULL WHERE ws=$1 AND id=$2",
                &[&self.ws,&self.source,&page.next,&page.response.etag]).await?;
            if !tx.query_one("SELECT expires_at>clock_timestamp() FROM argus_session WHERE digest=$1",&[&self.session]).await?.get::<_,bool>(0){return Err(unauthorized())}
            tx.execute("UPDATE argus_job SET status='done',progress=100,heartbeat=now(),lease=NULL,lease_until=NULL,error=NULL,result=$3 WHERE ws=$1 AND id=$2",&[&self.ws,&self.id,&stats]).await?;
            Ok(())
        }.await;
        let outcome = if let Err(e) = outcome {
            tx.batch_execute("ROLLBACK TO SAVEPOINT ingest").await?;
            let status = if e.0 == 401 || e.0 == 403 {
                "cancelled"
            } else if self.attempt < 4 && e.1.retryable {
                "retry"
            } else {
                "failed"
            };
            let jitter = (self.lease.as_u128() % 11) as u64;
            let wait = (delay.max(15 * (1u64 << self.attempt.min(4)) + jitter)) as f64;
            tx.execute("UPDATE argus_job SET lease=NULL,lease_until=NULL,heartbeat=now(),status=$3,error=$4,next_run=now()+make_interval(secs=>$5) WHERE ws=$1 AND id=$2",&[&self.ws,&self.id,&status,&e.reason(),&wait]).await?;
            tx.execute(
                "UPDATE argus_source SET error=$3 WHERE ws=$1 AND id=$2",
                &[&self.ws, &self.source, &e.reason()],
            )
            .await?;
            e.reason().to_owned()
        } else {
            "ok".into()
        };
        audit(
            &tx,
            Some(self.ws),
            &self.actor,
            "jobs.finish",
            &self.id.to_string(),
            &outcome,
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
async fn run_next(app: &App) -> Result<bool> {
    let (job, cursor, etag) = {
        let mut db = app.pool.get().await?;
        let tx = db.transaction().await?;
        let Some(row)=tx.query_opt("SELECT j.ws,j.id,j.actor,j.session_digest,j.source,j.attempt FROM argus_job j
            WHERE (j.status IN ('queued','retry') AND j.next_run<=now()) OR (j.status='running' AND j.lease_until<now()) ORDER BY j.next_run,j.id LIMIT 1",&[]).await?else{return Ok(false)};
        let job = Job {
            ws: row.get(0),
            id: row.get(1),
            actor: row.get(2),
            session: row.get(3),
            source: row.get(4),
            attempt: row.get::<_, i32>(5) + 1,
            lease: Uuid::new_v4(),
        };
        if let Err(e) = job.access(&tx).await {
            job.cancel_if_unauthorized(&tx, e).await?;
            tx.commit().await?;
            return Ok(true);
        }
        if tx.execute("UPDATE argus_job SET status='running',attempt=$3,lease=$4,progress=10,heartbeat=now(),lease_until=now()+interval '90 seconds'
            WHERE ws=$1 AND id=$2 AND attempt=$3-1 AND ((status IN ('queued','retry') AND next_run<=now()) OR (status='running' AND lease_until<now()))",&[&job.ws,&job.id,&job.attempt,&job.lease]).await?==0{return Ok(false)}
        let state = tx
            .query_one(
                "SELECT cursor_value,etag FROM argus_source WHERE ws=$1 AND id=$2",
                &[&job.ws, &job.source],
            )
            .await?;
        tx.commit().await?;
        (
            job,
            state.get::<_, Option<String>>(0),
            state.get::<_, Option<String>>(1),
        )
    };
    if job.attempt > 4 {
        job.finish(app, Err(fault(503, "interrupted")), 0).await?;
        return Ok(true);
    }
    let s = source(&job.source)?;
    let mut task = tokio::task::spawn_blocking(move || {
        let mut delay = 0;
        let page = collect_page(
            &s,
            cursor.as_deref().filter(|s| !s.is_empty()),
            etag.as_deref(),
            now(),
            &Https,
            &mut delay,
        );
        (
            page.map_err(|e| Fault(StatusCode::BAD_GATEWAY, Box::new(e))),
            delay,
        )
    });
    loop {
        tokio::select! {
            result=&mut task=>{
                let (page,delay)=result.unwrap_or_else(|_|(Err(fault(503,"interrupted")),0));
                job.finish(app,page,delay).await?;
                break
            }
            _=tokio::time::sleep(Duration::from_secs(10))=>{
                let active=app.pool.get().await?.execute("UPDATE argus_job SET heartbeat=now(),lease_until=now()+interval '90 seconds',progress=least(progress+10,80)
                    WHERE ws=$1 AND id=$2 AND lease=$3 AND status='running'",&[&job.ws,&job.id,&job.lease]).await?;
                if active==0{break}
            }
        }
    }
    Ok(true)
}
pub(crate) async fn worker(app: App) {
    loop {
        match run_next(&app).await {
            Ok(true) => continue,
            Err(e) => eprintln!("worker {} {}", e.reason(), e.trace()),
            _ => {}
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}
