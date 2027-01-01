//! Calendar-based schedules. Boundaries are computed in the workspace timezone,
//! not by adding 24 hours to a UTC instant. Report windows are [start, cutoff).
use crate::*;
use argus_domain::{Article, Kind, Task};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{Datelike, Duration, NaiveDate, TimeZone, Weekday};
use chrono_tz::Tz;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportKind {
    Daily,
    Weekly,
    Monthly,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Period {
    pub kind: ReportKind,
    pub key: String,
    pub stage: String,
    pub zone: String,
    pub locale: String,
    pub start: Time,
    pub cutoff: Time,
    pub due: Time,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Citation {
    pub reference: String,
    pub event_id: String,
    pub title: String,
    pub source: String,
    pub url: Option<String>,
    pub observed_at: Time,
    pub allowed: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Section {
    pub heading: String,
    pub lines: Vec<String>,
    pub refs: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReportBody {
    pub period: Period,
    pub title: String,
    pub sections: Vec<Section>,
    pub sources: Vec<Citation>,
    pub new_events: usize,
    pub changed: usize,
    pub open: usize,
    pub gaps: Vec<String>,
    #[serde(default)]
    pub trends: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Report {
    pub id: String,
    pub revision: usize,
    pub at: Time,
    pub digest: String,
    pub body: ReportBody,
}

pub fn due_period(kind: ReportKind, at: Time, p: &Preferences) -> Result<Period> {
    let zone: Tz = p.timezone.parse().map_err(|_| err("invalid_time"))?;
    let day = at.with_timezone(&zone).date_naive();
    if !(1900..=9900).contains(&day.year()) {
        return Err(err("invalid_time"));
    }
    let stamp = |date: NaiveDate, h, m| local_time(zone, date, h, m);
    period_for(kind, at, p, day, stamp)
}

fn local_time(zone: Tz, date: NaiveDate, h: u32, m: u32) -> Result<Time> {
    let dt = date
        .and_hms_opt(h, m, 0)
        .ok_or_else(|| err("invalid_time"))?;
    // Choose the first occurrence of an ambiguous wall time. On a skipped
    // wall time, shift only to the first valid minute of that date.
    (0..=180)
        .find_map(|i| {
            zone.from_local_datetime(&(dt + Duration::minutes(i)))
                .earliest()
        })
        .map(|t| t.fixed_offset())
        .ok_or_else(|| err("invalid_time"))
}

fn following(kind: ReportKind, after: Time, p: &Preferences) -> Result<Period> {
    let zone: Tz = p.timezone.parse().map_err(|_| err("invalid_time"))?;
    let mut day = after.with_timezone(&zone).date_naive();
    if !(1899..=9900).contains(&day.year()) {
        return Err(err("invalid_time"));
    }
    // Calendar arithmetic covers both short and long days. February and the
    // monthly draft/final pair are handled without approximating month lengths.
    for _ in 0..=31 {
        let candidate = match kind {
            ReportKind::Daily => Some(local_time(zone, day, 8, 0)?),
            ReportKind::Weekly if day.weekday() == Weekday::Fri => {
                Some(local_time(zone, day, 9, 0)?)
            }
            ReportKind::Monthly if day.day() == 1 => Some(local_time(zone, day, 0, 10)?),
            ReportKind::Monthly if (day + Duration::days(1)).day() == 1 => {
                Some(local_time(zone, day, 20, 0)?)
            }
            _ => None,
        };
        if let Some(due) = candidate
            && due > after
        {
            return due_period(kind, due, p);
        }
        day += Duration::days(1);
    }
    Err(err("invalid_time"))
}

fn period_for(
    kind: ReportKind,
    at: Time,
    p: &Preferences,
    day: NaiveDate,
    stamp: impl Fn(NaiveDate, u32, u32) -> Result<Time>,
) -> Result<Period> {
    let (name, key, stage, start, cutoff, due) = match kind {
        ReportKind::Daily => {
            let d = if stamp(day, 8, 0)? > at {
                day - Duration::days(1)
            } else {
                day
            };
            let due = stamp(d, 8, 0)?;
            (
                "daily",
                d.to_string(),
                "final",
                stamp(d - Duration::days(1), 8, 0)?,
                due,
                due,
            )
        }
        ReportKind::Weekly => {
            let mut d = day;
            while d.weekday() != Weekday::Fri || stamp(d, 9, 0)? > at {
                d -= Duration::days(1)
            }
            let due = stamp(d, 9, 0)?;
            (
                "weekly",
                d.to_string(),
                "final",
                stamp(d - Duration::days(7), 9, 0)?,
                due,
                due,
            )
        }
        ReportKind::Monthly => {
            let tomorrow = day + Duration::days(1);
            let first = day.with_day(1).ok_or_else(|| err("invalid_time"))?;
            let end = if tomorrow.day() == 1 && at >= stamp(day, 20, 0)? {
                tomorrow
            } else {
                first
            };
            let last = end - Duration::days(1);
            let start = stamp(last.with_day(1).ok_or_else(|| err("invalid_time"))?, 0, 0)?;
            let key = last.format("%Y-%m").to_string();
            if at < stamp(end, 0, 10)? {
                let due = stamp(last, 20, 0)?;
                ("monthly", key, "draft", start, due, due)
            } else {
                (
                    "monthly",
                    key,
                    "final",
                    start,
                    stamp(end, 0, 0)?,
                    stamp(end, 0, 10)?,
                )
            }
        }
    };
    Ok(Period {
        kind,
        key: format!("{name}/{key}/{}", p.locale),
        stage: stage.into(),
        zone: p.timezone.clone(),
        locale: p.locale.clone(),
        start,
        cutoff,
        due,
    })
}

pub(crate) fn public_copy(a: &Article, db: &Connection) -> Result<bool> {
    if !a.redistributable
        || a.withdrawn
        || private_fragment(&a.title)
        || private_fragment(&a.external_id)
        || private_fragment(&a.source)
        || private_fragment(&a.text)
        || private_fragment(&a.evidence_id)
        || private_fragment(&a.event_id)
        || private_fragment(&a.product)
        || a.url
            .as_deref()
            .is_some_and(|url| source_url(url).is_err() || private_fragment(url))
        || db
            .prepare_cached("SELECT 1 FROM use_control WHERE ref=? AND block_copy")?
            .exists([&a.evidence_id])?
        || withdrawn_now(db, a)?
    {
        return Ok(false);
    }
    let policy: Option<String> = db
        .prepare_cached("SELECT config FROM source WHERE id=?")?
        .query_row([&a.source], |r| r.get(0))
        .optional()?;
    if let Some(policy) = policy
        && !decode::<Source>(&policy)?.redistribute
    {
        return Ok(false);
    }
    Ok(true)
}
fn gaps(db: &Connection, period: &Period) -> Result<Vec<String>> {
    let zone: Tz = period.zone.parse().map_err(|_| err("invalid_time"))?;
    let mut covered = BTreeSet::new();
    let mut q = db.prepare("SELECT at FROM sync_run WHERE result='ok' AND at>=? AND at<?")?;
    for item in q.query_map(
        params![
            period.start.timestamp_micros(),
            period.cutoff.timestamp_micros()
        ],
        |r| r.get::<_, i64>(0),
    )? {
        covered.insert(from_micros(item?)?.with_timezone(&zone).date_naive());
    }
    let mut start = period.start.with_timezone(&zone).date_naive();
    let last = (period.cutoff - Duration::microseconds(1))
        .with_timezone(&zone)
        .date_naive();
    let mut list = vec![];
    while start <= last {
        if !covered.contains(&start) {
            list.push(start.to_string())
        }
        start += Duration::days(1)
    }
    Ok(list)
}
pub fn date_ranges(dates: &[String]) -> String {
    let mut ranges: Vec<(NaiveDate, NaiveDate)> = vec![];
    for date in dates {
        if let Ok(d) = date.parse::<NaiveDate>() {
            if let Some((_, end)) = ranges.last_mut()
                && end.succ_opt() == Some(d)
            {
                *end = d;
                continue;
            }
            ranges.push((d, d));
        }
    }
    ranges
        .into_iter()
        .map(|(a, b)| {
            if a == b {
                a.to_string()
            } else {
                format!("{a} – {b}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn compose(db: &Connection, period: Period, pref: &Preferences) -> Result<ReportBody> {
    let en = period.locale == "en";
    let l = |zh: &str, en_text: &str| {
        if en {
            en_text.to_string()
        } else {
            zh.to_string()
        }
    };
    let title = match period.kind {
        ReportKind::Daily => l("每日安全简报", "Daily security brief"),
        ReportKind::Weekly => l("每周研究推荐", "Weekly research review"),
        ReportKind::Monthly => l("月度安全趋势", "Monthly security trends"),
    };
    let start = period.start.timestamp_micros();
    let end = period.cutoff.timestamp_micros();
    let is_week = period.kind == ReportKind::Weekly;
    let articles: Vec<Article> = rows(
        db,
        "SELECT body FROM revision WHERE observed>=? AND observed<? ORDER BY observed,seq",
        params![start, end],
    )?;
    let mut grouped: BTreeMap<String, Vec<Article>> = BTreeMap::new();
    for mut a in articles {
        if a.kind == Kind::Reprint || a.cites.is_some() || is_week != (a.kind == Kind::Paper) {
            continue;
        }
        if let Some(id) = mapping(
            db,
            &a.evidence_id,
            period.cutoff - Duration::microseconds(1),
        )? {
            a.event_id = id
        }
        grouped.entry(a.event_id.clone()).or_default().push(a);
    }
    let mut new_events = 0;
    let mut changed = 0;
    let mut sources = vec![];
    let mut sections = vec![];
    let mut ranked = vec![];
    let zone: Tz = period.zone.parse().map_err(|_| err("invalid_time"))?;
    let mut by_week = [(0usize, 0usize); 5];
    let week = |a: &Article| ((a.observed_at.with_timezone(&zone).day() - 1) / 7) as usize;
    for (id, list) in &grouped {
        let existing=db.prepare_cached("SELECT 1 FROM revision WHERE event_id=? AND observed<? AND json_extract(body,'$.kind')!='reprint' LIMIT 1")?.exists(params![id,start])?;
        let a = if is_week {
            // Explicit journal links identify editions. Prefer the formal version.
            let a = argus_domain::summarize(&list.iter().collect::<Vec<_>>())
                .and_then(|event| list.iter().find(|a| a.evidence_id == event.current))
                .ok_or_else(|| err("invalid_article"))?;
            let changed = a.modified_at.or(a.published_at);
            if changed.is_some_and(|t| t >= period.cutoff || (t < period.start && !existing)) {
                continue;
            }
            a
        } else {
            list.last().unwrap()
        };
        let choice = recommend(a, pref);
        if is_week && choice.score == 0 {
            continue;
        }
        if !existing {
            new_events += 1;
            by_week[week(&list[0])].0 += 1;
        }
        if existing || list.len() > 1 {
            changed += 1;
            by_week[week(&list[usize::from(!existing)])].1 += 1;
        }
        ranked.push((choice.score, choice, a, existing, list.len()));
    }
    ranked.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.2.observed_at.cmp(&a.2.observed_at))
            .then(a.2.event_id.cmp(&b.2.event_id))
    });
    let total = ranked.len();
    for (score, choice, a, existing, versions) in
        ranked.into_iter().take(if is_week { 12 } else { 200 })
    {
        let allowed = public_copy(a, db)?;
        let message = if a.withdrawn {
            l("已撤回", "Withdrawn")
        } else if existing {
            l("已有事件更新", "Updated event")
        } else {
            l("新事件", "New event")
        };
        let mut lines = vec![format!(
            "{message} · {} · {} {}",
            a.event_id,
            versions,
            l("条来源记录", "source records")
        )];
        if is_week {
            let why = if choice.reasons.is_empty() {
                l("与安全研究相关", "Security research")
            } else {
                choice.reasons.join(", ")
            };
            lines.push(format!("{} · {} ({score})", l("优先理由", "Priority"), why));
            lines.push(format!(
                "{} · {}",
                l("阅读提示", "Reading guide"),
                choice.interpretation
            ));
            lines.push(format!(
                "{} · {}",
                l("工程核对", "Practical check"),
                choice.practice
            ));
            for (key, name) in [
                ("conclusion", l("主要结论", "Conclusion")),
                ("practice", l("工程用途", "Practical value")),
                ("limitations", l("局限", "Limitations")),
            ] {
                let value = a.meta["fields"][key]["text"].as_str().unwrap_or(if en {
                    "Unknown"
                } else {
                    "未知"
                });
                lines.push(format!("{name} · {value}"));
            }
        }
        for r in a.rules.iter().take(10) {
            if let Some(v) = &r.fixed {
                lines.push(format!(
                    "{} {} · {} {v}",
                    r.package,
                    r.platform,
                    l("修复版本", "Fixed in")
                ))
            }
        }
        sections.push(Section {
            heading: a.title.clone(),
            lines,
            refs: vec![a.evidence_id.clone()],
        });
        sources.push(Citation {
            reference: a.evidence_id.clone(),
            event_id: a.event_id.clone(),
            title: a.title.clone(),
            source: a.source.clone(),
            url: a.url.clone(),
            observed_at: a.observed_at,
            allowed,
        });
    }
    let tasks: Vec<Task> = rows(
        db,
        "SELECT body FROM assessment a WHERE at<?1 AND version=(SELECT max(version) FROM assessment b WHERE b.task_id=a.task_id AND b.at<?1)",
        [end],
    )?;
    let open = tasks.iter().filter(|t| t.outstanding).count();
    let gaps = gaps(db, &period)?;
    let mut trends = vec![];
    if period.kind == ReportKind::Monthly {
        let last = (period.cutoff - Duration::microseconds(1))
            .with_timezone(&zone)
            .day();
        for (number, (new, updated)) in by_week.iter().enumerate() {
            let begin = (number * 7 + 1) as u32;
            if begin > last {
                break;
            }
            let end = (begin + 6).min(last);
            let days_missing = gaps
                .iter()
                .filter_map(|s| s.parse::<NaiveDate>().ok())
                .filter(|d| (begin..=end).contains(&d.day()))
                .count();
            trends.push(if en{format!("Days {begin:02}–{end:02} · {new} new · {updated} first updates · {days_missing} missing days")}
                else{format!("{begin:02}–{end:02} 日 · 新增 {new} · 首次变化 {updated} · 缺失 {days_missing} 天")});
        }
    }
    let mut summary = vec![
        format!(
            "{} {} — {} · {} · {}",
            l("统计窗口", "Window"),
            period.start.to_rfc3339(),
            period.cutoff.to_rfc3339(),
            period.zone,
            period.stage
        ),
        format!(
            "{} {new_events} · {} {changed} · {} {open}/{}",
            l("首次观测", "New"),
            l("有更新", "Changed"),
            l("未结任务", "Open tasks"),
            tasks.len()
        ),
        format!(
            "{} {}/{} · {}",
            l("列出", "Showing"),
            sections.len(),
            total,
            l(
                "按事件归并，不累加转载。",
                "Events grouped, reprints excluded."
            )
        ),
    ];
    if total == 0 {
        summary.push(l(
            "本期没有符合条件的数据，不代表没有风险。",
            "No matching data for the period. This does not establish safety.",
        ))
    }
    if !gaps.is_empty() {
        summary.push(format!(
            "{} · {}",
            l(
                "未记录成功同步或导入，数据不足",
                "No successful sync or import recorded"
            ),
            date_ranges(&gaps)
        ))
    }
    summary.extend(trends.clone());
    sections.insert(
        0,
        Section {
            heading: l("本期概览", "Overview"),
            lines: summary,
            refs: vec![],
        },
    );
    Ok(ReportBody {
        period,
        title,
        sections,
        sources,
        new_events,
        changed,
        open,
        trends,
        gaps,
    })
}
fn create_report(db: &Connection, period: Period, pref: &Preferences, now: Time) -> Result<Report> {
    let body = compose(db, period, pref)?;
    persist_report(db, body, now)
}
pub(crate) fn persist_report(db: &Connection, body: ReportBody, now: Time) -> Result<Report> {
    let digest = hash(encode(&body)?);
    let key = &body.period.key;
    if let Some(found) = rows::<Report, _>(
        db,
        "SELECT body FROM report WHERE period_key=? AND digest=?",
        params![key, digest],
    )?
    .pop()
    {
        return Ok(found);
    }
    let revision = db.query_row(
        "SELECT coalesce(max(revision),0)+1 FROM report WHERE period_key=?",
        [key],
        |r| r.get(0),
    )?;
    let id = Uuid::new_v4().to_string();
    let r = Report {
        id,
        revision,
        at: now,
        digest,
        body,
    };
    db.execute(
        "INSERT INTO report VALUES(?,?,?,?,?,?,?)",
        params![
            r.id,
            r.body.period.key,
            revision,
            now.timestamp_micros(),
            r.body.period.cutoff.timestamp_micros(),
            r.digest,
            encode(&r)?
        ],
    )?;
    index_report_graph(db, &r)?;
    audit(db, now, "report", &r.id, "created")?;
    Ok(r)
}
#[derive(Debug, Serialize)]
pub struct ReportEntry {
    pub id: String,
    pub title: String,
    pub key: String,
    pub revision: usize,
    pub stage: String,
}
#[derive(Debug, Serialize)]
pub struct ReportIndex {
    pub items: Vec<ReportEntry>,
    pub next: Option<String>,
}
#[derive(Serialize, Deserialize)]
struct ArchivePosition {
    through: i64,
    cutoff: i64,
    revision: i64,
    id: String,
    binding: String,
}

impl Store {
    /// Seek by immutable issue coordinates, with an append-only high water mark
    /// so an older issue generated during paging cannot shift the next page.
    pub fn report_index(&self, cursor: Option<&str>) -> Result<ReportIndex> {
        let maximum: i64 =
            self.db
                .query_row("SELECT coalesce(max(rowid),0) FROM report", [], |row| {
                    row.get(0)
                })?;
        let binding = digest("report-index", &self.id()?)?;
        let position = if let Some(raw) = cursor {
            if raw.len() > 1024 {
                return Err(err("invalid_cursor"));
            }
            let p: ArchivePosition = serde_json::from_slice(
                &URL_SAFE_NO_PAD
                    .decode(raw)
                    .map_err(|_| err("invalid_cursor"))?,
            )
            .map_err(|_| err("invalid_cursor"))?;
            if p.binding != binding || p.through > maximum || p.through < 1 {
                return Err(err("stale_cursor"));
            }
            p
        } else {
            ArchivePosition {
                through: maximum,
                cutoff: i64::MAX,
                revision: i64::MAX,
                id: String::new(),
                binding,
            }
        };
        let mut stmt = self.db.prepare(
            "SELECT cutoff,id,period_key,revision,json_extract(body,'$.body.title'),json_extract(body,'$.body.period.stage')
             FROM report WHERE rowid<=?1 AND (cutoff,revision,id)<(?2,?3,?4)
             ORDER BY cutoff DESC,revision DESC,id DESC LIMIT 26")?;
        let mut rows = stmt.query(params![
            position.through,
            position.cutoff,
            position.revision,
            position.id
        ])?;
        let (mut items, mut next) = (Vec::new(), None);
        let mut last = position;
        while let Some(row) = rows.next()? {
            if items.len() == 25 {
                next = Some(URL_SAFE_NO_PAD.encode(encode(&last)?));
                break;
            }
            last.cutoff = row.get(0)?;
            last.id = row.get(1)?;
            last.revision = row.get(3)?;
            items.push(ReportEntry {
                id: last.id.clone(),
                key: row.get(2)?,
                revision: row.get(3)?,
                title: row.get(4)?,
                stage: row.get(5)?,
            });
        }
        Ok(ReportIndex { items, next })
    }
    pub fn reports(&self) -> Result<Vec<Report>> {
        rows(
            &self.db,
            "SELECT body FROM report ORDER BY cutoff DESC,revision DESC LIMIT 100",
            [],
        )
    }
    pub fn report(&self, id: &str) -> Result<Report> {
        rows(&self.db, "SELECT body FROM report WHERE id=?", [id])?
            .pop()
            .ok_or_else(|| err("not_found"))
    }
    pub fn generate(
        &mut self,
        request: &str,
        kind: ReportKind,
        at: Time,
        now: Time,
    ) -> Result<Report> {
        if at > now {
            return Err(err("future_view"));
        }
        let pref = self.preferences()?;
        let period = due_period(kind, at, &pref)?;
        once(
            &mut self.db,
            request,
            &digest("report", &period)?,
            now,
            |tx| create_report(tx, period, &pref, now),
        )
    }
    pub fn catch_up(&mut self, now: Time) -> Result<usize> {
        let p = self.preferences()?;
        let created: Option<Time> = setting(&self.db, "created_at")?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut count = 0;
        for (enabled, kind) in [
            (p.daily, ReportKind::Daily),
            (p.weekly, ReportKind::Weekly),
            (p.monthly, ReportKind::Monthly),
        ] {
            if !enabled {
                continue;
            }
            let latest = due_period(kind, now, &p)?;
            let marker = format!("schedule/{kind:?}/{}/{}", p.locale, p.timezone);
            let previous: Option<Time> = setting(&tx, &marker)?;
            let mut through = previous
                .unwrap_or_else(|| created.unwrap_or(latest.due) - Duration::microseconds(1));
            if through >= latest.due {
                continue;
            }
            for _ in 0..32 {
                if through >= latest.due {
                    break;
                }
                let period = following(kind, through, &p)?;
                if period.due <= through || period.due > latest.due {
                    return Err(err("invalid_time"));
                }
                through = period.due;
                let exists=tx.prepare_cached("SELECT 1 FROM report WHERE period_key=? AND json_extract(body,'$.body.period.stage')=?")?.exists(params![period.key,period.stage])?;
                if !exists {
                    create_report(&tx, period, &p, now)?;
                    count += 1;
                }
            }
            // WAL commits the checkpoint together with its reports. Backward
            // clock steps cannot move it, and a manual report is not a barrier.
            put(&tx, &marker, &through)?;
        }
        tx.commit()?;
        Ok(count)
    }
}
