use crate::*;
use argus_domain::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rusqlite::params_from_iter;
use rusqlite::types::Value as Sql;
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Query {
    pub q: String,
    pub source: String,
    pub product: String,
    pub topic: String,
    pub after: Option<Time>,
    pub before: Option<Time>,
    pub as_of: Option<Time>,
    pub cursor: Option<String>,
    pub limit: Option<usize>,
    pub oldest: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page {
    pub items: Vec<Event>,
    pub next: Option<String>,
    pub snapshot: Time,
    pub coverage: usize,
    pub stale: bool,
}
#[derive(Debug, Serialize, Deserialize)]
struct Cursor {
    binding: String,
    snapshot: Time,
    generation: i64,
    last: i64,
    id: String,
}
/// FTS5's trigram index cannot seek one or two Unicode characters. For
/// live, unfiltered short searches, check a bounded prefix in the requested
/// page order. A full page plus the lookahead there proves that no later
/// event can enter this page. Otherwise search the entire corpus in the
/// same SQLite snapshot. The gate goes before the virtual table so that a
/// dense hit never starts the expensive scan. IN deduplicates revisions.
fn short_page(
    q: &Query,
    cursor: Option<&Cursor>,
    args: &mut Vec<Sql>,
    limit: usize,
    compare: &str,
    order: &str,
) -> Option<String> {
    if q.q.len() > 512
        || q.topic.len() > 128
        || !q.source.is_empty()
        || !q.product.is_empty()
        || q.after.is_some()
        || q.before.is_some()
    {
        return None;
    }
    let text = match (q.q.trim(), q.topic.trim()) {
        (text, "") | ("", text) if (1..=2).contains(&text.chars().count()) => text,
        _ => return None,
    };
    args.push(Sql::Text(text.to_string()));
    let start = if let Some(c) = cursor {
        args.extend([Sql::Integer(c.last), Sql::Text(c.id.clone())]);
        format!("WHERE latest {compare} ?2 OR (latest=?2 AND id>?3)")
    } else {
        String::new()
    };
    let window = 4 * limit;
    Some(format!(
        "id IN (
            WITH candidates AS MATERIALIZED (
                SELECT id FROM event_view {start} ORDER BY latest {order},id LIMIT {window}
            ), hits AS MATERIALIZED (
                SELECT c.id FROM candidates c WHERE EXISTS (
                    SELECT 1 FROM event_ref f JOIN revision r ON r.id=f.ref
                    JOIN search s ON s.rowid=r.seq
                    WHERE f.event_id=c.id AND instr(lower(s.content),lower(?1))>0
                )
            )
            SELECT id FROM hits
            UNION ALL
            SELECT f.event_id FROM (SELECT 1 WHERE (SELECT count(*) FROM hits)<={limit} LIMIT 1)
            CROSS JOIN search s JOIN event_ref f ON f.ref=s.ref
            WHERE instr(lower(s.content),lower(?1))>0
        )"
    ))
}

fn search_condition(q: &Query, args: &mut Vec<Sql>) -> Result<String> {
    if q.q.len() > 512 || q.product.len() > 512 || q.topic.len() > 128 || q.source.len() > 256 {
        return Err(err("invalid_query"));
    }
    let mut tests = vec![];
    for text in [q.q.trim(), q.topic.trim()] {
        if text.is_empty() {
            continue;
        }
        if text.chars().count() >= 3 {
            tests.push("r.seq IN (SELECT rowid FROM search WHERE search MATCH ?)");
            args.push(format!("\"{}\"", text.replace('"', "\"\"")).into());
        } else {
            tests
                .push("r.seq IN (SELECT rowid FROM search WHERE instr(lower(content),lower(?))>0)");
            args.push(text.to_string().into());
        }
    }
    if !q.source.is_empty() {
        tests.push("r.source=?");
        args.push(q.source.clone().into())
    }
    if !q.product.is_empty() {
        tests.push("instr(lower(json_extract(r.body,'$.product')),lower(?))>0");
        args.push(q.product.clone().into())
    }
    if let Some(after) = q.after {
        tests.push("r.published>=?");
        args.push(after.timestamp_micros().into())
    }
    if let Some(before) = q.before {
        tests.push("r.published<?");
        args.push(before.timestamp_micros().into())
    }
    Ok(tests.join(" AND "))
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EventSource {
    pub id: String,
    pub name: String,
}
impl Store {
    /// The registry also contains directory-only links, while imported evidence
    /// can use a publisher-specific source ID that is absent from the registry.
    pub fn event_sources(&self, at: Time, historical: bool) -> Result<Vec<EventSource>> {
        let mut names = std::collections::HashMap::new();
        for item in catalog() {
            names.insert(item.id, item.name);
        }
        if !historical {
            for live in self.sources()? {
                names.insert(live.config.id, live.config.name);
            }
        }
        let mut query = self
            .db
            .prepare("SELECT DISTINCT source FROM revision WHERE observed<=? ORDER BY source")?;
        let sources = query.query_map([at.timestamp_micros()], |r| r.get::<_, String>(0))?;
        let mut keys = Vec::new();
        for row in sources {
            let id = row?;
            let name = names.remove(&id).unwrap_or_else(|| id.clone());
            keys.push(EventSource { id, name });
        }
        Ok(keys)
    }
    pub fn events(&self, q: &Query, now: Time) -> Result<Page> {
        let limit = q.limit.unwrap_or(50).clamp(1, 200);
        let mut bare = q.clone();
        bare.cursor = None;
        let generation:i64=self.db.query_row("SELECT coalesce((SELECT max(seq) FROM revision),0)+coalesce((SELECT max(seq) FROM event_link),0)",[],|r|r.get(0))?;
        let binding = digest("cursor", &(self.id()?, bare))?;
        let cursor = match &q.cursor {
            None => None,
            Some(raw) => {
                if raw.len() > 2048 {
                    return Err(err("invalid_cursor"));
                }
                let c: Cursor = serde_json::from_slice(
                    &URL_SAFE_NO_PAD
                        .decode(raw)
                        .map_err(|_| err("invalid_cursor"))?,
                )
                .map_err(|_| err("invalid_cursor"))?;
                if c.binding != binding || c.generation != generation || c.snapshot > now {
                    return Err(err("stale_cursor"));
                }
                Some(c)
            }
        };
        let snapshot = cursor
            .as_ref()
            .map_or(q.as_of.unwrap_or(now), |c| c.snapshot);
        if snapshot > now {
            return Err(err("future_view"));
        }
        let mut args = Vec::new();
        let (compare, order) = if q.oldest {
            (">", "ASC")
        } else {
            ("<", "DESC")
        };
        let mut terms = Vec::new();
        let mut sql = if q.as_of.is_some() {
            args.extend([
                Sql::Integer(snapshot.timestamp_micros()),
                Sql::Integer(snapshot.timestamp_micros()),
            ]);
            let inner = search_condition(q, &mut args)?;
            let filters = if inner.is_empty() {
                String::new()
            } else {
                format!(" AND {inner}")
            };
            format!("SELECT id,latest,NULL FROM (
                SELECT coalesce((SELECT target FROM event_link WHERE ref=r.id AND at<=? ORDER BY at DESC,seq DESC LIMIT 1),r.event_id) AS id,max(r.observed) latest
                FROM revision r WHERE r.observed<=? {filters} GROUP BY 1)")
        } else if let Some(predicate) =
            short_page(q, cursor.as_ref(), &mut args, limit, compare, order)
        {
            terms.push(predicate);
            "SELECT id,latest,body FROM event_view".into()
        } else {
            let inner = search_condition(q, &mut args)?;
            if !inner.is_empty() {
                terms.push(format!("id IN (SELECT f.event_id FROM revision r JOIN event_ref f ON f.ref=r.id WHERE {inner})"));
            }
            "SELECT id,latest,body FROM event_view".into()
        };
        if let Some(c) = cursor {
            terms.push(format!("(latest {compare} ? OR (latest=? AND id>?))"));
            args.extend([Sql::Integer(c.last), Sql::Integer(c.last), Sql::Text(c.id)]);
        }
        if !terms.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&terms.join(" AND "));
        }
        sql.push_str(&format!(" ORDER BY latest {order},id LIMIT {}", limit + 1));
        let mut stmt = self.db.prepare_cached(&sql)?;
        let mut result = stmt.query(params_from_iter(args))?;
        let mut items = vec![];
        let mut last = (0, String::new());
        let mut more = false;
        while let Some(row) = result.next()? {
            if items.len() == limit {
                more = true;
                break;
            }
            let id: String = row.get(0)?;
            let item = match row.get::<_, Option<String>>(2)? {
                Some(body) => decode(&body)?,
                None => detail_at(&self.db, &id, snapshot, true, false)?
                    .frame
                    .events
                    .pop()
                    .ok_or_else(|| err("not_found"))?,
            };
            items.push(item);
            last = (row.get(1)?, id);
        }
        let next = if more {
            Some(URL_SAFE_NO_PAD.encode(encode(&Cursor {
                binding,
                snapshot,
                generation,
                last: last.0,
                id: last.1,
            })?))
        } else {
            None
        };
        let (coverage, failed): (usize, usize) = if q.as_of.is_some() {
            // Current health is mutable. Recover past successes from committed
            // sync jobs and past failures from the ordered local audit trail.
            self.db.query_row(
                "WITH attempts AS (
                     SELECT s.source,s.at,a.seq,1 AS ok FROM sync_run s
                     JOIN job j ON j.id=s.id AND j.kind='sync' AND j.status='done'
                     JOIN audit a ON a.subject=s.id AND a.action='import'
                     WHERE s.at<=?1 AND s.result='ok'
                     UNION ALL
                     SELECT subject,at,seq,0 FROM audit WHERE action='sync' AND at<=?1 AND result<>'ok'
                 ), ranked AS (
                     SELECT source,ok,row_number() OVER (PARTITION BY source ORDER BY at DESC, seq DESC) AS n
                     FROM attempts
                 ) SELECT count(DISTINCT source) FILTER (WHERE ok=1),
                       count(*) FILTER (WHERE ok=0 AND n=1) FROM ranked",
                [snapshot.timestamp_micros()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?
        } else {
            self.db.query_row(
                "SELECT count(last_success),count(error) FROM source",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?
        };
        Ok(Page {
            items,
            next,
            snapshot,
            coverage,
            stale: coverage == 0 || failed != 0,
        })
    }
    pub fn detail(&self, id: &str, at: Time, latest_rules: bool) -> Result<Detail> {
        let detail = detail_at(&self.db, id, at, true, latest_rules)?;
        if detail.articles.is_empty() {
            return Err(err("not_found"));
        }
        Ok(detail)
    }
    pub fn tasks(&self, limit: usize) -> Result<Vec<Task>> {
        rows(
            &self.db,
            "SELECT body FROM task ORDER BY priority, json_extract(body,'$.critical') DESC, julianday(json_extract(body,'$.since')),id LIMIT ?",
            [limit.min(1000)],
        )
    }
    pub fn task_page(&self, filter: &str, state: &str, offset: usize) -> Result<Vec<Task>> {
        if filter.len() > 512 || state.len() > 40 || offset > 10_000_000 {
            return Err(err("invalid_query"));
        }
        rows(&self.db, "SELECT body FROM task WHERE instr(lower(body),lower(?1))>0 AND
            (?2='' OR json_extract(body,'$.state')=?2 OR (?2='outstanding' AND json_extract(body,'$.outstanding')))
            ORDER BY priority,json_extract(body,'$.critical') DESC,julianday(json_extract(body,'$.since')),id LIMIT 201 OFFSET ?3",
            params![filter,state,offset])
    }
    pub fn snapshots(&self, at: Time, offset: usize) -> Result<Value> {
        let list:Vec<Value>=rows(&self.db,"SELECT json_object('id',s.id,'observed',s.observed,'collected',s.collected,
          'coverage',s.coverage,'format',s.format,'count',(SELECT count(*) FROM component c WHERE c.snapshot=s.id AND c.observed<=?1))
          FROM snapshot s WHERE s.observed<=?1 ORDER BY s.observed DESC,s.id LIMIT 101 OFFSET ?2",params![at.timestamp_micros(),offset])?;
        Ok(json!(list))
    }
    pub fn inventory(&self, at: Time, filter: &str, offset: usize) -> Result<Vec<Component>> {
        self.inventory_page(at, filter, offset, "")
    }
    pub fn inventory_page(
        &self,
        at: Time,
        filter: &str,
        offset: usize,
        snapshot: &str,
    ) -> Result<Vec<Component>> {
        if filter.len() > 512 || snapshot.len() > 512 || offset > 10_000_000 {
            return Err(err("invalid_query"));
        }
        if !snapshot.is_empty() {
            return rows(
                &self.db,
                "SELECT body FROM component WHERE observed<=?1 AND snapshot=?2 AND instr(lower(body),lower(?3))>0 ORDER BY seq LIMIT 201 OFFSET ?4",
                params![at.timestamp_micros(), snapshot, filter, offset],
            );
        }
        rows(&self.db,"SELECT c.body FROM component c WHERE observed<=?1 AND
            c.seq=(SELECT seq FROM component j WHERE j.component_key=c.component_key AND j.observed<=?1 ORDER BY j.collected DESC,j.observed DESC,j.seq DESC LIMIT 1)
            AND instr(lower(c.body),lower(?2))>0 ORDER BY c.collected DESC,c.seq LIMIT 201 OFFSET ?3",params![at.timestamp_micros(),filter,offset])
    }
    pub fn note(
        &mut self,
        id: &str,
        event: &str,
        reference: &str,
        text: &str,
        kind: &str,
        now: Time,
    ) -> Result<Value> {
        if text.trim().is_empty()
            || text.len() > 8192
            || !matches!(kind, "note" | "feedback" | "star" | "unstar")
        {
            return Err(err("invalid_note"));
        }
        once(
            &mut self.db,
            id,
            &digest("note", &(event, reference, text, kind))?,
            now,
            |tx| {
                if !tx
                    .prepare("SELECT 1 FROM event_ref WHERE event_id=? AND ref=?")?
                    .exists(params![event, reference])?
                {
                    return Err(err("invalid_evidence"));
                }
                tx.execute(
                    "INSERT INTO note VALUES(?,?,?,?,?,?)",
                    params![id, event, reference, now.timestamp_micros(), text, kind],
                )?;
                audit(tx, now, "note", reference, "ok")?;
                Ok(json!({"id":id}))
            },
        )
    }
    pub fn views(&self) -> Result<Vec<Value>> {
        rows(&self.db, "SELECT body FROM saved_view ORDER BY at DESC", [])
    }
    pub fn save_view(
        &mut self,
        id: &str,
        name: &str,
        q: Option<Query>,
        now: Time,
    ) -> Result<Value> {
        if !valid_id(name) {
            return Err(err("invalid_name"));
        }
        once(&mut self.db, id, &digest("view", &(name, &q))?, now, |tx| {
            if let Some(mut query) = q {
                query.cursor = None;
                tx.execute(
                    "INSERT OR REPLACE INTO saved_view VALUES(?,?,?)",
                    params![
                        name,
                        now.timestamp_micros(),
                        encode(&json!({"name":name,"query":query}))?
                    ],
                )?;
            } else {
                tx.execute("DELETE FROM saved_view WHERE id=?", [name])?;
            }
            Ok(json!({"name":name}))
        })
    }
}
