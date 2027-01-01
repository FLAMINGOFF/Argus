use super::*;
use sha2::{Digest, Sha256};
use tokio_postgres::{Config, NoTls};

const MIGRATION: &str = include_str!("../../../migrations/postgres/001.sql");
pub(crate) fn pool() -> Result<Pool> {
    let mut config: Config = required("ARGUS_DATABASE_URL")?
        .parse()
        .map_err(|_| bad("invalid_ARGUS_DATABASE_URL"))?;
    if let Ok(path) = env::var("ARGUS_DATABASE_PASSWORD_FILE") {
        let secret = zeroize::Zeroizing::new(
            std::fs::read_to_string(path).map_err(|_| bad("database_secret_missing"))?,
        );
        if secret.trim().is_empty() || secret.len() > 8192 {
            return Err(bad("database_secret_invalid"));
        }
        config.password(secret.trim_end());
    }
    config
        .connect_timeout(Duration::from_secs(5))
        .application_name("argus");
    let manager = deadpool_postgres::Manager::new(config, NoTls);
    Pool::builder(manager)
        .max_size(16)
        .runtime(deadpool_postgres::Runtime::Tokio1)
        .wait_timeout(Some(Duration::from_secs(10)))
        .build()
        .map_err(|_| unavailable())
}
pub(crate) async fn audit(
    tx: &Tx<'_>,
    ws: Option<Uuid>,
    subject: &str,
    op: &str,
    object: &str,
    result: &str,
) -> Result<Uuid> {
    let id = Uuid::new_v4();
    let scope = ws.map(|v| v.to_string()).unwrap_or_default();
    // Pseudonyms are deterministic only within one team. Neither path segments,
    // bearer tokens, IdP claims nor the caller's raw payload enter the log.
    let actor = stable(&[&scope, "actor", subject]);
    let resource = stable(&[&scope, "object", object]);
    tx.execute(
        "INSERT INTO argus_audit(id,ws,actor,operation,object,result) VALUES($1,$2,$3,$4,$5,$6)",
        &[&id, &ws, &actor, &op, &resource, &result],
    )
    .await?;
    Ok(id)
}
pub(crate) async fn audit_login(
    tx: &Tx<'_>,
    subject: &str,
    op: &str,
    result: &str,
) -> Result<usize> {
    let teams = tx
        .query(
            "SELECT ws FROM argus_member WHERE active AND subject=$1",
            &[&subject],
        )
        .await?;
    if teams.is_empty() {
        audit(tx, None, subject, op, "session", result).await?;
    }
    for row in &teams {
        audit(tx, Some(row.get(0)), subject, op, "session", result).await?;
    }
    Ok(teams.len())
}
impl App {
    pub(crate) async fn schema(&self, create: bool) -> Result<()> {
        let mut db = self.pool.get().await?;
        let tx = db.transaction().await?;
        tx.query_one("SELECT pg_advisory_xact_lock(68719922441)", &[])
            .await?;
        let exists: bool = tx
            .query_one("SELECT to_regclass('argus_meta') IS NOT NULL", &[])
            .await?
            .get(0);
        if !exists {
            if !create {
                return Err(bad("migration_required"));
            }
            if tx
                .query_one(
                    "SELECT EXISTS(SELECT 1 FROM pg_tables WHERE schemaname=current_schema())",
                    &[],
                )
                .await?
                .get::<_, bool>(0)
            {
                return Err(conflict("database_not_empty"));
            }
            tx.batch_execute(MIGRATION).await?;
            tx.execute("INSERT INTO argus_meta(schema_version,checksum,issuer,client_id) VALUES(1,$1,$2,$3)",&[&hash(MIGRATION),&self.auth.issuer,&self.auth.client_id]).await?;
        }
        let row=tx.query_one("SELECT schema_version,checksum,issuer,client_id FROM argus_meta ORDER BY schema_version DESC LIMIT 1",&[]).await?;
        if row.get::<_, i32>(0) != 1 || row.get::<_, String>(1) != hash(MIGRATION) {
            return Err(conflict("incompatible_schema"));
        }
        // Do not let a reconfigured identity provider inherit existing subject IDs.
        if row.get::<_, String>(2) != self.auth.issuer
            || row.get::<_, String>(3) != self.auth.client_id
        {
            return Err(conflict("issuer_change"));
        }
        tx.commit().await?;
        Ok(())
    }
    pub(crate) async fn initialize(&self) -> Result<Value> {
        let subject = required("ARGUS_ADMIN_SUB")?;
        let name = required("ARGUS_TEAM_NAME")?;
        if !valid_subject(&subject) || !valid_id(&name) {
            return Err(bad("invalid_bootstrap"));
        }
        let mut db = self.pool.get().await?;
        let tx = db.transaction().await?;
        let ws = Uuid::new_v4();
        tx.execute(
            "INSERT INTO argus_workspace(id,name) VALUES($1,$2)",
            &[&ws, &name],
        )
        .await?;
        tx.execute("INSERT INTO argus_member(ws,subject,role,admin,can_export,active) VALUES($1,$2,'reader',true,false,true)",&[&ws,&subject]).await?;
        audit(&tx, Some(ws), &subject, "initialize", "workspace", "ok").await?;
        tx.commit().await?;
        Ok(json!({"workspace":ws}))
    }
    pub(crate) async fn verify(&self) -> Result<Value> {
        let mut db = self.pool.get().await?;
        let tx = db
            .build_transaction()
            .read_only(true)
            .isolation_level(tokio_postgres::IsolationLevel::RepeatableRead)
            .start()
            .await?;
        tx.batch_execute("SET LOCAL TIME ZONE 'UTC'").await?;
        let mut counts = json!({});
        let mut digest = Sha256::new();
        for (table, key) in [
            ("meta", "schema_version"),
            ("workspace", "id"),
            ("member", "ws,subject"),
            ("revision", "ws,id"),
            ("component", "ws,snapshot,component"),
            ("task", "ws,id"),
            ("note", "ws,id"),
            ("decision", "ws,task,version"),
            ("report", "ws,id"),
            ("report_ref", "ws,report,reference"),
            ("source", "ws,id"),
            ("audit", "id"),
        ] {
            let stmt = tx
                .prepare(&format!(
                    "SELECT to_jsonb(r)::text FROM argus_{table} r ORDER BY {key}"
                ))
                .await?;
            let cursor = tx.bind(&stmt, &[]).await?;
            let mut count = 0;
            digest.update(table.as_bytes());
            loop {
                let rows = tx.query_portal(&cursor, 256).await?;
                if rows.is_empty() {
                    break;
                }
                for row in rows {
                    let data = row.get::<_, String>(0);
                    digest.update((data.len() as u64).to_be_bytes());
                    digest.update(data.as_bytes());
                    count += 1;
                }
            }
            counts[table] = json!(count);
        }
        if tx.query_one("SELECT EXISTS(SELECT 1 FROM argus_workspace w WHERE NOT EXISTS(SELECT 1 FROM argus_member m WHERE w.id=m.ws AND admin AND active))",&[]).await?.get::<_,bool>(0){
            return Err(conflict("missing_admin"))
        }
        tx.commit().await?;
        Ok(json!({"schema":1,"counts":counts,"sha256":format!("{:x}",digest.finalize())}))
    }
}
