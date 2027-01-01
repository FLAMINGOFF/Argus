//! Deterministic evidence projection. No I/O, clock, model or database access.
mod engine;
mod graph;
pub use graph::*;
mod versions;
use chrono::{DateTime, FixedOffset};
pub use engine::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
pub use versions::*;

pub type Time = DateTime<FixedOffset>;
pub const RULE_VERSION: &str = "argus-1";
pub fn hash(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data.as_ref()))
}
pub fn stable(values: &[&str]) -> String {
    hash(serde_json::to_vec(values).expect("string tuple"))[..32].to_owned()
}
pub fn normalize(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
pub fn package_name(eco: &str, name: &str) -> String {
    let name = normalize(name);
    if eco.eq_ignore_ascii_case("pypi") {
        name.split(['.', '-', '_'])
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-")
    } else {
        name
    }
}
pub fn product_key(eco: &str, name: &str) -> String {
    format!("{}/{}", normalize(eco), package_name(eco, name))
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Advisory,
    Reprint,
    Independent,
    Signal,
    Paper,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Signals {
    pub kev: Option<bool>,
    pub exploited: Option<bool>,
    pub severity: Option<String>,
    pub cvss: Option<f64>,
    pub epss: Option<f64>,
    pub percentile: Option<f64>,
    pub score_date: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Article {
    pub evidence_id: String,
    pub event_id: String,
    pub source: String,
    pub external_id: String,
    pub kind: Kind,
    pub product: String,
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub url: Option<String>,
    pub observed_at: Time,
    #[serde(default)]
    pub published_at: Option<Time>,
    #[serde(default)]
    pub modified_at: Option<Time>,
    #[serde(default)]
    pub revision: u32,
    #[serde(default)]
    pub cites: Option<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub related: Vec<String>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub signals: Signals,
    #[serde(default)]
    pub withdrawn: bool,
    #[serde(default)]
    pub public: bool,
    #[serde(default)]
    pub redistributable: bool,
    #[serde(default)]
    pub meta: Value,
}
impl Article {
    pub fn document(&self) -> String {
        stable(&[&self.source, &self.external_id])
    }
    pub fn content_hash(&self) -> String {
        let mut value = serde_json::to_value(self).expect("article");
        let obj = value.as_object_mut().unwrap();
        for key in [
            "observed_at",
            "revision",
            "evidence_id",
            "modified_at",
            "published_at",
            "public",
            "redistributable",
        ] {
            obj.remove(key);
        }
        for key in ["text", "title"] {
            obj.insert(
                key.into(),
                Value::String(
                    obj[key]
                        .as_str()
                        .unwrap()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" "),
                ),
            );
        }
        hash(value.to_string())
    }
    pub fn products(&self) -> Vec<String> {
        let mut names = vec![product_key("", &self.product)];
        for r in &self.rules {
            let p = if r.package.is_empty() {
                &self.product
            } else {
                &r.package
            };
            names.push(product_key(&r.ecosystem, p));
            names.push(product_key("", p));
        }
        names.sort();
        names.dedup();
        names
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
    pub snapshot: String,
    pub asset: String,
    pub product: String,
    pub platform: String,
    pub version: Option<String>,
    pub observed_at: Time,
    pub collected_at: Time,
    pub coverage: String,
    #[serde(default)]
    pub ecosystem: String,
    #[serde(default)]
    pub purl: Option<String>,
    #[serde(default)]
    pub arch: String,
    #[serde(default)]
    pub distro: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub dependency: String,
    #[serde(default)]
    pub path: Vec<String>,
    #[serde(default)]
    pub original_ref: String,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub critical: bool,
    #[serde(default)]
    pub conditions: Vec<String>,
}
impl Component {
    pub fn product_key(&self) -> String {
        product_key(&self.ecosystem, &self.product)
    }
    pub fn key(&self) -> String {
        stable(&[
            &self.asset,
            &self.product_key(),
            &self.platform,
            &self.arch,
            &self.distro,
            &self.scope,
            &self.branch,
            &self.path.join(">"),
        ])
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Batch {
    pub articles: Vec<Article>,
    pub components: Vec<Component>,
}

#[derive(Deserialize)]
struct Stream {
    advisory_id: String,
    product: String,
    events: Vec<Value>,
}
#[derive(Deserialize)]
struct Row {
    kind: String,
    evidence_id: String,
    observed_at: Time,
    published_at: Option<Time>,
    url: Option<String>,
    #[serde(default)]
    text: String,
    #[serde(default)]
    revision: u32,
    cites: Option<String>,
    #[serde(default)]
    fixed: BTreeMap<String, String>,
    #[serde(default)]
    versions: BTreeMap<String, Option<String>>,
    collected_at: Option<Time>,
    source: Option<String>,
    title: Option<String>,
    #[serde(default)]
    signals: Signals,
    #[serde(default)]
    withdrawn: bool,
    #[serde(default)]
    rules: Vec<Rule>,
}
/// Offline evidence streams have a deliberately small input vocabulary.
pub fn parse_stream(v: &Value) -> Result<Batch, &'static str> {
    let stream: Stream = serde_json::from_value(v.clone()).map_err(|_| "invalid_stream")?;
    if stream.advisory_id.trim().is_empty() || stream.product.trim().is_empty() {
        return Err("missing_identity");
    }
    let mut seen = HashMap::new();
    let mut out = Batch::default();
    for value in stream.events {
        let row: Row = serde_json::from_value(value.clone()).map_err(|_| "invalid_event")?;
        if let Some(existing) = seen.insert(row.evidence_id.clone(), value.clone()) {
            if existing != value {
                return Err("id_conflict");
            }
            continue;
        }
        if row.kind == "inventory" {
            if row.versions.is_empty() {
                return Err("empty_snapshot");
            }
            for (platform, version) in row.versions {
                out.components.push(Component {
                    snapshot: row.evidence_id.clone(),
                    asset: platform.clone(),
                    product: stream.product.clone(),
                    platform,
                    version,
                    observed_at: row.observed_at,
                    collected_at: row.collected_at.unwrap_or(row.observed_at),
                    coverage: "complete".into(),
                    ecosystem: String::new(),
                    purl: None,
                    arch: String::new(),
                    distro: String::new(),
                    branch: String::new(),
                    scope: "deployed".into(),
                    dependency: "direct".into(),
                    path: vec![],
                    original_ref: row.evidence_id.clone(),
                    license: None,
                    dependencies: vec![],
                    critical: false,
                    conditions: vec![],
                });
            }
        } else {
            let kind: Kind =
                serde_json::from_value(Value::String(row.kind)).map_err(|_| "invalid_kind")?;
            let mut rules = row.rules;
            for (platform, fixed) in row.fixed {
                rules.push(Rule {
                    platform,
                    fixed: Some(fixed),
                    same_branch: true,
                    ..Rule::default()
                });
            }
            let source = row.source.unwrap_or_else(|| match kind {
                Kind::Advisory => "vendor".into(),
                _ => row.url.clone().unwrap_or_else(|| row.evidence_id.clone()),
            });
            out.articles.push(Article {
                evidence_id: row.evidence_id,
                event_id: stream.advisory_id.clone(),
                source,
                external_id: stream.advisory_id.clone(),
                kind,
                product: stream.product.clone(),
                title: row
                    .title
                    .unwrap_or_else(|| format!("{} · {}", stream.product, stream.advisory_id)),
                text: row.text,
                url: row.url,
                observed_at: row.observed_at,
                published_at: row.published_at,
                modified_at: None,
                revision: row.revision,
                cites: row.cites,
                aliases: vec![],
                related: vec![],
                rules,
                signals: row.signals,
                withdrawn: row.withdrawn,
                public: false,
                redistributable: false,
                meta: Value::Null,
            });
        }
    }
    Ok(out)
}
