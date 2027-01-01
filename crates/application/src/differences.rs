//! Compare two observed frames, keeping original clocks and immutable evidence.
use crate::*;
use argus_domain::{Article, Event, Task};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interval {
    pub event_id: String,
    pub from: Time,
    pub to: Time,
    #[serde(default)]
    pub current_rules: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FieldChange {
    pub field: String,
    pub before: Value,
    pub after: Value,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskChange {
    pub before: Option<Task>,
    pub after: Option<Task>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Difference {
    pub from: Time,
    pub to: Time,
    pub before: Option<Event>,
    pub after: Option<Event>,
    pub added: Vec<String>,
    pub withdrawn: Vec<String>,
    pub moved: Vec<String>,
    pub changes: Vec<FieldChange>,
    pub tasks: Vec<TaskChange>,
    pub reference_only: usize,
    pub sources: Vec<Citation>,
}
fn current(d: &Detail) -> Value {
    let active = d.frame.events.first();
    let primary = active.and_then(|e| d.articles.iter().find(|a| a.evidence_id == e.current));
    let terms = d
        .articles
        .iter()
        .filter(|a| {
            active.is_some_and(|v| v.active_refs.contains(&a.evidence_id))
                && !a.withdrawn
                && !a.rules.is_empty()
        })
        .map(|a| (format!("{} · {}", a.source, a.external_id), &a.rules))
        .collect::<BTreeMap<_, _>>();
    json!({"current":primary.map(|a|&a.evidence_id),"product":primary.map(|a|&a.product),"rules":terms,
        "signals":active.map(|v|&v.signals),"withdrawn":active.map(|v|v.withdrawn),"lineages":active.map(|v|v.origins),
        "reprints":active.map(|v|v.reprints),"policy":d.policies.last().map(|p|&p.version).map_or(argus_domain::RULE_VERSION,String::as_str)})
}
fn difference(db: &Connection, span: &Interval, now: Time) -> Result<Difference> {
    if span.to > now {
        return Err(err("future_view"));
    }
    if span.from > span.to || !valid_id(&span.event_id) {
        return Err(err("invalid_time"));
    }
    let left = detail_at(db, &span.event_id, span.from, true, span.current_rules)?;
    let right = detail_at(db, &span.event_id, span.to, true, span.current_rules)?;
    if left.articles.is_empty() && right.articles.is_empty() {
        return Err(err("not_found"));
    }
    let refs = |d: &Detail| {
        d.articles
            .iter()
            .map(|a| a.evidence_id.clone())
            .collect::<BTreeSet<_>>()
    };
    let (a, b) = (refs(&left), refs(&right));
    let added: Vec<_> = b.difference(&a).cloned().collect();
    let moved = a.difference(&b).cloned().collect();
    let withdrawn = right
        .articles
        .iter()
        .filter(|s| s.withdrawn && !a.contains(&s.evidence_id))
        .map(|s| s.evidence_id.clone())
        .collect();
    let (old, new) = (current(&left), current(&right));
    let changes = old
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| old[k] != new[k])
        .map(|k| FieldChange {
            field: k.to_owned(),
            before: old[k].clone(),
            after: new[k].clone(),
        })
        .collect();
    let mut tasks: BTreeMap<String, TaskChange> = BTreeMap::new();
    for t in left.frame.tasks {
        tasks.insert(
            t.id.clone(),
            TaskChange {
                before: Some(t),
                after: None,
            },
        );
    }
    for t in right.frame.tasks {
        tasks
            .entry(t.id.clone())
            .or_insert(TaskChange {
                before: None,
                after: None,
            })
            .after = Some(t.clone());
    }
    let (references, tasks): (Vec<_>, Vec<_>) = tasks
        .into_values()
        .filter(|v| v.before != v.after)
        .partition(|v| match (&v.before, &v.after) {
            (Some(a), Some(b)) => {
                a.state == b.state
                    && a.priority == b.priority
                    && a.owner == b.owner
                    && a.until == b.until
                    && a.applicability == b.applicability
                    && a.reasons == b.reasons
                    && a.critical == b.critical
                    && a.installed == b.installed
                    && a.fixed == b.fixed
                    && a.selected_ref == b.selected_ref
                    && a.rule_version == b.rule_version
            }
            _ => false,
        });
    let mut visited = BTreeSet::new();
    let mut sources = vec![];
    for s in left.articles.iter().chain(&right.articles) {
        if visited.insert(&s.evidence_id) {
            sources.push(citation(db, s)?)
        }
    }
    Ok(Difference {
        from: span.from,
        to: span.to,
        before: left.frame.events.into_iter().next(),
        after: right.frame.events.into_iter().next(),
        added,
        withdrawn,
        moved,
        changes,
        tasks,
        reference_only: references.len(),
        sources,
    })
}
fn citation(db: &Connection, a: &Article) -> Result<Citation> {
    Ok(Citation {
        reference: a.evidence_id.clone(),
        event_id: a.event_id.clone(),
        title: a.title.clone(),
        source: a.source.clone(),
        url: a.url.clone(),
        observed_at: a.observed_at,
        allowed: public_copy(a, db)?,
    })
}
impl Store {
    pub fn compare(&self, span: &Interval, now: Time) -> Result<Difference> {
        difference(&self.db, span, now)
    }
    pub fn add_difference(
        &mut self,
        rid: &str,
        report_id: &str,
        span: &Interval,
        now: Time,
    ) -> Result<Report> {
        once(
            &mut self.db,
            rid,
            &digest("annotate", &(report_id, span))?,
            now,
            |tx| {
                let mut report =
                    rows::<Report, _>(tx, "SELECT body FROM report WHERE id=?", [report_id])?
                        .pop()
                        .ok_or_else(|| err("not_found"))?;
                let d = difference(tx, span, now)?;
                let b = &mut report.body;
                let zh = b.period.locale.starts_with("zh");
                let heading = if zh {
                    "附录 · 时点对比"
                } else {
                    "Appendix · Frame comparison"
                };
                let mut lines = vec![format!(
                    "{} → {}",
                    span.from.to_rfc3339(),
                    span.to.to_rfc3339()
                )];
                let fields = d
                    .changes
                    .iter()
                    .map(|s| {
                        if !zh {
                            return s.field.as_str();
                        }
                        match s.field.as_str() {
                            "current" => "当前修订",
                            "product" => "产品",
                            "lineages" => "独立来源",
                            "rules" => "影响条件",
                            "withdrawn" => "撤回状态",
                            "signals" => "风险信号",
                            "reprints" => "转载",
                            "policy" => "策略",
                            _ => "其他",
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" · ");
                if zh {
                    lines.push(format!(
                        "新增 {} 份资料，撤回 {} 份，移出 {} 份，{} 项任务发生变化。",
                        d.added.len(),
                        d.withdrawn.len(),
                        d.moved.len(),
                        d.tasks.len()
                    ));
                    lines.push(
                        if span.current_rules {
                            "按现行策略重算"
                        } else {
                            "按当时策略回放"
                        }
                        .into(),
                    );
                } else {
                    lines.push(format!(
                        "{} added, {} withdrawn, {} moved, {} task changes.",
                        d.added.len(),
                        d.withdrawn.len(),
                        d.moved.len(),
                        d.tasks.len()
                    ));
                    lines.push(
                        if span.current_rules {
                            "Current policy"
                        } else {
                            "Historical policy"
                        }
                        .into(),
                    );
                }
                if d.reference_only > 0 {
                    lines.push(if zh {
                        format!("另有 {} 项仅更新证据引用。", d.reference_only)
                    } else {
                        format!(
                            "{} additional changes to evidence references only.",
                            d.reference_only
                        )
                    });
                }
                if !fields.is_empty() {
                    lines.push(fields)
                }
                let mut refs = vec![];
                for c in d.sources {
                    refs.push(c.reference.clone());
                    if !b.sources.iter().any(|x| x.reference == c.reference) {
                        b.sources.push(c);
                    }
                }
                let s = Section {
                    heading: heading.into(),
                    lines,
                    refs,
                };
                if !b.sections.contains(&s) {
                    b.sections.push(s);
                }
                persist_report(tx, report.body, now)
            },
        )
    }
}
