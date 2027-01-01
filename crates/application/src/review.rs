//! Source lineage, append-only event corrections, and time-bound policy changes.
use crate::*;
use argus_domain::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaimRef {
    pub id: String,
    pub revision: String,
    pub origin: String,
    pub locator: String,
    pub quote_hash: String,
    pub kind: String,
}

fn claims(a: &Article) -> Result<Vec<ClaimRef>> {
    let origin = a.cites.clone().unwrap_or_else(|| a.document());
    let make = |kind: &str, locator: String, quote: &str| {
        let quote_hash = hash(quote);
        ClaimRef {
            id: stable(&[&a.evidence_id, &locator, &quote_hash]),
            revision: a.evidence_id.clone(),
            origin: origin.clone(),
            locator,
            quote_hash,
            kind: kind.into(),
        }
    };
    let mut refs = vec![];
    if !a.text.is_empty() {
        refs.push(make(
            "text",
            format!("text:0..{}", a.text.chars().count()),
            &a.text,
        ));
    } else {
        refs.push(make("title", "/title".into(), &a.title));
    }
    for (i, r) in a.rules.iter().enumerate() {
        refs.push(make("range", format!("/rules/{i}"), &encode(r)?))
    }
    if a.signals != Signals::default() {
        refs.push(make("signal", "/signals".into(), &encode(&a.signals)?))
    }
    Ok(refs)
}
pub(crate) fn index_claims(db: &Connection, a: &Article) -> Result<()> {
    let mut insert =
        db.prepare_cached("INSERT OR IGNORE INTO evidence_claim VALUES(?,?,?,?,?,?)")?;
    for c in claims(a)? {
        insert.execute(params![
            c.id,
            c.revision,
            c.origin,
            c.locator,
            c.quote_hash,
            c.kind
        ])?;
    }
    Ok(())
}
pub(crate) fn migrate_claims(db: &Connection) -> Result<()> {
    let mut stmt = db.prepare("SELECT body FROM revision")?;
    for item in stmt.query_map([], |r| r.get::<_, String>(0))? {
        index_claims(db, &decode(&item?)?)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Lineage {
    pub root: String,
    pub source: String,
    pub active: bool,
    pub withdrawn: bool,
    pub copies: Vec<String>,
    pub claims: Vec<ClaimRef>,
    pub status: EvidenceState,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub independent: usize,
    pub lineages: Vec<Lineage>,
    pub disputes: Vec<Dispute>,
    pub unlinked: Vec<String>,
    pub changes: Vec<Link>,
    pub candidates: Vec<Event>,
    pub policy: Policy,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub reference: String,
    pub original: String,
    pub target: String,
    pub reason: String,
    pub at: Time,
    pub request: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Regroup {
    pub reference: String,
    pub expected_event: String,
    pub target: String,
    pub reason: String,
}
fn current_target(db: &Connection, reference: &str) -> Result<String> {
    db.prepare_cached("SELECT event_id FROM event_ref WHERE ref=?")?
        .query_row([reference], |r| r.get(0))
        .optional()?
        .ok_or_else(|| err("not_found"))
}
fn history(db: &Connection, event: &str, at: Time) -> Result<Vec<Link>> {
    let mut stmt=db.prepare_cached("SELECT ref,original,target,reason,at,request FROM event_link WHERE (target=?1 OR original=?1) AND at<=?2 ORDER BY at DESC,seq DESC LIMIT 500")?;
    let mut stream = stmt.query(params![event, at.timestamp_micros()])?;
    let mut result = vec![];
    while let Some(r) = stream.next()? {
        result.push(Link {
            reference: r.get(0)?,
            original: r.get(1)?,
            target: r.get(2)?,
            reason: r.get(3)?,
            at: from_micros(r.get(4)?)?,
            request: r.get(5)?,
        });
    }
    Ok(result)
}
fn change_event(tx: &Connection, rid: &str, g: &Regroup, now: Time) -> Result<Vec<Link>> {
    if !valid_id(&g.reference)
        || !valid_id(&g.target)
        || g.expected_event == g.target
        || g.reason.trim().is_empty()
        || g.reason.len() > 4096
        || g.target.trim() != g.target
    {
        return Err(err("invalid_correction"));
    }
    if current_target(tx, &g.reference)? != g.expected_event {
        return Err(err("version_conflict"));
    }
    let mut refs = BTreeSet::new();
    let mut queue = VecDeque::from([g.reference.clone()]);
    // Keep revisions of one document and its declared copies together.
    while let Some(reference) = queue.pop_front() {
        if !refs.insert(reference.clone()) {
            continue;
        }
        if refs.len() > 50_000 {
            return Err(err("too_many_items"));
        }
        let ids:Vec<String>=rows(tx,"SELECT json_quote(id) FROM revision r JOIN event_ref f ON f.ref=r.id
             WHERE f.event_id=?1 AND (r.document=(SELECT document FROM revision WHERE id=?2) OR json_extract(r.body,'$.cites')=?2)",
            params![g.expected_event,reference])?;
        queue.extend(ids.into_iter().filter(|s| !refs.contains(s)));
    }
    let mut records = vec![];
    for reference in &refs {
        tx.prepare_cached(
            "INSERT INTO event_link(ref,original,target,at,reason,request) VALUES(?,?,?,?,?,?)",
        )?
        .execute(params![
            reference,
            g.expected_event,
            g.target,
            now.timestamp_micros(),
            g.reason,
            rid
        ])?;
        tx.prepare_cached("UPDATE event_ref SET event_id=? WHERE ref=?")?
            .execute(params![g.target, reference])?;
        records.push(Link {
            reference: reference.clone(),
            original: g.expected_event.clone(),
            target: g.target.clone(),
            reason: g.reason.clone(),
            at: now,
            request: rid.into(),
        });
    }
    for event in [&g.target, &g.expected_event] {
        tx.execute("DELETE FROM affected_product WHERE event_id=?", [event])?;
        let mut q = tx.prepare(
            "SELECT r.seq,r.body FROM revision r JOIN event_ref f ON f.ref=r.id WHERE f.event_id=?",
        )?;
        let mut articles = q.query([event])?;
        while let Some(r) = articles.next()? {
            let seq: i64 = r.get(0)?;
            let mut a: Article = decode(&r.get::<_, String>(1)?)?;
            a.event_id = event.clone();
            tx.prepare_cached("DELETE FROM search WHERE rowid=?")?
                .execute([seq])?;
            index_article(tx, &a, seq)?;
        }
        // Historical alerts must not be redelivered by reclassification.
        project(tx, event, now, false)?;
    }
    audit(tx, now, "regroup", &g.reference, "ok")?;
    Ok(records)
}

fn lineage(a: &Article, all: &BTreeMap<&str, &Article>) -> Option<String> {
    let mut v = a;
    let mut seen = BTreeSet::new();
    while let Some(id) = v.cites.as_deref() {
        if !seen.insert(id) {
            return None;
        }
        v = *all.get(id)?;
    }
    (v.kind != Kind::Reprint).then(|| v.evidence_id.clone())
}
fn effective_policy(db: &Connection, at: Time) -> Result<Policy> {
    Ok(rows::<Policy, _>(
        db,
        "SELECT body FROM policy WHERE at<=? ORDER BY at DESC,seq DESC LIMIT 1",
        [at.timestamp_micros()],
    )?
    .pop()
    .unwrap_or_else(|| Policy::default_at(chrono::DateTime::UNIX_EPOCH.fixed_offset())))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyEdit {
    pub expected_version: String,
    pub cvss: f64,
    pub percentile: f64,
    pub preferred_source: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Recalculation {
    pub policy: Policy,
    pub previous: Policy,
    pub evaluated: usize,
    pub changed: usize,
    pub examples: Vec<TaskChange>,
}
impl Store {
    pub fn policies(&self, at: Time) -> Result<Vec<Policy>> {
        let mut p: Vec<Policy> = rows(
            &self.db,
            "SELECT body FROM policy WHERE at<=? ORDER BY at DESC,seq DESC LIMIT 100",
            [at.timestamp_micros()],
        )?;
        p.push(Policy::default_at(
            chrono::DateTime::UNIX_EPOCH.fixed_offset(),
        ));
        Ok(p)
    }
    pub fn set_policy(&mut self, rid: &str, edit: PolicyEdit, now: Time) -> Result<Recalculation> {
        if !(0.0..=10.0).contains(&edit.cvss)
            || !(0.0..=1.0).contains(&edit.percentile)
            || edit
                .preferred_source
                .as_ref()
                .is_some_and(|s| !valid_id(s) || private_fragment(s))
        {
            return Err(err("invalid_policy"));
        }
        once(&mut self.db, rid, &digest("policy", &edit)?, now, |tx| {
            let previous = effective_policy(tx, now)?;
            if edit.expected_version != previous.version {
                return Err(error_detail(
                    "version_conflict",
                    json!({"version":previous.version}),
                ));
            }
            let seq: i64 = tx.query_row("SELECT coalesce(max(seq),0)+1 FROM policy", [], |r| {
                r.get(0)
            })?;
            let policy = Policy {
                at: now,
                version: format!("{RULE_VERSION}-p{seq}"),
                cvss: edit.cvss,
                percentile: edit.percentile,
                preferred_source: edit.preferred_source,
            };
            tx.execute(
                "INSERT INTO policy(at,body) VALUES(?,?)",
                params![now.timestamp_micros(), encode(&policy)?],
            )?;
            let ids: Vec<String> = rows(
                tx,
                "SELECT DISTINCT json_quote(event_id) FROM task ORDER BY 1",
                [],
            )?;
            let mut result = Recalculation {
                policy,
                previous,
                evaluated: 0,
                changed: 0,
                examples: vec![],
            };
            for event in ids {
                let old: Vec<Task> = rows(
                    tx,
                    "SELECT body FROM task WHERE event_id=? ORDER BY id",
                    [&event],
                )?;
                project(tx, &event, now, false)?;
                for before in old {
                    result.evaluated += 1;
                    let after = stored_task(tx, &before.id)?;
                    if before.priority != after.priority
                        || before.state != after.state
                        || before.advisory_ref != after.advisory_ref
                        || before.reasons != after.reasons
                    {
                        result.changed += 1;
                        if result.examples.len() < 20 {
                            result.examples.push(TaskChange {
                                before: Some(before),
                                after: Some(after),
                            });
                        }
                    }
                }
            }
            audit(tx, now, "policy", &result.policy.version, "ok")?;
            Ok(result)
        })
    }
    pub fn regroup(&mut self, rid: &str, g: Regroup, now: Time) -> Result<Vec<Link>> {
        once(&mut self.db, rid, &digest("regroup", &g)?, now, |tx| {
            change_event(tx, rid, &g, now)
        })
    }
    pub fn resolve_event(&self, event: &str, at: Time) -> Result<String> {
        let mut id = event.to_owned();
        let mut seen = BTreeSet::new();
        while seen.insert(id.clone()) {
            if !event_batch(&self.db, &id, at, true)?.articles.is_empty() {
                return Ok(id);
            }
            let targets: Vec<String> = rows(
                &self.db,
                "SELECT DISTINCT json_quote(target) FROM event_link WHERE original=?1 AND at<=?2 AND request=(SELECT request FROM event_link WHERE original=?1 AND at<=?2 ORDER BY seq DESC LIMIT 1)",
                params![id, at.timestamp_micros()],
            )?;
            if targets.len() != 1 {
                break;
            }
            id = targets[0].clone();
        }
        Err(err("not_found"))
    }
    pub fn check_sources(&self, event_id: &str, at: Time, historical: bool) -> Result<Check> {
        let d = self.detail(event_id, at, false)?;
        let ev = &d.frame.events[0];
        let disputes = disputes(&d.articles);
        let by_id = d
            .articles
            .iter()
            .map(|a| (a.evidence_id.as_str(), a))
            .collect::<BTreeMap<_, _>>();
        let mut copies: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut unlinked = vec![];
        for a in &d.articles {
            match lineage(a, &by_id) {
                Some(parent) if parent != a.evidence_id => copies
                    .entry(parent)
                    .or_default()
                    .push(a.evidence_id.clone()),
                None => unlinked.push(a.evidence_id.clone()),
                _ => {}
            }
        }
        let mut lineages = vec![];
        let mut independent = BTreeSet::new();
        for a in d
            .articles
            .iter()
            .filter(|a| a.cites.is_none() && a.kind != Kind::Reprint)
        {
            let active = ev.active_refs.contains(&a.evidence_id) && !a.withdrawn;
            if active {
                independent.insert(&a.source);
            }
            let status = if a.withdrawn {
                EvidenceState::Withdrawn
            } else if !active {
                EvidenceState::Superseded
            } else if disputes.iter().any(|d| d.refs.contains(&a.evidence_id)) {
                EvidenceState::Conflict
            } else if a.kind == Kind::Signal {
                EvidenceState::Supported
            } else {
                EvidenceState::Confirmed
            };
            lineages.push(Lineage {
                root: a.evidence_id.clone(),
                source: a.source.clone(),
                active,
                withdrawn: a.withdrawn,
                copies: copies.remove(&a.evidence_id).unwrap_or_default(),
                claims: claims(a)?,
                status,
            })
        }
        let candidates = if historical {
            Vec::new()
        } else {
            rows(
                &self.db,
                "SELECT body FROM event_view WHERE id!=?1 AND (lower(json_extract(body,'$.title'))=lower(?2) OR (?3<>'' AND lower(json_extract(body,'$.product'))=lower(?3))) ORDER BY latest DESC,id LIMIT 12",
                params![ev.id, ev.title, ev.product],
            )?
        };
        Ok(Check {
            independent: independent.len(),
            lineages,
            unlinked,
            changes: history(&self.db, event_id, at)?,
            disputes,
            candidates,
            policy: effective_policy(&self.db, at)?,
        })
    }
}
