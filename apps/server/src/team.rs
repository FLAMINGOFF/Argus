use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Member {
    subject: String,
    role: String,
    admin: bool,
    can_export: bool,
    active: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Budget {
    daily: i64,
    monthly: i64,
}

pub(crate) struct Scope<'a, 'b> {
    pub tx: &'a Tx<'b>,
    pub ws: Uuid,
    pub actor: &'a str,
    pub session: &'a str,
    pub role: String,
    pub generation: i64,
}
#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Window {
    pub offset: i64,
    pub limit: Option<i64>,
    pub q: String,
}
impl Window {
    pub fn size(&self) -> Result<i64> {
        let size = self.limit.unwrap_or(100);
        if !(0..=10_000_000).contains(&self.offset)
            || !(1..=200).contains(&size)
            || self.q.len() > 512
        {
            return Err(bad("invalid_query"));
        }
        Ok(size)
    }
}
pub(crate) fn query<T: DeserializeOwned>(q: &str) -> Result<T> {
    serde_urlencoded::from_str(q).map_err(|_| bad("invalid_query"))
}
pub(crate) fn snapshot(ws: Uuid, generation: i64) -> String {
    stable(&[&ws.to_string(), &generation.to_string()])
}
impl<'a, 'b> Scope<'a, 'b> {
    pub async fn authorize(
        tx: &'a Tx<'b>,
        ws: Uuid,
        actor: &'a str,
        session: &'a str,
        write: bool,
        op: &str,
    ) -> Result<Self> {
        let sql = if write {
            "SELECT generation FROM argus_workspace WHERE id=$1 FOR UPDATE"
        } else {
            "SELECT generation FROM argus_workspace WHERE id=$1 FOR SHARE"
        };
        let generation = tx.query_opt(sql, &[&ws]).await?.ok_or_else(denied)?.get(0);
        let row=tx.query_opt("SELECT role,admin,can_export FROM argus_member WHERE ws=$1 AND active AND subject=$2
         AND reauth_after<=(SELECT issued_at FROM argus_session WHERE digest=$3 AND NOT revoked AND expires_at>clock_timestamp()) FOR SHARE",&[&ws,&actor,&session]).await?.ok_or_else(denied)?;
        let role: String = row.get(0);
        let admin: bool = row.get(1);
        let export: bool = row.get(2);
        let allowed = match op {
            "audit.mutate" => return Err(fault(405, "immutable_audit")),
            "audit" | "audit.export" | "members" | "members.list" | "sources.configure"
            | "sources.sync" | "budget" | "budget.read" | "jobs.retry" | "jobs.cancel" => admin,
            "imports.preview" | "imports.commit" | "notes" | "tasks.transition" | "analysis"
            | "reports.create" => role == "analyst" || role == "reviewer",
            "reports.export" => export && (admin || role != "reader"),
            "events" | "events.detail" | "evidence" | "events.diff" | "tasks" | "tasks.detail"
            | "graph" | "reports" | "reports.detail" | "sources" | "jobs" | "jobs.detail" => true,
            _ => false,
        };
        if !allowed {
            return Err(denied());
        }
        Ok(Self {
            tx,
            ws,
            actor,
            session,
            role,
            generation,
        })
    }
    pub async fn dispatch(
        &self,
        op: &str,
        id: &str,
        request: &str,
        body: Value,
        q: &str,
    ) -> Result<Value> {
        match op {
            "members" => self.edit_member(parse(body)?).await,
            "members.list" => self.members().await,
            "audit" | "audit.export" => {
                self.history(if op == "audit" {
                    query(q)?
                } else {
                    parse(body)?
                })
                .await
            }
            "budget" => self.budget(Some(parse(body)?)).await,
            "budget.read" => self.budget(None).await,
            "imports.preview" => self.preview(parse(body)?).await,
            "imports.commit" => self.commit(parse(body)?).await,
            "events" => self.events(q).await,
            "events.detail" => self.event(id, q).await,
            "events.diff" => self.diff(id, q).await,
            "evidence" => self.evidence(id).await,
            "tasks" => self.tasks(query(q)?).await,
            "tasks.detail" => self.task_detail(id).await,
            "tasks.transition" => self.transition(id, request, parse(body)?).await,
            "notes" => self.note(parse(body)?).await,
            "graph" => self.graph(q).await,
            "analysis" => self.analysis(parse(body)?).await,
            "reports" => self.reports(query(q)?).await,
            "reports.create" => self.make_report(parse(body)?).await,
            "reports.detail" => self.report(id, false).await,
            "reports.export" => self.report(id, true).await,
            "sources" | "sources.configure" | "sources.sync" | "jobs" | "jobs.detail"
            | "jobs.cancel" | "jobs.retry" => self.job_api(op, id, body, q).await,
            _ => Err(missing()),
        }
    }
    pub async fn advance(&self) -> Result<String> {
        let v=self.tx.query_one("UPDATE argus_workspace SET generation=generation+1 WHERE id=$1 RETURNING generation",&[&self.ws]).await?.get(0);
        Ok(snapshot(self.ws, v))
    }
    async fn edit_member(&self, m: Member) -> Result<Value> {
        if !valid_subject(&m.subject)
            || !matches!(m.role.as_str(), "reader" | "analyst" | "reviewer")
            || (m.role == "reader" && !m.admin && m.can_export)
        {
            return Err(bad("invalid_member"));
        }
        if (!m.active||!m.admin)&&!self.tx.query_one("SELECT EXISTS(SELECT 1 FROM argus_member WHERE ws=$1 AND active AND admin AND subject<>$2)",&[&self.ws,&m.subject]).await?.get::<_,bool>(0){
            return Err(conflict("last_admin"))
        }
        self.tx.execute("INSERT INTO argus_member(ws,subject,role,admin,can_export,active) VALUES($1,$2,$3,$4,$5,$6)
            ON CONFLICT(ws,subject) DO UPDATE SET role=excluded.role,admin=excluded.admin,can_export=excluded.can_export,
            active=excluded.active,changed_at=now(), reauth_after=CASE WHEN excluded.active THEN argus_member.reauth_after ELSE clock_timestamp() END",
            &[&self.ws,&m.subject,&m.role,&m.admin,&m.can_export,&m.active]).await?;
        if !m.active || !m.admin {
            self.tx.execute("UPDATE argus_job SET status='cancelled',error='access_denied',lease=NULL,lease_until=NULL WHERE ws=$1 AND actor=$2 AND status IN ('queued','running','retry')",&[&self.ws,&m.subject]).await?;
        }
        if !m.active || m.role == "reader" {
            self.tx
                .execute(
                    "DELETE FROM argus_preview WHERE ws=$1 AND subject=$2",
                    &[&self.ws, &m.subject],
                )
                .await?;
        }
        if !m.active {
            audit(
                self.tx,
                Some(self.ws),
                self.actor,
                "revoke",
                &m.subject,
                "ok",
            )
            .await?;
        }
        Ok(json!({"active":m.active,"role":m.role,"admin":m.admin,"can_export":m.can_export}))
    }
    async fn members(&self) -> Result<Value> {
        let mut items = vec![];
        for row in self.tx.query("SELECT subject,role,admin,can_export,active,changed_at FROM argus_member WHERE ws=$1 ORDER BY subject",&[&self.ws]).await?{
            let subject:String=row.get(0);
            items.push(json!({"subject":subject,"actor":stable(&[&self.ws.to_string(),"actor",&subject]),
                "role":row.get::<_,String>(1),"admin":row.get::<_,bool>(2),"can_export":row.get::<_,bool>(3),
                "active":row.get::<_,bool>(4),"changed_at":row.get::<_,DateTime<Utc>>(5)}));
        }
        Ok(json!({"items":items}))
    }
    async fn budget(&self, b: Option<Budget>) -> Result<Value> {
        if let Some(b) = b {
            if b.daily < 0 || b.monthly < b.daily || b.monthly > 1_000_000_000_000 {
                return Err(bad("invalid_budget"));
            }
            self.tx
                .execute(
                    "UPDATE argus_workspace SET daily=$2,monthly=$3 WHERE id=$1",
                    &[&self.ws, &b.daily, &b.monthly],
                )
                .await?;
        }
        let r = self
            .tx
            .query_one(
                "SELECT daily,monthly FROM argus_workspace WHERE id=$1",
                &[&self.ws],
            )
            .await?;
        Ok(
            json!({"daily":r.get::<_,i64>(0),"monthly":r.get::<_,i64>(1),"unit":"micro_usd","cloud":false}),
        )
    }
    async fn history(&self, p: Window) -> Result<Value> {
        let n = p.size()?;
        let mut items:Vec<Value>=self.tx.query("SELECT jsonb_build_object('id',id,'at',at,'actor',actor,'operation',operation,'object',object,'result',result)
           FROM argus_audit WHERE ws=$1 AND ($2='' OR operation=$2) ORDER BY at DESC,id LIMIT $3 OFFSET $4",&[&self.ws,&p.q,&(n+1),&p.offset]).await?
           .into_iter().map(|r|r.get(0)).collect();
        let more = items.len() > n as usize;
        items.truncate(n as usize);
        Ok(json!({"items":items,"more":more,"offset":p.offset}))
    }
}
