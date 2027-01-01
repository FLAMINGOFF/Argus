//! Disposable local graph projections. Historical expansion is always computed
//! from its own frame, never by hiding selected rows in the latest result.
use crate::*;
use argus_domain::*;
use std::collections::{BTreeMap, BTreeSet};

pub const NODE_LIMIT: usize = 120;
pub const EDGE_LIMIT: usize = 240;
fn insert(db: &Connection, owner: &str, edges: impl IntoIterator<Item = Edge>) -> Result<()> {
    let mut s = db.prepare_cached(
        "INSERT INTO edge(id,event_id,src,dst,ref,observed,body,owner) VALUES(?,?,?,?,?,?,?,?)",
    )?;
    for e in edges {
        if !e.validate() {
            return Err(err("invalid_relation"));
        }
        s.execute(params![
            e.id,
            e.event_id,
            e.from.id,
            e.to.id,
            e.reference,
            e.observed_at.timestamp_micros(),
            encode(&e)?,
            owner
        ])?;
    }
    Ok(())
}
pub(crate) fn index_event_graph(db: &Connection, d: &Detail) -> Result<()> {
    insert(db, "", event_edges(&d.articles, &d.components, &d.frame))
}
pub(crate) fn index_inventory_graph(db: &Connection, key: &str) -> Result<()> {
    let owner = format!("inventory/{key}");
    db.prepare_cached("DELETE FROM edge WHERE owner=?")?
        .execute([&owner])?;
    if let Some(c)=rows::<Component,_>(db,"SELECT body FROM component WHERE component_key=? ORDER BY collected DESC,observed DESC,seq DESC LIMIT 1",[key])?.pop(){
        insert(db,&owner, inventory_edges(&c))?;
    }
    Ok(())
}
pub(crate) fn index_report_graph(db: &Connection, r: &Report) -> Result<()> {
    let owner = format!("report/{}", r.id);
    let mut unique = BTreeSet::new();
    insert(
        db,
        &owner,
        r.body
            .sources
            .iter()
            .filter(|s| unique.insert(&s.reference))
            .map(|c| report_edge(&r.id, &r.body.title, r.at, &c.reference)),
    )
}
pub(crate) fn rebuild_other_graphs(db: &Connection) -> Result<()> {
    let mut query = db.prepare("SELECT DISTINCT component_key FROM component")?;
    for item in query.query_map([], |row| row.get::<_, String>(0))? {
        index_inventory_graph(db, &item?)?;
    }
    let mut query = db.prepare("SELECT body FROM report")?;
    for item in query.query_map([], |row| row.get::<_, String>(0))? {
        index_report_graph(db, &decode(&item?)?)?;
    }
    Ok(())
}
pub(crate) fn migrate_graph(db: &Connection) -> Result<()> {
    db.execute("DELETE FROM edge", [])?;
    rebuild_other_graphs(db)?;
    let ids: Vec<String> = rows(db, "SELECT json_quote(id) FROM event_view", [])?;
    for id in ids {
        let d = detail_at(db, &id, chrono::Utc::now().fixed_offset(), false, false)?;
        index_event_graph(db, &d)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct GraphQuery {
    pub event_id: String,
    pub focus: String,
    pub asset: String,
    pub compact: bool,
    pub current_rules: bool,
    pub cursor: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GraphPage {
    pub focus: String,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub next: Option<String>,
    pub truncated: Option<String>,
    pub duplicate_nodes: usize,
    pub as_of: Time,
}

struct Window<'a> {
    query: &'a GraphQuery,
    binding: String,
    after: String,
    focus: String,
    nodes: BTreeMap<String, Node>,
    edges: Vec<Edge>,
    truncated: Option<String>,
}
impl Window<'_> {
    fn push(&mut self, e: Edge) -> bool {
        if e.id <= self.after
            || (e.from.id != self.focus && e.to.id != self.focus)
            || (self.query.compact && !e.brief())
            || (!self.query.asset.is_empty()
                && e.asset.as_ref().is_some_and(|a| a != &self.query.asset))
        {
            return true;
        }
        let extra = [&e.from, &e.to]
            .into_iter()
            .filter(|node| !self.nodes.contains_key(&node.id))
            .count();
        if self.nodes.len() + extra > NODE_LIMIT || self.edges.len() == EDGE_LIMIT {
            self.truncated = Some(
                if self.edges.len() == EDGE_LIMIT {
                    "edge_limit"
                } else {
                    "node_limit"
                }
                .into(),
            );
            return false;
        }
        for v in [&e.from, &e.to] {
            self.nodes
                .entry(v.id.clone())
                .and_modify(|n| {
                    if n.label == n.key {
                        n.label = v.label.clone()
                    }
                })
                .or_insert_with(|| v.clone());
        }
        self.edges.push(e);
        true
    }
    fn page(self, at: Time) -> GraphPage {
        let next = self
            .truncated
            .as_ref()
            .and_then(|_| self.edges.last())
            .map(|e| format!("{}.{}", self.binding, e.id));
        let duplicate_nodes = (2 * self.edges.len()).saturating_sub(self.nodes.len());
        GraphPage {
            nodes: self.nodes.into_values().collect(),
            edges: self.edges,
            focus: self.focus,
            truncated: self.truncated,
            next,
            duplicate_nodes,
            as_of: at,
        }
    }
}
impl Store {
    pub fn graph(&self, q: &GraphQuery, as_of: Option<Time>, now: Time) -> Result<GraphPage> {
        if !valid_id(&q.event_id) || q.focus.len() > 160 || q.asset.len() > 256 {
            return Err(err("invalid_query"));
        }
        let at = as_of.unwrap_or(now);
        if at > now {
            return Err(err("future_view"));
        }
        let focus = if q.focus.is_empty() {
            Node::event(&q.event_id).id
        } else {
            q.focus.clone()
        };
        let generation: i64 =
            self.db
                .query_row("SELECT coalesce(max(seq),0) FROM audit", [], |row| {
                    row.get(0)
                })?;
        let binding = digest(
            "graph",
            &(
                self.id()?,
                generation,
                &q.event_id,
                &focus,
                &q.asset,
                q.compact,
                q.current_rules,
                as_of,
            ),
        )?;
        let after = if let Some(cursor) = &q.cursor {
            let (token, id) = cursor
                .split_once('.')
                .ok_or_else(|| err("invalid_cursor"))?;
            if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(err("invalid_cursor"));
            }
            if token != binding {
                return Err(err("stale_cursor"));
            }
            id.to_owned()
        } else {
            String::new()
        };
        let mut window = Window {
            query: q,
            binding,
            after,
            focus,
            nodes: BTreeMap::new(),
            edges: vec![],
            truncated: None,
        };
        if as_of.is_some() || q.current_rules {
            let d = self.detail(&q.event_id, at, q.current_rules)?;
            let mut list = event_edges(&d.articles, &d.components, &d.frame);
            let mut latest: BTreeMap<String, &Component> = BTreeMap::new();
            for c in &d.components {
                let best = latest.entry(c.key()).or_insert(c);
                if (c.collected_at, c.observed_at) >= (best.collected_at, best.observed_at) {
                    *best = c;
                }
            }
            for c in latest.values() {
                list.extend(inventory_edges(c))
            }
            let reports: Vec<Edge> = rows(
                &self.db,
                "SELECT body FROM edge WHERE (src=?1 OR dst=?1) AND owner LIKE 'report/%' AND observed<=?2 AND id>?3 ORDER BY id LIMIT 241",
                params![window.focus, at.timestamp_micros(), window.after],
            )?;
            list.extend(reports);
            list.sort_by(|a, b| a.id.cmp(&b.id));
            for edge in list {
                if !window.push(edge) {
                    break;
                }
            }
        } else {
            let mut stmt=self.db.prepare_cached(
               "SELECT id,body FROM edge WHERE src=?1 AND id>?2 AND observed<=?3 AND (event_id=?4 OR event_id='')
                UNION ALL
                SELECT id,body FROM edge WHERE dst=?1 AND id>?2 AND observed<=?3 AND (event_id=?4 OR event_id='')
                ORDER BY id")?;
            let mut stream = stmt.query(params![
                window.focus,
                window.after,
                at.timestamp_micros(),
                q.event_id
            ])?;
            while let Some(row) = stream.next()? {
                if !window.push(decode(&row.get::<_, String>(1)?)?) {
                    break;
                }
            }
        }
        Ok(window.page(at))
    }
    pub fn edge_count(&self) -> Result<usize> {
        Ok(self
            .db
            .query_row("SELECT count(*) FROM edge", [], |r| r.get(0))?)
    }
}
