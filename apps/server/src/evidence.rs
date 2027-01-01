//! Server previews own immutable bytes until commit. There is no server path input.
use super::*;
use crate::team::{Scope, snapshot};
use argus_application::{ImportOptions, Parsed, Preview, Stats, decode_import, inventory_format};
use argus_domain::{Article, Batch, Component};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Commit {
    preview_id: Uuid,
    hash: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Note {
    reference: String,
    text: String,
}
fn validate(batch: &Batch) -> Result<()> {
    if batch.articles.len() > 10000 || batch.components.len() > 20000 {
        return Err(fault(413, "batch_size"));
    }
    let at = now();
    for a in &batch.articles {
        if !valid_id(&a.event_id)
            || !valid_id(&a.evidence_id)
            || !valid_id(&a.source)
            || !valid_id(&a.external_id)
            || a.title.len() > 16384
            || a.rules.len() > 1024
            || a.observed_at > at
            || a.product.len() > 2048
            || a.text.len() > 1024 * 1024
        {
            return Err(bad("invalid_evidence"));
        }
    }
    for c in &batch.components {
        if !valid_id(&c.snapshot)
            || !valid_id(&c.asset)
            || c.product.len() > 2048
            || c.observed_at > at
            || c.collected_at > at
        {
            return Err(bad("invalid_inventory"));
        }
    }
    Ok(())
}
impl Scope<'_, '_> {
    pub async fn preview(&self, mut opts: ImportOptions) -> Result<Value> {
        let data = opts.input.take().ok_or_else(|| bad("missing_input"))?;
        if data.is_empty() || data.len() > 6 * 1024 * 1024 {
            return Err(fault(413, "file_too_large"));
        }
        if !matches!(
            opts.format.as_str(),
            "stream"
                | "kev"
                | "epss"
                | "ghsa"
                | "nvd"
                | "vendor"
                | "cve"
                | "osv"
                | "asd"
                | "arxiv"
                | "rss"
                | "atom"
                | "paper_json"
                | "bibliography"
                | "paper_id"
        ) && !inventory_format(&opts.format)
        {
            return Err(bad("unsupported_format"));
        }
        let digest = hash(&data);
        let Parsed { batch, issues } =
            tokio::task::spawn_blocking(move || decode_import(&opts, data.as_bytes(), now()))
                .await
                .map_err(|_| bad("invalid_import"))??;
        validate(&batch)?;
        let docs = batch
            .articles
            .iter()
            .map(Article::document)
            .collect::<Vec<_>>();
        let known = self
            .tx
            .query(
                "SELECT document,digest FROM argus_revision WHERE ws=$1 AND document=ANY($2)",
                &[&self.ws, &docs],
            )
            .await?;
        let mut seen: BTreeSet<(String, String)> =
            known.into_iter().map(|r| (r.get(0), r.get(1))).collect();
        let mut duplicates = batch
            .articles
            .iter()
            .filter(|a| !seen.insert((a.document(), a.content_hash())))
            .count();
        let snapshots: Vec<String> = batch
            .components
            .iter()
            .map(|c| c.snapshot.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut known: BTreeSet<(String, String)> = self
            .tx
            .query(
                "SELECT snapshot,component FROM argus_component WHERE ws=$1 AND snapshot=ANY($2)",
                &[&self.ws, &snapshots],
            )
            .await?
            .into_iter()
            .map(|r| (r.get(0), r.get(1)))
            .collect();
        duplicates += batch
            .components
            .iter()
            .filter(|c| !known.insert((c.snapshot.clone(), c.key())))
            .count();
        let id = Uuid::new_v4();
        let preview = Preview {
            id: id.to_string(),
            hash: digest.clone(),
            articles: batch.articles.len(),
            components: batch.components.len(),
            unknown: batch
                .components
                .iter()
                .filter(|c| c.version.is_none())
                .count(),
            duplicates,
            coverage: batch
                .components
                .iter()
                .map(|c| c.coverage.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
            sample: json!({"articles":batch.articles.iter().take(3).map(|a|json!({"id":a.external_id,"product":a.product,"title":a.title,"allowed":a.public,"share":a.redistributable})).collect::<Vec<_>>(),
                          "components":batch.components.iter().take(5).collect::<Vec<_>>()}),
            issues,
        };
        self.tx
            .execute(
                "DELETE FROM argus_preview WHERE ws=$1 AND expires_at<=now()",
                &[&self.ws],
            )
            .await?;
        if self
            .tx
            .query_one(
                "SELECT count(*) FROM argus_preview WHERE ws=$1 AND subject=$2",
                &[&self.ws, &self.actor],
            )
            .await?
            .get::<_, i64>(0)
            >= 12
        {
            return Err(fault(429, "rate_limited"));
        }
        let parsed = json!(batch);
        if parsed.to_string().len() > 24 * 1024 * 1024 {
            return Err(fault(413, "batch_size"));
        }
        self.tx.execute("INSERT INTO argus_preview(ws,subject,id,digest,batch,summary,expires_at) VALUES($1,$2,$3,$4,$5,$6,now()+interval '15 minutes')",
            &[&self.ws,&self.actor,&id,&digest,&parsed,&json!(preview)]).await?;
        Ok(json!(preview))
    }
    pub async fn commit(&self, input: Commit) -> Result<Value> {
        let r=self.tx.query_opt("DELETE FROM argus_preview WHERE ws=$1 AND subject=$2 AND id=$3 AND expires_at>now() RETURNING digest,batch",
            &[&self.ws,&self.actor,&input.preview_id]).await?.ok_or_else(missing)?;
        if r.get::<_, String>(0) != input.hash {
            return Err(conflict("preview_changed"));
        }
        let batch: Batch = stored(r.get(1))?;
        self.apply(batch).await
    }
    pub async fn apply(&self, batch: Batch) -> Result<Value> {
        validate(&batch)?;
        if batch.components.is_empty() && batch.articles.is_empty() {
            return Err(bad("empty_batch"));
        }
        let mut stats = Stats::default();
        let mut events = BTreeSet::new();
        let mut products = BTreeSet::new();
        let mut revisions = BTreeMap::new();
        let mut components = BTreeMap::new();
        for a in batch.articles {
            let key = a.evidence_id.clone();
            let digest = a.content_hash();
            if revisions
                .insert(key.clone(), digest.clone())
                .is_some_and(|s| s != digest)
            {
                return Err(conflict("id_conflict"));
            }
            let mut text = format!(
                "{} {} {} {} {} {}",
                a.event_id, a.evidence_id, a.title, a.text, a.external_id, a.product
            );
            text.push_str(&a.aliases.join(" "));
            let published = a.published_at.unwrap_or(a.observed_at);
            let keys = a.products();
            let added=self.tx.execute("INSERT INTO argus_revision(ws,id,event,document,digest,observed,published,source,product,search_text,products,body,actor)
                    VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13) ON CONFLICT DO NOTHING",
                &[&self.ws,&key,&a.event_id,&a.document(),&digest,&a.observed_at,&published,&a.source,&a.product,&text,&keys,&json!(a),&self.actor]).await?;
            if added == 0 {
                if self.tx.query_opt("SELECT 1 FROM argus_revision WHERE ws=$1 AND id=$2 AND (document<>$3 OR digest<>$4)",
                    &[&self.ws,&key,&a.document(),&digest]).await?.is_some(){return Err(conflict("id_conflict"))}
                stats.duplicates += 1;
            } else {
                events.insert(a.event_id);
                stats.added += 1;
            }
        }
        for c in batch.components {
            let key = c.key();
            let name = c.product_key();
            let bare = argus_domain::product_key("", &c.product);
            let body = json!(c);
            if components
                .insert((c.snapshot.clone(), key.clone()), hash(body.to_string()))
                .is_some_and(|s| s != hash(body.to_string()))
            {
                return Err(conflict("id_conflict"));
            }
            let added=self.tx.execute("INSERT INTO argus_component(ws,snapshot,component,product,observed,body,actor,bare) VALUES($1,$2,$3,$4,$5,$6,$7,$8) ON CONFLICT DO NOTHING",
                &[&self.ws,&c.snapshot,&key,&name,&c.observed_at,&body,&self.actor,&bare]).await?;
            if added == 0 {
                let existing:Component=stored(self.tx.query_one("SELECT body FROM argus_component WHERE ws=$1 AND snapshot=$2 AND component=$3",&[&self.ws,&c.snapshot,&key]).await?.get(0))?;
                let mut other = c;
                other.observed_at = existing.observed_at;
                other.collected_at = existing.collected_at;
                if existing != other {
                    return Err(conflict("id_conflict"));
                }
                stats.duplicates += 1;
            } else {
                products.insert(name);
                products.insert(bare);
                stats.components += 1;
            }
        }
        if !products.is_empty() {
            let keys = products.into_iter().collect::<Vec<_>>();
            for r in self
                .tx
                .query(
                    "SELECT DISTINCT event FROM argus_revision WHERE ws=$1 AND products && $2",
                    &[&self.ws, &keys],
                )
                .await?
            {
                events.insert(r.get(0));
            }
        }
        stats.events = events.len();
        let mut tasks = Vec::new();
        // Project only events with installed instances or an existing task.
        let event_list = events.into_iter().collect::<Vec<_>>();
        let ids=self.tx.query("SELECT DISTINCT r.event FROM argus_revision r WHERE r.ws=$1 AND r.event=ANY($2)
            AND EXISTS(SELECT 1 FROM argus_component c WHERE c.ws=$1 AND (c.product=ANY(r.products) OR c.bare=ANY(r.products)))",&[&self.ws,&event_list]).await?;
        for row in ids {
            tasks.extend(self.recalculate(row.get(0)).await?);
        }
        let snap = if stats.added + stats.components > 0 {
            self.advance().await?
        } else {
            snapshot(self.ws, self.generation)
        };
        let mut response = json!(stats);
        response["snapshot_id"] = json!(snap);
        response["recalculated"] = json!(tasks);
        Ok(response)
    }
    pub async fn note(&self, n: Note) -> Result<Value> {
        if n.text.trim().is_empty() || n.text.len() > 8192 {
            return Err(bad("invalid_note"));
        }
        let id = Uuid::new_v4();
        if self.tx.execute("INSERT INTO argus_note(ws,reference,id,actor,body) SELECT ws,id,$3,$4,$5 FROM argus_revision WHERE ws=$1 AND id=$2",
            &[&self.ws,&n.reference,&id,&self.actor,&n.text]).await?==0{return Err(missing())}
        Ok(json!({"id":id}))
    }
}
