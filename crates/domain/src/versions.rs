use crate::{Component, normalize, package_name};
use pep440_rs::Version as PythonVersion;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::str::FromStr;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub ecosystem: String,
    pub package: String,
    pub platform: String,
    pub arch: String,
    pub distro: String,
    pub branch: String,
    pub same_branch: bool,
    pub introduced: Option<String>,
    pub exclusive_start: bool,
    pub end: Option<String>,
    pub inclusive_end: bool,
    pub fixed: Option<String>,
    pub excluded: Vec<String>,
    pub affected: Vec<String>,
    pub requires: Vec<String>,
    /// Set by source adapters for constraints they cannot safely translate.
    pub unsupported: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Applicability {
    Affected,
    Unaffected,
    Unknown,
    Conflict,
    Withdrawn,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub outcome: Applicability,
    pub fixed: Option<String>,
    pub reason: &'static str,
}
impl Finding {
    pub fn unknown(reason: &'static str) -> Self {
        Self {
            outcome: Applicability::Unknown,
            fixed: None,
            reason,
        }
    }
}

fn semver(s: &str) -> Option<Version> {
    let v = s.trim().strip_prefix('v').unwrap_or(s.trim());
    let n = v.split(['-', '+']).next()?.matches('.').count();
    if n < 2 && v.chars().all(|c| c.is_ascii_digit() || c == '.') {
        Version::parse(&format!("{v}{}", ".0".repeat(2 - n))).ok()
    } else {
        Version::parse(v).ok()
    }
}
fn debian(s: &str) -> Option<debversion::Version> {
    if !s.is_ascii() || s.len() > 512 || s.ends_with('-') {
        return None;
    }
    let parsed = debversion::Version::from_str(s).ok()?;
    if !parsed
        .upstream_version
        .starts_with(|c: char| c.is_ascii_digit())
        || (parsed.epoch.is_none() && parsed.upstream_version.contains(':'))
    {
        return None;
    }
    Some(parsed)
}

/// The deb purl type by itself does not identify the distribution or its fixes.
pub fn comparator_for(c: &Component) -> &str {
    if c.ecosystem.eq_ignore_ascii_case("deb")
        && c.distro.starts_with("debian-")
        && c.distro[7..].parse::<u16>().is_ok()
    {
        "debian"
    } else {
        &c.ecosystem
    }
}
pub(crate) fn comparator_id(c: &Component) -> &'static str {
    match normalize(comparator_for(c)).as_str() {
        "debian" => "debversion-0.5.7",
        "pypi" | "python" => "pep440_rs-0.7.3",
        "" | "generic" | "semver" | "npm" | "cargo" | "crates.io" | "rust" | "go" | "golang" => {
            "semver-1.0.28"
        }
        _ => "unsupported",
    }
}
pub fn compare(ecosystem: &str, a: &str, b: &str) -> Option<Ordering> {
    match normalize(ecosystem).as_str() {
        "debian" => Some(debian(a)?.cmp(&debian(b)?)),
        "pypi" | "python" => Some(
            PythonVersion::from_str(a)
                .ok()?
                .cmp(&PythonVersion::from_str(b).ok()?),
        ),
        "" | "generic" | "semver" | "npm" | "cargo" | "crates.io" | "rust" | "go" | "golang" => {
            Some(semver(a)?.cmp_precedence(&semver(b)?))
        }
        _ => None,
    }
}

impl Rule {
    /// None means that this is a different product or platform, never a positive hit.
    pub fn evaluate(&self, product: &str, c: &Component) -> Option<Finding> {
        use Applicability::*;
        let name = if self.package.is_empty() {
            product
        } else {
            &self.package
        };
        let eco = if self.ecosystem.is_empty() {
            &c.ecosystem
        } else {
            &self.ecosystem
        };
        if package_name(eco, name) != package_name(eco, &c.product) {
            return None;
        }
        let uncertain = |s| Some(Finding::unknown(s));
        let mut missing = false;
        for (needed, actual) in [
            (&self.ecosystem, &c.ecosystem),
            (&self.platform, &c.platform),
            (&self.arch, &c.arch),
            (&self.distro, &c.distro),
            (&self.branch, &c.branch),
        ] {
            if needed.is_empty() || needed == "*" {
                continue;
            }
            if actual.is_empty() || actual == "unknown" {
                missing = true;
                continue;
            }
            if !needed.eq_ignore_ascii_case(actual) {
                return None;
            }
        }
        if missing {
            return uncertain("missing_platform_or_namespace");
        }
        if c.coverage != "complete" {
            return uncertain("incomplete_inventory");
        }
        if self.requires.iter().any(|r| !c.conditions.contains(r)) {
            return uncertain("missing_configuration");
        }
        if self.unsupported || (!c.distro.is_empty() && self.distro.is_empty()) {
            return uncertain("distribution_or_range_unconfirmed");
        }
        let Some(v) = c.version.as_deref().filter(|v| !v.trim().is_empty()) else {
            return Some(Finding {
                fixed: self.fixed.clone(),
                ..Finding::unknown("missing_version")
            });
        };
        let eco = comparator_for(c);
        let cmp = |bound: &str| compare(eco, v, bound);
        let finding = |outcome, reason| {
            Some(Finding {
                outcome,
                reason,
                fixed: self.fixed.clone(),
            })
        };
        if self.same_branch
            && let Some(target) = &self.fixed
        {
            let (Some(a), Some(b)) = (semver(v), semver(target)) else {
                return uncertain("unsupported_version");
            };
            if (a.major, a.minor) != (b.major, b.minor) {
                return uncertain("different_branch");
            }
        }
        if cmp(v).is_none() {
            return uncertain("unsupported_version");
        }
        for ex in &self.excluded {
            match cmp(ex) {
                Some(Ordering::Equal) => return finding(Unaffected, "explicit_exclusion"),
                None => return uncertain("invalid_exclusion"),
                _ => {}
            }
        }
        if !self.affected.is_empty() {
            if self
                .affected
                .iter()
                .any(|e| cmp(e) == Some(Ordering::Equal))
            {
                return finding(Affected, "explicit_inclusion");
            }
            if self.introduced.is_none() && self.end.is_none() && self.fixed.is_none() {
                return uncertain("unlisted_version");
            }
        }
        if self.introduced.is_none() && self.end.is_none() && self.fixed.is_none() {
            return uncertain("missing_range");
        }
        let end = self.end.as_ref().or(self.fixed.as_ref());
        if let (Some(lower), Some(upper)) = (&self.introduced, end)
            && !matches!(compare(eco, lower, upper), Some(Ordering::Less))
            && !(self.inclusive_end
                && !self.exclusive_start
                && compare(eco, lower, upper) == Some(Ordering::Equal))
        {
            return uncertain("invalid_range");
        }
        if let Some(lower) = &self.introduced {
            let Some(order) = cmp(lower) else {
                return uncertain("invalid_range");
            };
            if order.is_lt() || (self.exclusive_start && order.is_eq()) {
                return finding(Unaffected, "below_lower_bound");
            }
        }
        if let Some(upper) = end {
            let Some(order) = cmp(upper) else {
                return uncertain("invalid_range");
            };
            if order.is_gt() || (!self.inclusive_end && order.is_eq()) {
                return finding(Unaffected, "outside_range");
            }
        }
        finding(Affected, "in_range")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn component(v: &str) -> Component {
        serde_json::from_value(json!({"snapshot":"s","product":"Q","asset":"X","platform":"windows","observed_at":"2026-01-01T00:00:00Z","collected_at":"2026-01-01T00:00:00Z","coverage":"complete","version":v,"ecosystem":"npm"})).unwrap()
    }
    #[test]
    fn numeric_semver_and_pep440() {
        assert_eq!(compare("npm", "1.10", "1.9"), Some(Ordering::Greater));
        assert_eq!(
            compare("npm", "1.0.0+one", "1.0.0+two"),
            Some(Ordering::Equal)
        );
        assert_eq!(compare("pypi", "1.0rc1", "1.0"), Some(Ordering::Less));
        assert_eq!(
            compare("pypi", "2!0", "1!9.9.post1"),
            Some(Ordering::Greater)
        );
        assert_eq!(compare("deb", "1.2.0", "1.3.0"), None);
    }
    #[test]
    fn boundaries_and_exclusions() {
        let mut r = Rule {
            introduced: Some("1.2.0".into()),
            fixed: Some("1.3.0".into()),
            ..Default::default()
        };
        for (v, expected) in [
            ("1.1.9", false),
            ("1.2.0-rc.1", false),
            ("1.2.0", true),
            ("1.2.10", true),
            ("1.3.0", false),
            ("1.4.1", false),
        ] {
            assert_eq!(
                r.evaluate("Q", &component(v)).unwrap().outcome == Applicability::Affected,
                expected,
                "{v}"
            );
        }
        r.excluded.push("1.2.5".into());
        assert_eq!(
            r.evaluate("Q", &component("1.2.5")).unwrap().outcome,
            Applicability::Unaffected
        );
        r.inclusive_end = true;
        assert_eq!(
            r.evaluate("Q", &component("1.3.0")).unwrap().outcome,
            Applicability::Affected
        );
        r.platform = "macos".into();
        assert_eq!(r.evaluate("Q", &component("1.2.1")), None);
        r.platform.clear();
        r.ecosystem = "cargo".into();
        assert_eq!(r.evaluate("Q", &component("1.2.1")), None);
        r.ecosystem.clear();
        let mut c = component("1.2.1");
        c.distro = "Debian".into();
        assert_eq!(r.evaluate("Q", &c).unwrap().outcome, Applicability::Unknown);
        c.distro.clear();
        r.requires = vec!["feature_a".into()];
        assert_eq!(r.evaluate("Q", &c).unwrap().outcome, Applicability::Unknown);
    }
}
