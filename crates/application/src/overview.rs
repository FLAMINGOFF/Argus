//! The local inbox and measurable outcomes. A read mark updates only the inbox.
//! No analytics or user content leaves the workspace.
use crate::{paging::Position, *};
use argus_domain::Alert;
use chrono::Duration;
use std::collections::HashSet;

#[derive(Debug, Serialize)]
pub struct InboxItem {
    #[serde(flatten)]
    pub alert: Alert,
    pub event_id: Option<String>,
    pub read: bool,
}
#[derive(Debug, Serialize)]
pub struct Inbox {
    pub items: Vec<InboxItem>,
    pub next: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct Metrics {
    pub start: Time,
    pub end: Time,
    pub days: u32,
    pub covered: u32,
    pub assessments: usize,
    pub traceable: usize,
    pub alerts: usize,
    pub repeated: usize,
    pub tasks: usize,
    pub unknown: usize,
    pub missing_version: usize,
    pub closures: usize,
    pub missing_duration: usize,
    pub median_seconds: Option<i64>,
}

impl Store {
    pub fn inbox(&self, cursor: Option<&str>, now: Time) -> Result<Inbox> {
        let maximum = self.db.query_row(
            "SELECT coalesce(max(rowid),0) FROM notification",
            [],
            |row| row.get(0),
        )?;
        let mut pos = Position::start(
            &self.id()?,
            "inbox",
            cursor,
            maximum,
            now.timestamp_micros(),
        )?;
        let mut stmt = self.db.prepare(
            "SELECT at,key,body,event_id,opened_at IS NOT NULL FROM notification
             WHERE rowid<=?1 AND at<=?2 AND (at,key)<(?3,?4)
             ORDER BY at DESC,key DESC LIMIT 51",
        )?;
        let mut rows = stmt.query(params![pos.through, pos.snapshot, pos.cutoff, pos.id])?;
        let mut page = Inbox {
            items: Vec::new(),
            next: None,
        };
        while let Some(row) = rows.next()? {
            if page.items.len() == 50 {
                page.next = Some(pos.token()?);
                break;
            }
            pos.cutoff = row.get(0)?;
            pos.id = row.get(1)?;
            page.items.push(InboxItem {
                alert: decode(&row.get::<_, String>(2)?)?,
                event_id: row.get(3)?,
                read: row.get(4)?,
            });
        }
        Ok(page)
    }
    pub fn mark_read(&mut self, request: &str, keys: &[String], now: Time) -> Result<usize> {
        if keys.is_empty() || keys.len() > 50 || !keys.iter().all(|k| valid_id(k)) {
            return Err(err("invalid_query"));
        }
        once(
            &mut self.db,
            request,
            &digest("mark-read", &keys)?,
            now,
            |tx| {
                let mut count = 0;
                for key in keys {
                    let opened = tx
                        .query_row(
                            "SELECT opened_at IS NOT NULL FROM notification WHERE key=? AND at<=?",
                            params![key, now.timestamp_micros()],
                            |r| r.get::<_, bool>(0),
                        )
                        .optional()?
                        .ok_or_else(|| err("not_found"))?;
                    if !opened {
                        count += tx.execute(
                            "UPDATE notification SET opened_at=? WHERE key=? AND opened_at IS NULL",
                            params![now.timestamp_micros(), key],
                        )?;
                    }
                }
                if count > 0 {
                    audit(tx, now, "read", "inbox", "acknowledged")?;
                }
                Ok(count)
            },
        )
    }

    /// Rolling (start, end] intervals of exactly 24 hours. Current unresolved
    /// tasks include observations from before start so stale data stays visible.
    pub fn metrics(&self, days: u32, end: Time) -> Result<Metrics> {
        if !(1..=365).contains(&days) {
            return Err(err("invalid_query"));
        }
        let start = end
            .checked_sub_signed(Duration::days(days.into()))
            .ok_or_else(|| err("invalid_time"))?;
        let range = [start.timestamp_micros(), end.timestamp_micros()];
        let db = self.db.unchecked_transaction()?;
        let covered = db.query_row(
            "SELECT count(DISTINCT ((?2-at)/86400000000)) FROM sync_run
             WHERE at>?1 AND at<=?2 AND result='ok'",
            range,
            |r| r.get(0),
        )?;
        // Check every input independently of the notification's de-duplication key.
        let (alerts, repeated) = repetitions(&db, range)?;
        // A full trace requires a real, time-visible source revision plus the
        // exact component in the inventory snapshot and every supporting source.
        let (assessments,traceable)=db.query_row(
            "SELECT count(*),count(*) FILTER(WHERE
             EXISTS(SELECT 1 FROM revision r WHERE r.id=json_extract(a.body,'$.advisory_ref') AND r.observed<=a.at)
             AND EXISTS(SELECT 1 FROM component c JOIN snapshot s ON s.id=c.snapshot
                  WHERE c.snapshot=json_extract(a.body,'$.inventory_ref')
                    AND c.component_key=json_extract(a.body,'$.component_key') AND c.observed<=a.at)
             AND json_array_length(a.body,'$.evidence_refs')>=2
             AND EXISTS(SELECT 1 FROM json_each(a.body,'$.evidence_refs') j WHERE j.value=json_extract(a.body,'$.advisory_ref'))
             AND EXISTS(SELECT 1 FROM json_each(a.body,'$.evidence_refs') j WHERE j.value=json_extract(a.body,'$.inventory_ref'))
             AND NOT EXISTS(SELECT 1 FROM json_each(a.body,'$.evidence_refs') j
                   WHERE j.value<>json_extract(a.body,'$.inventory_ref')
                     AND NOT EXISTS(SELECT 1 FROM revision r WHERE r.id=j.value AND r.observed<=a.at)))
             FROM assessment a WHERE a.at>?1 AND a.at<=?2",
            range, |r|Ok((r.get(0)?,r.get(1)?)))?;
        let (tasks,unknown,missing_version)=db.query_row(
            "SELECT count(*),count(*) FILTER(WHERE json_extract(a.body,'$.applicability')='unknown'),
             count(*) FILTER(WHERE coalesce(json_extract(a.body,'$.installed'),'')='')
             FROM assessment a JOIN
              (SELECT task_id,max(version) version FROM assessment WHERE at<=? GROUP BY task_id) last
             USING(task_id,version)",[range[1]],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        let (closures, missing_duration, median_seconds) = durations(&db, range)?;
        db.commit()?;
        Ok(Metrics {
            start,
            end,
            days,
            covered,
            assessments,
            traceable,
            alerts,
            repeated,
            tasks,
            unknown,
            missing_version,
            closures,
            missing_duration,
            median_seconds,
        })
    }
}

fn repetitions(db: &Connection, range: [i64; 2]) -> Result<(usize, usize)> {
    let mut stmt = db.prepare("SELECT body FROM notification WHERE at>?1 AND at<=?2")?;
    let mut rows = stmt.query(range)?;
    let mut seen = HashSet::new();
    let mut total = 0;
    while let Some(r) = rows.next()? {
        let mut a: Alert = decode(&r.get::<_, String>(0)?)?;
        a.evidence_refs.sort();
        a.evidence_refs.dedup();
        seen.insert((a.task_id, a.channel, a.priority, a.evidence_refs));
        total += 1;
    }
    Ok((total, total - seen.len()))
}

fn durations(db: &Connection, range: [i64; 2]) -> Result<(usize, usize, Option<i64>)> {
    // Read each cycle back to the first open observation, even if it precedes
    // the selected period. A repeated verification is not another closure.
    let mut stmt = db.prepare(
        "WITH ordered AS (
         SELECT task_id,at,version,json_extract(body,'$.state') state,
                json_extract(body,'$.outstanding') pending,
                lag(json_extract(body,'$.outstanding'),1,0) OVER w was_pending,
                lag(json_extract(body,'$.state'),1,'') OVER w prior
         FROM assessment WHERE at<=?2 WINDOW w AS (PARTITION BY task_id ORDER BY version)
        ), cycles AS (
         SELECT at,state,prior,was_pending,
           max(CASE WHEN pending AND NOT was_pending THEN at END)
           OVER (PARTITION BY task_id ORDER BY version ROWS UNBOUNDED PRECEDING) opened
         FROM ordered)
        SELECT CASE WHEN was_pending AND opened<=at THEN (at-opened)/1000000 END
        FROM cycles WHERE state='verified' AND prior<>'verified' AND at>?1",
    )?;
    let mut rows = stmt.query(range)?;
    let mut values = vec![];
    let mut missing = 0;
    while let Some(r) = rows.next()? {
        match r.get::<_, Option<i64>>(0)? {
            Some(s) => values.push(s),
            None => missing += 1,
        }
    }
    values.sort_unstable();
    let n = values.len();
    let median = if n == 0 {
        None
    } else {
        Some((values[(n - 1) / 2] + values[n / 2]) / 2)
    };
    Ok((n + missing, missing, median))
}
