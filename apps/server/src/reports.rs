//! Explicit opt-in, aggregate team publications. No server-side cloud inference.
use super::*;
use crate::team::{Scope, Window, snapshot};
use argus_domain::{Article, summarize};
use chrono::{Days, Months, NaiveDate};
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Analysis {
    evidence_ids: Vec<String>,
    policy: String,
    locale: String,
    as_of: Option<Time>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Report {
    period: String,
    kind: String,
    locale: String,
    snapshot_id: String,
}
fn language(v: &str) -> Result<bool> {
    match v {
        "en" => Ok(true),
        "zh-CN" => Ok(false),
        _ => Err(bad("invalid_locale")),
    }
}
fn bounds(input: &Report) -> Result<(Option<Time>, Option<Time>)> {
    if input.kind == "summary" && input.period == "all" {
        return Ok((None, None));
    }
    let date = if input.kind == "monthly" {
        format!("{}-01", input.period)
    } else {
        input.period.clone()
    };
    let first = NaiveDate::parse_from_str(&date, "%Y-%m-%d").map_err(|_| bad("invalid_period"))?;
    let end = match input.kind.as_str() {
        "daily" => first.checked_add_days(Days::new(1)),
        "weekly" => first.checked_add_days(Days::new(7)),
        "monthly" => first.checked_add_months(Months::new(1)),
        _ => None,
    }
    .ok_or_else(|| bad("invalid_period"))?;
    let utc = |v: NaiveDate| v.and_hms_opt(0, 0, 0).map(|t| t.and_utc().fixed_offset());
    Ok((utc(first), utc(end)))
}
impl Scope<'_, '_> {
    pub async fn analysis(&self, args: Analysis) -> Result<Value> {
        language(&args.locale)?;
        let time = args.as_of.unwrap_or_else(now);
        if time > now() {
            return Err(bad("future_view"));
        }
        if args.policy != "preview" {
            return Err(fault(403, "model_disabled"));
        }
        if args.evidence_ids.is_empty() || args.evidence_ids.len() > 20 {
            return Err(bad("invalid_evidence"));
        }
        let mut rows = vec![];
        for id in args.evidence_ids.into_iter().collect::<BTreeSet<_>>() {
            let a: Article = stored(self.evidence(&id).await?)?;
            if a.observed_at > time {
                return Err(missing());
            }
            rows.push(json!({"id":id,"authorized":a.public&&!a.withdrawn,"withdrawn":a.withdrawn,"revision":a.revision,
                "rules":a.rules.len(),"observed_at":a.observed_at}))
        }
        Ok(
            json!({"items":rows,"cloud":false,"reserved":0,"reason":"model_disabled","locale":args.locale,"as_of":time}),
        )
    }
    pub async fn make_report(&self, input: Report) -> Result<Value> {
        let en = language(&input.locale)?;
        let (from, to) = bounds(&input)?;
        if snapshot(self.ws, self.generation) != input.snapshot_id {
            return Err(conflict("stale_snapshot"));
        }
        let series = stable(&[&input.kind, &input.period, &input.locale]);
        let id = stable(&[&self.ws.to_string(), &series, &input.snapshot_id]);
        if let Some(existing) = self
            .tx
            .query_opt(
                "SELECT body FROM argus_report WHERE ws=$1 AND id=$2",
                &[&self.ws, &id],
            )
            .await?
        {
            return Ok(existing.get(0));
        }
        let version: i32 = self
            .tx
            .query_one(
                "SELECT coalesce(max(revision),0)+1 FROM argus_report WHERE ws=$1 AND series=$2",
                &[&self.ws, &series],
            )
            .await?
            .get(0);
        let events=self.tx.query("SELECT DISTINCT event FROM argus_revision WHERE ws=$1 AND ($2::timestamptz IS NULL OR observed >=$2)
             AND ($3::timestamptz IS NULL OR observed<$3) ORDER BY event",&[&self.ws,&from,&to]).await?;
        let mut refs = BTreeSet::new();
        let mut eligible = 0;
        let mut kev = 0;
        let at = now();
        for row in &events {
            let docs = self.articles(row.get(0), at).await?;
            if let Some(e) = summarize(&docs.iter().collect::<Vec<_>>())
                && !e.withdrawn
            {
                let allowed: Vec<_> = docs
                    .iter()
                    .filter(|a| {
                        a.redistributable
                            && !a.withdrawn
                            && e.active_refs.contains(&a.evidence_id)
                            && from.is_none_or(|f| a.observed_at >= f)
                            && to.is_none_or(|t| a.observed_at < t)
                    })
                    .collect();
                if !allowed.is_empty() {
                    eligible += 1;
                    if allowed.iter().any(|a| a.signals.kev == Some(true)) {
                        kev += 1
                    }
                    for a in allowed {
                        refs.insert(a.evidence_id.clone());
                    }
                }
            }
        }
        let title = if en {
            "Team evidence summary"
        } else {
            "团队证据概览"
        };
        let body = json!({"id":id,"title":title,"revision":version,"at":at,"period":input.period,"kind":input.kind,
            "locale":input.locale,"snapshot_id":input.snapshot_id,"job_id":id,"status":"done",
            "events":eligible,"kev":kev,"sources":refs.len(),"excluded":events.len()-eligible,
            "formats":if eligible>0{vec!["md"]}else{vec![]}});
        self.tx.execute("INSERT INTO argus_report(ws,id,series,generation,revision,body) VALUES($1,$2,$3,$4,$5,$6)",&[&self.ws,&id,&series,&self.generation,&version,&body]).await?;
        let names = refs.into_iter().collect::<Vec<_>>();
        self.tx
            .execute(
                "INSERT INTO argus_report_ref(ws,report,reference) SELECT $1,$2,unnest($3::text[])",
                &[&self.ws, &id, &names],
            )
            .await?;
        Ok(body)
    }
    pub async fn reports(&self, p: Window) -> Result<Value> {
        let n = p.size()?;
        let mut rows: Vec<Value> = self
            .tx
            .query(
                "SELECT body || jsonb_build_object('stale',generation<>$4) FROM argus_report WHERE ws=$1 ORDER BY at DESC,id LIMIT $2 OFFSET $3",
                &[&self.ws, &(n + 1), &p.offset,&self.generation],
            )
            .await?
            .into_iter()
            .map(|r| r.get(0))
            .collect();
        let more = rows.len() > n as usize;
        rows.truncate(n as usize);
        Ok(json!({"items":rows,"more":more}))
    }
    pub async fn report(&self, id: &str, export: bool) -> Result<Value> {
        let row = self
            .tx
            .query_opt(
                "SELECT body,generation FROM argus_report WHERE ws=$1 AND id=$2",
                &[&self.ws, &id],
            )
            .await?
            .ok_or_else(missing)?;
        let mut report: Value = row.get(0);
        let references:Vec<String>=self.tx.query("SELECT reference FROM argus_report_ref WHERE ws=$1 AND report=$2 ORDER BY reference",&[&self.ws,&id]).await?.into_iter().map(|r|r.get(0)).collect();
        if !export {
            report["references"] = json!(references);
            return Ok(report);
        }
        if references.is_empty() {
            return Err(fault(403, "nothing_allowed"));
        }
        if row.get::<_, i64>(1) != self.generation {
            return Err(conflict("stale_snapshot"));
        }
        let v = |k: &str| report[k].as_str().unwrap_or("");
        let count = |k: &str| report[k].as_u64().unwrap_or(0);
        let en = v("locale") == "en";
        let text = format!(
            "# Argus · {}\n\n{} · UTC · v{}\n\n- {} · {}\n- KEV · {}\n- {} · {}\n\n{}\n",
            v("title"),
            v("period"),
            count("revision"),
            if en {
                "Eligible events"
            } else {
                "获准事件"
            },
            count("events"),
            count("kev"),
            if en { "References" } else { "证据引用" },
            count("sources"),
            if en {
                "Only authorized evidence is included. This summary does not establish complete coverage."
            } else {
                "仅统计获准分享的证据，覆盖范围可能不完整。"
            }
        );
        Ok(json!({"format":"md","text":text,"digest":hash(text.as_bytes()),"bytes":text.len()}))
    }
}
