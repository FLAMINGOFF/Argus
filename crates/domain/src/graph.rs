//! Typed evidence edges. The caller supplies one complete, time-bounded frame.
use crate::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    Event,
    Revision,
    Vulnerability,
    Component,
    Version,
    Asset,
    Fix,
    Paper,
    Task,
    Report,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub kind: NodeKind,
    pub label: String,
    pub key: String,
}
impl Node {
    pub fn new(kind: NodeKind, key: &str, label: &str) -> Self {
        let tag = match kind {
            NodeKind::Event => "event",
            NodeKind::Revision => "revision",
            NodeKind::Vulnerability => "vulnerability",
            NodeKind::Component => "component",
            NodeKind::Version => "version",
            NodeKind::Asset => "asset",
            NodeKind::Fix => "fix",
            NodeKind::Paper => "paper",
            NodeKind::Task => "task",
            NodeKind::Report => "report",
        };
        Self {
            id: format!("{tag}/{}", stable(&[tag, key])),
            kind,
            label: label.chars().take(300).collect(),
            key: key.into(),
        }
    }
    pub fn event(id: &str) -> Self {
        Self::new(NodeKind::Event, id, id)
    }
    pub fn revision(reference: &str) -> Self {
        Self::new(NodeKind::Revision, reference, reference)
    }
    pub fn package(eco: &str, name: &str) -> Self {
        Self::new(NodeKind::Component, &product_key(eco, name), name)
    }
    pub fn version(c: &Component) -> Self {
        let v = c.version.as_deref().unwrap_or("?");
        Self::new(
            NodeKind::Version,
            &stable(&[
                &c.product_key(),
                v,
                &c.platform,
                &c.branch,
                &c.distro,
                &c.arch,
            ]),
            &format!("{} {} · {}", c.product, v, c.platform),
        )
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    Cites,
    Supersedes,
    Alias,
    Mentions,
    Involves,
    InstalledOn,
    AppliesTo,
    Fixes,
    Supports,
    Contradicts,
    DerivedFrom,
    HasVersion,
    Uses,
    Tracks,
    Concerns,
}
impl Relation {
    pub fn accepts(self, from: NodeKind, to: NodeKind) -> bool {
        use NodeKind::*;
        match self {
            Self::Cites => matches!(from, Revision | Report | Paper) && to == Revision,
            Self::Supersedes => from == Revision && to == Revision,
            Self::Alias | Self::Mentions => from == Event && to == Vulnerability,
            Self::Involves => matches!(from, Revision | Event) && to == Component,
            Self::InstalledOn => from == Version && to == Asset,
            Self::AppliesTo => from == Event && to == Version,
            Self::Fixes => from == Fix && to == Component,
            Self::Supports => matches!(from, Revision | Paper) && to == Event,
            Self::Contradicts => from == Revision && to == Revision,
            Self::DerivedFrom => matches!(from, Task | Fix | Paper) && to == Revision,
            Self::HasVersion => from == Component && to == Version,
            Self::Uses => from == Asset && to == Component,
            Self::Tracks => from == Task && to == Event,
            Self::Concerns => from == Task && to == Asset,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceState {
    Confirmed,
    Supported,
    Conflict,
    Candidate,
    Withdrawn,
    Superseded,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    pub id: String,
    pub from: Node,
    pub to: Node,
    pub relation: Relation,
    pub status: EvidenceState,
    pub reference: String,
    pub observed_at: Time,
    pub valid_from: Option<Time>,
    pub valid_until: Option<Time>,
    pub event_id: String,
    pub input_refs: Vec<String>,
    pub rule_version: Option<String>,
    pub asset: Option<String>,
    pub scope: String,
}
impl Edge {
    pub fn valid_at(&self, at: Time) -> bool {
        self.observed_at <= at
            && self.valid_from.is_none_or(|t| t <= at)
            && self.valid_until.is_none_or(|t| t > at)
            && !matches!(
                self.status,
                EvidenceState::Superseded | EvidenceState::Withdrawn
            )
    }
    pub fn validate(&self) -> bool {
        self.relation.accepts(self.from.kind, self.to.kind)
            && !self.reference.is_empty()
            && (self.rule_version.is_none()
                || (!self.input_refs.is_empty() && self.input_refs.contains(&self.reference)))
            && self.from.id != self.to.id
    }
    pub fn brief(&self) -> bool {
        !matches!(
            (self.status, self.relation),
            (EvidenceState::Candidate | EvidenceState::Superseded, _)
                | (EvidenceState::Supported, Relation::Supports)
                | (
                    _,
                    Relation::DerivedFrom | Relation::HasVersion | Relation::Mentions
                )
        )
    }
}

struct Basis<'a> {
    event: &'a str,
    reference: &'a str,
    observed_at: Time,
    from: Option<Time>,
    until: Option<Time>,
    status: EvidenceState,
    task: Option<&'a Task>,
    component: Option<&'a Component>,
}
impl Basis<'_> {
    fn link(&self, from: &Node, relation: Relation, to: &Node) -> Edge {
        let task = self.task;
        let asset = self
            .component
            .map(|c| c.asset.clone())
            .or_else(|| task.map(|t| t.asset.clone()));
        let scope = self
            .component
            .map(|c| c.scope.clone())
            .or_else(|| task.map(|t| t.scope.clone()))
            .unwrap_or_default();
        let id = stable(&[
            self.event,
            &from.id,
            &to.id,
            &format!("{relation:?}"),
            self.reference,
            &self.component.map(Component::key).unwrap_or_default(),
            asset.as_deref().unwrap_or(""),
            &scope,
            task.map(|t| t.id.as_str()).unwrap_or_default(),
        ]);
        Edge {
            id,
            from: from.clone(),
            to: to.clone(),
            relation,
            status: self.status,
            reference: self.reference.into(),
            event_id: self.event.into(),
            observed_at: self.observed_at,
            valid_from: self.from,
            valid_until: self.until,
            input_refs: task.map(|t| t.evidence_refs.clone()).unwrap_or_default(),
            rule_version: task.map(|t| t.rule_version.clone()),
            asset,
            scope,
        }
    }
}
pub fn inventory_edges(c: &Component) -> Vec<Edge> {
    let a = Node::new(NodeKind::Asset, &c.asset, &c.asset);
    let pkg = Node::package(&c.ecosystem, &c.product);
    let version = Node::version(c);
    let basis = Basis {
        event: "",
        reference: &c.snapshot,
        observed_at: c.observed_at,
        from: Some(c.collected_at),
        until: None,
        status: if c.coverage == "complete" && c.version.is_some() {
            EvidenceState::Confirmed
        } else {
            EvidenceState::Supported
        },
        task: None,
        component: Some(c),
    };
    vec![
        basis.link(&a, Relation::Uses, &pkg),
        basis.link(&pkg, Relation::HasVersion, &version),
        basis.link(&version, Relation::InstalledOn, &a),
    ]
}
pub fn report_edge(id: &str, title: &str, at: Time, reference: &str) -> Edge {
    let basis = Basis {
        event: "",
        reference,
        observed_at: at,
        from: Some(at),
        until: None,
        status: EvidenceState::Confirmed,
        task: None,
        component: None,
    };
    basis.link(
        &Node::new(NodeKind::Report, id, title),
        Relation::Cites,
        &Node::revision(reference),
    )
}

pub fn event_edges(articles: &[Article], components: &[Component], frame: &Frame) -> Vec<Edge> {
    use EvidenceState::*;
    use Relation::*;
    let Some(summary) = frame.events.first() else {
        return vec![];
    };
    let event = Node::event(&summary.id);
    let mut by_doc: BTreeMap<String, Vec<&Article>> = BTreeMap::new();
    let mut edges = vec![];
    let mut children: BTreeSet<&str> = BTreeSet::new();
    for a in articles {
        by_doc.entry(a.document()).or_default().push(a);
        children.insert(&a.evidence_id);
    }
    for chain in by_doc.values_mut() {
        chain.sort_by_key(|a| {
            (
                a.revision,
                a.modified_at.or(a.published_at).unwrap_or(a.observed_at),
                a.observed_at,
            )
        });
        for (idx, a) in chain.iter().enumerate() {
            let next = chain.get(idx + 1);
            let is_copy = a.kind == Kind::Reprint || a.cites.is_some();
            let status = if a.withdrawn || next.is_some_and(|v| v.withdrawn) {
                Withdrawn
            } else if next.is_some() {
                Superseded
            } else if is_copy {
                Supported
            } else {
                Confirmed
            };
            let basis = Basis {
                event: &summary.id,
                reference: &a.evidence_id,
                observed_at: a.observed_at,
                from: a.modified_at.or(a.published_at),
                until: next.and_then(|v| v.modified_at.or(v.published_at)),
                status,
                task: None,
                component: None,
            };
            let mut rev = Node::revision(&a.evidence_id);
            rev.label = format!(
                "{} · {}",
                a.source,
                if a.revision > 0 {
                    format!("v{}", a.revision)
                } else {
                    a.external_id.clone()
                }
            );
            edges.push(basis.link(&rev, Supports, &event));
            if let Some(before) = idx.checked_sub(1).and_then(|n| chain.get(n)) {
                let mut edge = basis.link(&rev, Supersedes, &Node::revision(&before.evidence_id));
                edge.status = Confirmed;
                edge.observed_at = edge.observed_at.max(before.observed_at);
                edges.push(edge);
            }
            if let Some(id) = &a.cites
                && id != &a.evidence_id
            {
                let mut edge = basis.link(&rev, Cites, &Node::revision(id));
                edge.status = if children.contains(id.as_str()) {
                    Confirmed
                } else {
                    Candidate
                };
                edges.push(edge);
            }
            if is_copy {
                continue;
            }
            if a.kind == Kind::Paper {
                let paper = Node::new(NodeKind::Paper, &a.external_id, &a.title);
                edges.push(basis.link(&paper, DerivedFrom, &rev));
                edges.push(basis.link(&paper, Supports, &event));
            }
            for (values, r) in [(&a.aliases, Alias), (&a.related, Mentions)] {
                for value in values {
                    let mut edge =
                        basis.link(&event, r, &Node::new(NodeKind::Vulnerability, value, value));
                    if r == Mentions && edge.status == Confirmed {
                        edge.status = Candidate
                    }
                    edges.push(edge);
                }
            }
            let mut products = BTreeMap::new();
            for rule in &a.rules {
                let name = if rule.package.is_empty() {
                    &a.product
                } else {
                    &rule.package
                };
                if name.is_empty() {
                    continue;
                }
                let pkg = Node::package(&rule.ecosystem, name);
                if let Some(f) = &rule.fixed {
                    let key = stable(&[&pkg.id, &rule.platform, &rule.arch, &rule.branch, f]);
                    let fix = Node::new(
                        NodeKind::Fix,
                        &key,
                        format!("{} {} {}", rule.platform, rule.branch, f).trim(),
                    );
                    edges.push(basis.link(&fix, Fixes, &pkg));
                    edges.push(basis.link(&fix, DerivedFrom, &rev));
                }
                products.insert(pkg.id.clone(), pkg);
            }
            if products.is_empty() && !a.product.is_empty() && a.kind != Kind::Paper {
                let pkg = Node::package("", &a.product);
                products.insert(pkg.id.clone(), pkg);
            }
            for pkg in products.values() {
                edges.push(basis.link(&event, Involves, pkg));
                edges.push(basis.link(&rev, Involves, pkg));
            }
        }
    }
    let inventory = components
        .iter()
        .map(|c| ((c.snapshot.as_str(), c.key()), c))
        .collect::<BTreeMap<_, _>>();
    for task in &frame.tasks {
        let Some(c) = inventory.get(&(task.inventory_ref.as_str(), task.component_key.clone()))
        else {
            continue;
        };
        let status = match task.applicability {
            Applicability::Conflict => Conflict,
            Applicability::Unknown => Candidate,
            Applicability::Withdrawn => Withdrawn,
            _ => Confirmed,
        };
        let basis = Basis {
            event: &task.event_id,
            reference: &task.advisory_ref,
            observed_at: task.updated_at,
            from: Some(task.updated_at),
            until: task.selected_ref.as_ref().and(task.until),
            status,
            task: Some(task),
            component: Some(c),
        };
        let node = Node::new(
            NodeKind::Task,
            &task.id,
            &format!("{} · {}", task.asset, task.product),
        );
        let rev = Node::revision(&task.advisory_ref);
        edges.push(basis.link(&node, Tracks, &event));
        edges.push(basis.link(&node, DerivedFrom, &rev));
        edges.push(basis.link(
            &node,
            Concerns,
            &Node::new(NodeKind::Asset, &task.asset, &task.asset),
        ));
        if task.applicability == Applicability::Affected {
            edges.push(basis.link(&event, AppliesTo, &Node::version(c)));
        } else if task.applicability == Applicability::Conflict {
            for a in articles.iter().filter(|a| {
                a.evidence_id != task.advisory_ref
                    && task.evidence_refs.contains(&a.evidence_id)
                    && !a.withdrawn
                    && a.rules.iter().any(|r| r.evaluate(&a.product, c).is_some())
            }) {
                edges.push(basis.link(&Node::revision(&a.evidence_id), Contradicts, &rev))
            }
        }
    }
    edges.sort_by(|a, b| a.id.cmp(&b.id));
    edges.dedup_by(|a, b| a.id == b.id);
    edges
}
