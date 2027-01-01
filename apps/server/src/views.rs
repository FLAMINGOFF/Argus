use super::*;
use crate::team::{Scope, query, snapshot};
use argus_application::{EDGE_LIMIT, FieldChange, NODE_LIMIT, Query};
use argus_domain::{Article, Batch, Edge, Event, Node, event_edges, replay, summarize};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Deserialize)]
struct Cursor {
    scope: String,
    at: Time,
    last: Time,
    id: String,
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Moment {
    as_of: Option<Time>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Compare {
    from_revision: String,
    to_revision: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expand {
    seed: String,
    as_of: Option<Time>,
    depth: Option<usize>,
    limit: Option<usize>,
}
fn cutoff(input: Option<Time>) -> Result<Time> {
    let current = now();
    if input.is_some_and(|v| v > current) {
        return Err(bad("future_view"));
    }
    Ok(input.unwrap_or(current))
}
impl Scope<'_, '_> {
    pub async fn articles(&self, event: &str, at: Time) -> Result<Vec<Article>> {
        self.tx.query("SELECT body FROM argus_revision WHERE ws=$1 AND event=$2 AND observed<=$3 ORDER BY observed,id",
            &[&self.ws,&event,&at]).await?.into_iter().map(|r|stored(r.get(0))).collect()
    }
    pub async fn batch(&self, event: &str, at: Time) -> Result<Batch> {
        let articles = self.articles(event, at).await?;
        if articles.is_empty() {
            return Err(missing());
        }
        let products: Vec<String> = articles
            .iter()
            .flat_map(Article::products)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let components=self.tx.query("SELECT body FROM argus_component WHERE ws=$1 AND (product=ANY($2) OR bare=ANY($2)) AND observed<=$3 ORDER BY observed,snapshot,component",
            &[&self.ws,&products,&at]).await?.into_iter().map(|r|stored(r.get(0))).collect::<Result<Vec<_>>>()?;
        Ok(Batch {
            articles,
            components,
        })
    }
    pub async fn events(&self, params: &str) -> Result<Value> {
        let encoded: String = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(
                url::form_urlencoded::parse(params.as_bytes())
                    .map(|(k, v)| (if k == "query" { "q".into() } else { k }, v)),
            )
            .finish();
        let mut q: Query = query(&encoded)?;
        let limit = q.limit.unwrap_or(50);
        if limit == 0
            || limit > 200
            || [&q.q, &q.product, &q.topic, &q.source]
                .iter()
                .any(|s| s.len() > 512)
        {
            return Err(bad("invalid_query"));
        }
        let cursor = q.cursor.take();
        let snap = snapshot(self.ws, self.generation);
        let scope = hash(json!([snap, q]).to_string());
        let (at, last, key) = if let Some(c) = cursor {
            let raw = URL_SAFE_NO_PAD
                .decode(c)
                .map_err(|_| bad("invalid_cursor"))?;
            let pos: Cursor = serde_json::from_slice(&raw).map_err(|_| bad("invalid_cursor"))?;
            if pos.scope != scope || q.as_of.is_some_and(|v| v != pos.at) {
                return Err(conflict("stale_cursor"));
            }
            (cutoff(Some(pos.at))?, Some(pos.last), pos.id)
        } else {
            (cutoff(q.as_of)?, None, String::new())
        };
        let direction = if q.oldest { "ASC" } else { "DESC" };
        let compare = if q.oldest { ">" } else { "<" };
        let statement=format!("WITH filtered AS (SELECT event,max(observed) stamp FROM argus_revision
                WHERE ws=$1 AND observed<=$2 AND ($3='' OR position(lower($3) IN lower(search_text))>0)
                AND ($4='' OR source=$4) AND ($5='' OR position(lower($5) IN lower(product))>0)
                AND ($6='' OR position(lower($6) IN lower(search_text))>0)
                AND ($7::timestamptz IS NULL OR published >= $7) AND ($8::timestamptz IS NULL OR published < $8) GROUP BY event)
             SELECT event,stamp FROM filtered WHERE ($9::timestamptz IS NULL OR stamp {compare} $9 OR (stamp=$9 AND event>$10))
             ORDER BY stamp {direction},event LIMIT $11");
        let rows = self
            .tx
            .query(
                &statement,
                &[
                    &self.ws,
                    &at,
                    &q.q,
                    &q.source,
                    &q.product,
                    &q.topic,
                    &q.after,
                    &q.before,
                    &last,
                    &key,
                    &(limit as i64 + 1),
                ],
            )
            .await?;
        let mut items = Vec::<Event>::new();
        let mut next = None;
        for r in rows.iter().take(limit) {
            let id: &str = r.get(0);
            let articles = self.articles(id, at).await?;
            let all = articles.iter().collect::<Vec<_>>();
            if let Some(e) = summarize(&all) {
                items.push(e)
            }
            if items.len() == limit && rows.len() > limit {
                let pos = Cursor {
                    scope: scope.clone(),
                    at,
                    last: r.get::<_, DateTime<Utc>>(1).fixed_offset(),
                    id: id.into(),
                };
                next = Some(URL_SAFE_NO_PAD.encode(json!(pos).to_string()));
            }
        }
        let stats=self.tx.query_one("SELECT count(DISTINCT event),max(observed) FROM argus_revision WHERE ws=$1 AND observed<=$2",&[&self.ws,&at]).await?;
        let last: Option<DateTime<Utc>> = stats.get(1);
        let stale = last.is_none_or(|v| at.signed_duration_since(v).num_days() > 7);
        Ok(
            json!({"items":items,"next":next,"coverage":stats.get::<_,i64>(0),"snapshot":at,"snapshot_id":snap,"stale":stale}),
        )
    }
    pub async fn event(&self, id: &str, q: &str) -> Result<Value> {
        let time: Moment = query(q)?;
        let at = cutoff(time.as_of)?;
        let batch = self.batch(id, at).await?;
        let frame = replay(&batch, &[], &[], at);
        let notes:Vec<Value>=self.tx.query("SELECT jsonb_build_object('id',n.id,'reference',n.reference,'text',n.body,'at',n.at,'actor',n.actor)
            FROM argus_note n JOIN argus_revision r ON r.ws=n.ws AND r.id=n.reference
            WHERE n.ws=$1 AND r.event=$2 AND n.at<=$3 AND r.observed<=$3 ORDER BY n.at DESC,n.id LIMIT 200",
            &[&self.ws,&id,&at]).await?.into_iter().map(|r|r.get(0)).collect();
        Ok(
            json!({"event":frame.events.first(),"articles":batch.articles,"notes":notes,"as_of":at,"machine_history":frame.history}),
        )
    }
    pub async fn evidence(&self, id: &str) -> Result<Value> {
        Ok(self
            .tx
            .query_opt(
                "SELECT body FROM argus_revision WHERE ws=$1 AND id=$2",
                &[&self.ws, &id],
            )
            .await?
            .ok_or_else(missing)?
            .get(0))
    }
    pub async fn diff(&self, id: &str, q: &str) -> Result<Value> {
        let span: Compare = query(q)?;
        let before = self.evidence(&span.from_revision).await?;
        let after = self.evidence(&span.to_revision).await?;
        if before["event_id"] != id || after["event_id"] != id {
            return Err(missing());
        }
        let from: Time = parse(before["observed_at"].clone())?;
        let to: Time = parse(after["observed_at"].clone())?;
        if from > to {
            return Err(bad("invalid_time"));
        }
        let fields: Vec<_> = [
            "product",
            "title",
            "revision",
            "text",
            "rules",
            "withdrawn",
            "signals",
            "aliases",
            "url",
        ]
        .iter()
        .filter(|k| before[**k] != after[**k])
        .map(|k| FieldChange {
            field: k.to_string(),
            before: before[*k].clone(),
            after: after[*k].clone(),
        })
        .collect();
        let data = self.batch(id, to).await?;
        let mut left: BTreeMap<_, _> = replay(&data, &[], &[], from)
            .tasks
            .into_iter()
            .map(|t| (t.id.clone(), t))
            .collect();
        let right = replay(&data, &[], &[], to);
        let mut tasks = vec![];
        for t in right.tasks {
            let prior = left.remove(&t.id);
            if prior.as_ref() != Some(&t) {
                tasks.push(json!({"id":t.id,"before":prior,"after":t}))
            }
        }
        for (id, t) in left {
            tasks.push(json!({"id":id,"before":t,"after":null}))
        }
        Ok(
            json!({"fields":fields,"from":from,"to":to,"references":[span.from_revision,span.to_revision],"tasks":tasks}),
        )
    }
    pub async fn graph(&self, q: &str) -> Result<Value> {
        let p: Expand = query(q)?;
        let limit = p.limit.unwrap_or(NODE_LIMIT);
        let depth = p.depth.unwrap_or(1);
        if !(2..=NODE_LIMIT).contains(&limit) || !(1..=3).contains(&depth) {
            return Err(bad("invalid_limit"));
        }
        let at = cutoff(p.as_of)?;
        let batch = self.batch(&p.seed, at).await?;
        let frame = replay(&batch, &[], &[], at);
        let mut all = event_edges(&batch.articles, &batch.components, &frame);
        all.sort_by(|a, b| {
            b.observed_at
                .cmp(&a.observed_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        let center = Node::event(&p.seed);
        let mut nodes = BTreeMap::from([(center.id.clone(), center)]);
        let mut edges = Vec::<Edge>::new();
        let mut seen = BTreeSet::new();
        let mut truncated = false;
        for _ in 0..depth {
            let keys = nodes.keys().cloned().collect::<BTreeSet<_>>();
            for edge in &all {
                if !keys.contains(&edge.from.id) && !keys.contains(&edge.to.id)
                    || !seen.insert(edge.id.clone())
                {
                    continue;
                }
                let extra = usize::from(!nodes.contains_key(&edge.from.id))
                    + usize::from(!nodes.contains_key(&edge.to.id));
                if edges.len() >= EDGE_LIMIT || nodes.len() + extra > limit {
                    truncated = true;
                    continue;
                }
                for n in [&edge.from, &edge.to] {
                    nodes.insert(n.id.clone(), n.clone());
                }
                edges.push(edge.clone())
            }
        }
        let refs: Vec<_> = edges
            .iter()
            .map(|e| &e.reference)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        Ok(
            json!({"nodes":nodes.into_values().collect::<Vec<_>>(),"edges":edges,"evidence":refs,"truncated":truncated,"as_of":at}),
        )
    }
}
