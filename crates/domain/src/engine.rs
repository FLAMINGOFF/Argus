use crate::*;
use std::collections::{BTreeSet, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    NeedsReview,
    Unaffected,
    Open,
    Reopened,
    InProgress,
    Deferred,
    PendingVerification,
    Verified,
}
impl State {
    pub fn closed(self) -> bool {
        matches!(self, Self::Unaffected | Self::Verified)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Claim,
    Defer,
    Submit,
    Reopen,
    Review,
    Correct,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    pub task_id: String,
    pub expected_version: u64,
    pub request_id: String,
    pub action: Action,
    pub actor: String,
    pub reason: String,
    pub evidence_refs: Vec<String>,
    pub at: Time,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub until: Option<Time>,
    #[serde(default)]
    pub selected_ref: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Policy {
    pub at: Time,
    pub version: String,
    pub cvss: f64,
    pub percentile: f64,
    pub preferred_source: Option<String>,
}
impl Policy {
    pub fn default_at(at: Time) -> Self {
        Self {
            at,
            version: RULE_VERSION.into(),
            cvss: 9.0,
            percentile: 0.95,
            preferred_source: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub event_id: String,
    pub asset: String,
    pub component_key: String,
    pub product: String,
    pub platform: String,
    pub installed: Option<String>,
    pub fixed: Option<String>,
    pub scope: String,
    pub inventory_ref: String,
    pub advisory_ref: String,
    pub evidence_refs: Vec<String>,
    pub state: State,
    pub applicability: Applicability,
    pub priority: String,
    pub critical: bool,
    pub outstanding: bool,
    pub reasons: Vec<String>,
    pub rule_version: String,
    pub comparator: String,
    pub row_version: u64,
    pub since: Time,
    pub updated_at: Time,
    pub owner: String,
    pub until: Option<Time>,
    pub selected_ref: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Alert {
    pub key: String,
    pub task_id: String,
    pub platform: String,
    pub priority: String,
    pub at: Time,
    pub channel: String,
    pub evidence_refs: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub current: String,
    pub revisions: usize,
    pub reprints: usize,
    pub origins: usize,
    pub withdrawn: bool,
    pub latest: Time,
    pub title: String,
    pub product: String,
    pub signals: Signals,
    pub active_refs: Vec<String>,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub events: Vec<Event>,
    pub tasks: Vec<Task>,
    pub alerts: Vec<Alert>,
    pub history: Vec<Task>,
}
pub fn transition(task: &Task, d: &Decision) -> Result<State, &'static str> {
    use State::*;
    if task.id != d.task_id || d.expected_version != task.row_version {
        return Err("version_conflict");
    }
    if d.reason.trim().is_empty()
        || d.reason.len() > 4096
        || d.owner.len() > 512
        || d.owner.chars().any(char::is_control)
        || d.evidence_refs.len() > task.evidence_refs.len()
        || d.actor.trim().is_empty()
        || d.request_id.is_empty()
        || d.evidence_refs.is_empty()
        || !d
            .evidence_refs
            .iter()
            .all(|id| task.evidence_refs.contains(id))
    {
        return Err("invalid_evidence");
    }
    if d.until.is_some_and(|t| t <= d.at) {
        return Err("invalid_deadline");
    }
    match d.action {
        Action::Claim
            if matches!(
                task.state,
                Open | Reopened | Deferred | NeedsReview | InProgress
            ) && !d.owner.trim().is_empty() =>
        {
            Ok(InProgress)
        }
        Action::Defer
            if !task.state.closed() && !d.owner.trim().is_empty() && d.until.is_some() =>
        {
            Ok(Deferred)
        }
        Action::Submit if task.state == InProgress => Ok(PendingVerification),
        Action::Reopen
            if matches!(
                task.state,
                Verified | Unaffected | Deferred | PendingVerification
            ) =>
        {
            Ok(Reopened)
        }
        Action::Review
            if d.selected_ref
                .as_ref()
                .is_some_and(|r| d.evidence_refs.contains(r) && r != &task.inventory_ref)
                && d.until.is_some() =>
        {
            Ok(NeedsReview)
        }
        Action::Correct => Ok(NeedsReview),
        _ => Err("illegal_transition"),
    }
}

fn doc_rank(a: &Article) -> (u32, Time, Time) {
    (
        a.revision,
        a.modified_at.or(a.published_at).unwrap_or(a.observed_at),
        a.observed_at,
    )
}
fn latest_docs<'a>(docs: &[&'a Article]) -> Vec<&'a Article> {
    let mut latest: BTreeMap<(&str, &str), &Article> = BTreeMap::new();
    for a in docs {
        if a.kind == Kind::Reprint || a.cites.is_some() {
            continue;
        }
        let key = (a.source.as_str(), a.external_id.as_str());
        if latest
            .get(&key)
            .is_none_or(|prev| doc_rank(a) >= doc_rank(prev))
        {
            latest.insert(key, *a);
        }
    }
    let mut values: Vec<_> = latest.into_values().collect();
    values.sort_by_key(|a| {
        (
            match a.kind {
                Kind::Advisory => 0,
                Kind::Independent => 1,
                Kind::Paper => 2,
                Kind::Signal => 3,
                Kind::Reprint => 4,
            },
            a.kind == Kind::Paper && a.meta["formal"] != true,
            std::cmp::Reverse(doc_rank(a)),
        )
    });
    values
}
fn signals(active: &[&Article]) -> Signals {
    let mut s = Signals::default();
    for a in active.iter().filter(|a| !a.withdrawn) {
        let n = &a.signals;
        if n.kev == Some(true) || s.kev.is_none() {
            s.kev = n.kev
        }
        if n.exploited == Some(true) || s.exploited.is_none() {
            s.exploited = n.exploited
        }
        if s.severity.is_none() {
            s.severity = n.severity.clone()
        }
        s.cvss = s.cvss.or(n.cvss);
        if s.epss.is_none() && n.epss.is_some() {
            s.epss = n.epss;
            s.percentile = n.percentile;
            s.score_date = n.score_date.clone();
        }
    }
    s
}
pub fn summarize(docs: &[&Article]) -> Option<Event> {
    let active = latest_docs(docs);
    let a = active.first().or_else(|| docs.last())?;
    Some(Event {
        id: a.event_id.clone(),
        current: a.evidence_id.clone(),
        revisions: docs.iter().filter(|d| d.kind == Kind::Advisory).count(),
        reprints: docs
            .iter()
            .filter(|d| d.kind == Kind::Reprint || d.cites.is_some())
            .count(),
        origins: active
            .iter()
            .filter(|a| !a.withdrawn)
            .map(|d| &d.source)
            .collect::<HashSet<_>>()
            .len(),
        withdrawn: a.withdrawn,
        latest: docs.iter().map(|a| a.observed_at).max()?,
        product: a.product.clone(),
        title: a.title.clone(),
        signals: signals(&active),
        active_refs: active.iter().map(|d| d.evidence_id.clone()).collect(),
    })
}
fn per_source(a: &Article, c: &Component) -> Option<Finding> {
    if a.kind == Kind::Signal || a.kind == Kind::Paper {
        return None;
    }
    if a.rules.is_empty() {
        return (normalize(&a.product) == normalize(&c.product))
            .then(|| Finding::unknown("missing_range"));
    }
    let results = a.rules.iter().filter_map(|r| r.evaluate(&a.product, c));
    // Take the union, independent of feed order. When every range excludes
    // this installation, show the latest fix it actually reached. No future
    // lower bound can justify recommending a fix for a different line.
    let order = |f: &Finding| match f.outcome {
        Applicability::Affected => 0,
        Applicability::Unknown if f.reason != "different_branch" => 1,
        Applicability::Unaffected if f.reason == "explicit_exclusion" => 2,
        Applicability::Unaffected if f.reason == "outside_range" => 3,
        Applicability::Unaffected => 4,
        _ => 5,
    };
    let mut targets = BTreeSet::new();
    let mut best = results
        .inspect(|f| {
            if f.reason == "missing_version" {
                targets.insert(f.fixed.clone());
            }
        })
        .min_by(|a, b| {
            order(a)
                .cmp(&order(b))
                .then_with(|| match (&a.fixed, &b.fixed) {
                    (Some(x), Some(y)) => {
                        compare(comparator_for(c), y, x).unwrap_or(std::cmp::Ordering::Equal)
                    }
                    _ => a.fixed.is_some().cmp(&b.fixed.is_some()),
                })
                .then_with(|| a.reason.cmp(b.reason))
        })?;
    if matches!(best.reason, "below_lower_bound" | "explicit_exclusion")
        || (best.reason == "missing_version" && targets.len() > 1)
    {
        best.fixed = None;
    }
    Some(best)
}
fn assess<'a>(
    active: &[&'a Article],
    c: &Component,
    selected: Option<&str>,
    policy: &Policy,
) -> Option<(&'a Article, Finding)> {
    let mut choices: Vec<_> = active
        .iter()
        .filter_map(|a| per_source(a, c).map(|f| (*a, f)))
        .collect();
    if let Some((a, _)) = choices.first()
        && a.withdrawn
    {
        return Some((
            a,
            Finding {
                outcome: Applicability::Withdrawn,
                fixed: None,
                reason: "withdrawn",
            },
        ));
    }
    choices.retain(|(a, _)| !a.withdrawn);
    if let Some(i) = choices
        .iter()
        .position(|(a, _)| Some(a.evidence_id.as_str()) == selected)
    {
        return Some(choices.remove(i));
    }
    if let Some(preference) = &policy.preferred_source {
        choices.sort_by_key(|(a, _)| &a.source != preference);
    }
    choices.sort_by_key(|(_, f)| f.outcome == Applicability::Unknown);
    let (primary, first) = choices.first()?;
    if choices.iter().skip(1).any(|(_, f)| {
        f.outcome != Applicability::Unknown
            && first.outcome != Applicability::Unknown
            && (f.outcome != first.outcome
                || (f.fixed.is_some() && first.fixed.is_some() && f.fixed != first.fixed))
    }) {
        return Some((
            primary,
            Finding {
                outcome: Applicability::Conflict,
                fixed: None,
                reason: "conflicting_sources",
            },
        ));
    }
    if choices.len() > 1 && first.outcome != Applicability::Unknown {
        let participants = choices
            .iter()
            .filter(|(_, f)| f.outcome != Applicability::Unknown)
            .map(|(a, _)| (*a).clone())
            .collect::<Vec<_>>();
        if disputes(&participants).iter().any(|d| {
            d.variants
                .iter()
                .all(|rules| rules.iter().any(|r| r.evaluate(&d.product, c).is_some()))
        }) {
            return Some((
                primary,
                Finding {
                    outcome: Applicability::Conflict,
                    fixed: None,
                    reason: "conflicting_sources",
                },
            ));
        }
    }
    Some((*primary, first.clone()))
}
fn priority(
    f: &Finding,
    c: &Component,
    s: &Signals,
    p: &Policy,
    at: Time,
) -> (String, Vec<String>) {
    let mut reasons = vec![f.reason.into()];
    let exploited = s.kev == Some(true) || s.exploited == Some(true);
    let level = match f.outcome {
        Applicability::Unaffected => "clear",
        Applicability::Affected if exploited => {
            reasons.push(
                if s.kev == Some(true) {
                    "kev"
                } else {
                    "confirmed_exploitation"
                }
                .into(),
            );
            "P0"
        }
        Applicability::Affected => {
            if c.critical {
                reasons.push("critical_asset".into())
            }
            if s.severity
                .as_ref()
                .is_some_and(|v| v.eq_ignore_ascii_case("critical"))
            {
                reasons.push("critical_severity".into())
            }
            if s.cvss.is_some_and(|v| v >= p.cvss) {
                reasons.push("cvss".into())
            }
            let fresh = s
                .score_date
                .as_deref()
                .and_then(|d| d.parse::<chrono::NaiveDate>().ok())
                .is_some_and(|day| (0..=7).contains(&(at.naive_utc().date() - day).num_days()));
            if fresh && s.percentile.is_some_and(|v| v >= p.percentile) {
                reasons.push("epss_percentile".into())
            }
            let urgent = reasons.len() > 1;
            if s.percentile.is_none() {
                reasons.push("epss_missing".into())
            } else if !fresh {
                reasons.push("epss_stale".into())
            }
            if urgent { "P1" } else { "P2" }
        }
        _ if c.critical && exploited => {
            reasons.push("critical_exposure_check".into());
            "review_first"
        }
        _ => "review",
    };
    (level.into(), reasons)
}
pub fn rank(priority: &str) -> u8 {
    match priority {
        "review_first" => 0,
        "P0" => 1,
        "P1" => 2,
        "review" => 3,
        "P2" => 4,
        _ => 5,
    }
}

fn history_for(
    event_id: &str,
    docs: &[&Article],
    inventory: &[&Component],
    decisions: &[Decision],
    policies: &[Policy],
    as_of: Time,
    out: &mut Frame,
) {
    let key = inventory[0].key();
    let id = stable(&[event_id, &key]);
    let actions: Vec<_> = decisions
        .iter()
        .filter(|d| d.task_id == id && d.at <= as_of)
        .collect();
    let mut times: BTreeSet<_> = docs
        .iter()
        .filter(|a| a.kind != Kind::Reprint)
        .map(|a| a.observed_at)
        .chain(inventory.iter().map(|c| c.observed_at))
        .chain(actions.iter().map(|a| a.at))
        .chain(
            actions
                .iter()
                .filter_map(|a| a.until)
                .filter(|d| *d <= as_of),
        )
        .chain(policies.iter().filter(|p| p.at <= as_of).map(|p| p.at))
        .collect();
    for a in docs {
        if let Some(d) = a
            .signals
            .score_date
            .as_deref()
            .and_then(|s| s.parse::<chrono::NaiveDate>().ok())
            .and_then(|d| d.checked_add_days(chrono::Days::new(8)))
            .and_then(|d| d.and_hms_opt(0, 0, 0))
        {
            let expired = d.and_utc().fixed_offset();
            if expired <= as_of {
                times.insert(expired);
            }
        }
    }
    let mut current: Option<Task> = None;
    let mut applied: Option<(&Decision, Vec<String>)> = None;
    let mut ever_open = false;
    let mut last_clear = false;
    for at in times {
        let Some(c) = inventory
            .iter()
            .filter(|c| c.observed_at <= at)
            .max_by_key(|c| (c.collected_at, c.observed_at))
        else {
            continue;
        };
        let visible: Vec<_> = docs
            .iter()
            .copied()
            .filter(|a| a.observed_at <= at)
            .collect();
        let active = latest_docs(&visible);
        if active.is_empty() {
            continue;
        }
        let mut refs: Vec<_> = active.iter().map(|a| a.evidence_id.clone()).collect();
        refs.push(c.snapshot.clone());
        let p = policies
            .iter()
            .filter(|p| p.at <= at)
            .max_by_key(|p| p.at)
            .cloned()
            .unwrap_or_else(|| Policy::default_at(at));
        if applied
            .as_ref()
            .is_some_and(|(d, known)| *known != refs || d.until.is_some_and(|t| t <= at))
        {
            applied = None;
        }
        let prior = current.as_ref();
        let selected = applied.as_ref().and_then(|(d, _)| d.selected_ref.clone());
        let (a, f) = match assess(&active, c, selected.as_deref(), &p) {
            Some(x) => x,
            None if prior.is_some() => (active[0], Finding::unknown("scope_changed")),
            _ => continue,
        };
        let (level, reasons) = priority(&f, c, &signals(&active), &p, at);
        let mut state = match f.outcome {
            Applicability::Affected if last_clear => State::Reopened,
            Applicability::Affected => State::Open,
            Applicability::Unaffected if ever_open => State::Verified,
            Applicability::Unaffected => State::Unaffected,
            _ => State::NeedsReview,
        };
        let mut owner = String::new();
        let mut until = None;
        let mut since = at;
        let mut version = 1;
        if let Some(t) = prior {
            owner = t.owner.clone();
            version = t.row_version + 1;
            if !t.state.closed() {
                since = t.since
            }
            let expired = t.state == State::Deferred && t.until.is_some_and(|v| v <= at);
            let escalated = rank(&level) < rank(&t.priority);
            if t.applicability == f.outcome
                && !expired
                && !escalated
                && (t.evidence_refs == refs
                    || (t.fixed == f.fixed && t.applicability == Applicability::Affected))
                && t.selected_ref == selected
            {
                state = t.state;
                until = t.until;
            } else if t.state == State::Verified && state == State::Verified {
                since = t.since
            }
        }
        let mut next = Task {
            id: id.clone(),
            event_id: event_id.into(),
            asset: c.asset.clone(),
            component_key: key.clone(),
            product: c.product.clone(),
            platform: c.platform.clone(),
            scope: c.scope.clone(),
            installed: c.version.clone(),
            fixed: f.fixed,
            inventory_ref: c.snapshot.clone(),
            advisory_ref: a.evidence_id.clone(),
            evidence_refs: refs.clone(),
            state,
            applicability: f.outcome,
            priority: level,
            critical: c.critical,
            outstanding: !state.closed(),
            reasons,
            rule_version: p.version.clone(),
            comparator: format!("{}:{}", comparator_id(c), RULE_VERSION),
            row_version: version,
            since,
            updated_at: at,
            owner,
            until,
            selected_ref: selected,
        };
        if let Some(t) = prior {
            let mut test = next.clone();
            test.row_version = t.row_version;
            test.updated_at = t.updated_at;
            test.since = t.since;
            if &test == t {
                next = t.clone();
            }
        }
        if prior != Some(&next) {
            let affected = next.applicability == Applicability::Affected;
            let newly_affected = prior.is_none_or(|t| {
                t.applicability != Applicability::Affected && !(t.outstanding && ever_open)
            });
            let escalated = prior
                .is_some_and(|t| rank(&next.priority) < rank(&t.priority) && next.priority == "P0");
            if affected && (newly_affected || escalated) {
                let channel = if next.priority == "P0" || state == State::Reopened {
                    "in_app"
                } else {
                    "digest"
                };
                out.alerts.push(Alert {
                    key: stable(&[
                        &id,
                        &next.advisory_ref,
                        &next.inventory_ref,
                        &next.priority,
                        "personal",
                        channel,
                    ]),
                    task_id: id.clone(),
                    platform: c.platform.clone(),
                    priority: next.priority.clone(),
                    at,
                    channel: channel.into(),
                    evidence_refs: refs.clone(),
                });
            }
            if affected {
                ever_open = true;
                last_clear = false
            }
            if next.applicability == Applicability::Unaffected {
                last_clear = true
            }
            out.history.push(next.clone());
        }
        for d in actions.iter().filter(|d| d.at == at) {
            // A late import can change the reconstructed row count. Previously accepted
            // human work remains attached to its actual evidence, never to a new version.
            if !d.evidence_refs.iter().all(|r| refs.contains(r)) {
                continue;
            }
            let mut replayed = (*d).clone();
            replayed.expected_version = next.row_version;
            let Ok(mut new_state) = transition(&next, &replayed) else {
                continue;
            };
            if d.action == Action::Review {
                let Some((chosen, result)) = assess(&active, c, d.selected_ref.as_deref(), &p)
                else {
                    continue;
                };
                if chosen.withdrawn || d.selected_ref.as_deref() != Some(&chosen.evidence_id) {
                    continue;
                }
                applied = Some((d, refs.clone()));
                next.selected_ref = d.selected_ref.clone();
                next.advisory_ref = chosen.evidence_id.clone();
                next.applicability = result.outcome;
                (next.priority, next.reasons) = priority(&result, c, &signals(&active), &p, at);
                next.fixed = result.fixed;
                new_state = match result.outcome {
                    Applicability::Affected => {
                        ever_open = true;
                        State::Open
                    }
                    Applicability::Unaffected => State::Unaffected,
                    _ => State::NeedsReview,
                };
            } else if d.action == Action::Correct {
                applied = None;
                next.selected_ref = None;
                if let Some((source, result)) = assess(&active, c, None, &p) {
                    next.advisory_ref = source.evidence_id.clone();
                    next.applicability = result.outcome;
                    (next.priority, next.reasons) = priority(&result, c, &signals(&active), &p, at);
                    next.fixed = result.fixed;
                }
            }
            if !d.owner.is_empty() {
                next.owner = d.owner.clone()
            }
            next.state = new_state;
            next.until = d.until;
            next.outstanding = !new_state.closed();
            next.row_version += 1;
            next.updated_at = at;
            out.history.push(next.clone());
        }
        current = Some(next)
    }
    if let Some(t) = current {
        out.tasks.push(t);
    }
}

/// Replays only evidence known by the inclusive cutoff. Group by instant before
/// evaluating anything, so a batch can never emit transient upgrade alerts.
pub fn replay(input: &Batch, decisions: &[Decision], policies: &[Policy], as_of: Time) -> Frame {
    let mut events: BTreeMap<&str, Vec<&Article>> = BTreeMap::new();
    let mut seen = HashSet::new();
    for a in &input.articles {
        if a.observed_at <= as_of && seen.insert(&a.evidence_id) {
            events.entry(&a.event_id).or_default().push(a)
        }
    }
    let mut by_product: HashMap<String, BTreeMap<String, Vec<&Component>>> = HashMap::new();
    for c in input.components.iter().filter(|c| c.observed_at <= as_of) {
        let k = c.key();
        for name in BTreeSet::from([product_key("", &c.product), c.product_key()]) {
            by_product
                .entry(name)
                .or_default()
                .entry(k.clone())
                .or_default()
                .push(c);
        }
    }
    let mut result = Frame::default();
    for (id, mut docs) in events {
        docs.sort_by_key(|a| a.observed_at);
        if let Some(e) = summarize(&docs) {
            result.events.push(e)
        }
        let mut done = HashSet::new();
        for name in docs.iter().flat_map(|a| a.products()) {
            if let Some(groups) = by_product.get(&name) {
                for (key, inventory) in groups {
                    if done.insert(key) {
                        history_for(
                            id,
                            &docs,
                            inventory,
                            decisions,
                            policies,
                            as_of,
                            &mut result,
                        )
                    }
                }
            }
        }
    }
    result.alerts.sort_by_key(|a| a.at);
    result.history.sort_by_key(|t| t.updated_at);
    result.tasks.sort_by(|a, b| {
        (rank(&a.priority), !a.critical, a.since, &a.id).cmp(&(
            rank(&b.priority),
            !b.critical,
            b.since,
            &b.id,
        ))
    });
    result
        .events
        .sort_by(|a, b| b.latest.cmp(&a.latest).then_with(|| a.id.cmp(&b.id)));
    result
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dispute {
    pub product: String,
    pub platform: String,
    pub scope: String,
    pub refs: Vec<String>,
    pub variants: Vec<Vec<Rule>>,
}
/// Compare sets per source. Two disjoint maintenance branches are separate
/// claims; neither a missing range nor an exact copy constitutes a dispute.
pub fn disputes(articles: &[Article]) -> Vec<Dispute> {
    let all = articles.iter().collect::<Vec<_>>();
    type Group<'a> = BTreeMap<String, BTreeMap<&'a str, Vec<Rule>>>;
    let mut groups: Group<'_> = BTreeMap::new();
    for a in latest_docs(&all).into_iter().filter(|a| !a.withdrawn) {
        for r in &a.rules {
            if r.unsupported
                || (r.introduced.is_none()
                    && r.fixed.is_none()
                    && r.end.is_none()
                    && r.affected.is_empty())
            {
                continue;
            }
            let mut normalized = r.clone();
            if normalized.package.is_empty() {
                normalized.package = a.product.clone()
            }
            normalized.package = package_name(&r.ecosystem, &normalized.package);
            normalized.platform = normalize(&r.platform);
            normalized.requires.sort();
            normalized.excluded.sort();
            normalized.affected.sort();
            let scope = stable(&[
                &normalized.package,
                &r.ecosystem,
                &normalized.platform,
                &r.branch,
                &r.arch,
                &r.distro,
                &normalized.requires.join("|"),
            ]);
            groups
                .entry(scope)
                .or_default()
                .entry(&a.evidence_id)
                .or_default()
                .push(normalized);
        }
    }
    let mut result = vec![];
    for (scope, mut map) in groups {
        if map.len() < 2 {
            continue;
        }
        for v in map.values_mut() {
            v.sort_by_cached_key(|r| serde_json::to_string(r).unwrap_or_default());
            v.dedup();
        }
        let variants = map.values().cloned().collect::<Vec<_>>();
        if variants.windows(2).all(|v| v[0] == v[1]) {
            continue;
        }
        let sample = &variants[0][0];
        result.push(Dispute {
            product: sample.package.clone(),
            platform: sample.platform.clone(),
            scope,
            refs: map.keys().map(|s| s.to_string()).collect(),
            variants,
        });
    }
    result
}
