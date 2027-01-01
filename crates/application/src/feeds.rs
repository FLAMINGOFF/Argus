//! Format adapters for public source documents. They never execute markup,
//! follow links, inspect the device, or fetch a dependency list.
use crate::*;
use argus_domain::*;
use chrono::{DateTime, NaiveDate};
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;
use url::Url;
pub const MAX_DOWNLOAD: usize = 32 * 1024 * 1024;
pub const MAX_ROWS: usize = 100_000;
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Parsed {
    pub batch: Batch,
    pub issues: Vec<Issue>,
}
pub(crate) fn time(s: &str) -> Option<Time> {
    if s.is_empty() {
        return None;
    }
    DateTime::parse_from_rfc3339(s)
        .ok()
        .or_else(|| DateTime::parse_from_rfc2822(s).ok())
        .or_else(|| {
            NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(0, 0, 0))
                .map(|d| d.and_utc().fixed_offset())
        })
        .or_else(|| DateTime::parse_from_rfc3339(&format!("{s}Z")).ok())
}
fn get<'a>(v: &'a Value, key: &str) -> &'a str {
    v.pointer(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
}
fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}
fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| n.is_finite())
}
fn cve(s: &str) -> bool {
    static CVE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("^CVE-[0-9]{4}-[0-9]{4,19}$").unwrap());
    CVE.is_match(s)
}
fn nz(x: &str, default: &str) -> String {
    if x.is_empty() {
        default.into()
    } else {
        x.into()
    }
}
pub(crate) fn clean_url(raw: &str) -> Option<String> {
    if raw.len() > 4096 {
        return None;
    }
    let mut link = Url::parse(raw).ok()?;
    if link.scheme() != "https"
        || !link.username().is_empty()
        || link.password().is_some()
        || link.host_str().is_none()
    {
        return None;
    }
    link.set_fragment(None);
    let params: Vec<_> = link
        .query_pairs()
        .filter(|(k, _)| !k.starts_with("utm_") && k != "fbclid")
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    link.set_query(None);
    if !params.is_empty() {
        link.query_pairs_mut().extend_pairs(params);
    }
    Some(link.to_string())
}
pub(crate) fn article(source: &str, external: &str, at: Time) -> Article {
    Article {
        evidence_id: String::new(),
        event_id: external.into(),
        source: source.into(),
        external_id: external.into(),
        kind: Kind::Advisory,
        product: String::new(),
        title: external.into(),
        text: String::new(),
        url: None,
        observed_at: at,
        published_at: None,
        modified_at: None,
        revision: 0,
        cites: None,
        aliases: vec![],
        related: vec![],
        rules: vec![],
        signals: Signals::default(),
        withdrawn: false,
        public: false,
        redistributable: false,
        meta: Value::Null,
    }
}
pub(crate) fn finish(mut a: Article) -> Result<Article> {
    if !valid_id(&a.event_id) || !valid_id(&a.external_id) || a.title.trim().is_empty() {
        return Err(err("missing_identity"));
    }
    if a.text.len() > 1_048_576
        || a.title.len() > 8192
        || a.rules.len() > 10_000
        || a.product.len() > 1024
    {
        return Err(err("oversize_item"));
    }
    if a.text.contains('\0') || a.title.contains('\0') {
        return Err(err("invalid_text"));
    }
    if let Some(link) = &a.url {
        a.url = Some(clean_url(link).ok_or_else(|| err("invalid_url"))?);
    }
    if a.evidence_id.is_empty() {
        a.evidence_id = stable(&[&a.document(), &a.content_hash()]);
    }
    Ok(a)
}
fn first_description(v: &Value) -> String {
    let Some(values) = v.as_array() else {
        return String::new();
    };
    values
        .iter()
        .find(|s| get(s, "/lang") == "en")
        .or(values.first())
        .map(|s| get(s, "/value").into())
        .unwrap_or_default()
}
pub fn ecosystem(name: &str) -> String {
    match normalize(name).as_str() {
        "rust" | "crates.io" => "cargo".into(),
        "pip" | "python" => "pypi".into(),
        "golang" => "go".into(),
        "debian" => "deb".into(),
        other => other.into(),
    }
}
pub(crate) fn distribution(s: &str) -> String {
    let name = normalize(s);
    match name.as_str() {
        "buster" => "debian-10".into(),
        "bullseye" => "debian-11".into(),
        "bookworm" => "debian-12".into(),
        "trixie" => "debian-13".into(),
        _ => name
            .strip_prefix("debian:")
            .or_else(|| name.strip_prefix("debian "))
            .and_then(|n| n.parse::<u16>().ok())
            .map_or(name, |release| format!("debian-{release}")),
    }
}
fn ghsa_ranges(v: &Value) -> Vec<Rule> {
    let fixed = get(v, "/first_patched_version").trim();
    let fixed = if fixed.is_empty() {
        get(v, "/first_patched_version/identifier")
    } else {
        fixed
    };
    let range = get(v, "/vulnerable_version_range");
    range
        .split("||")
        .map(|part| {
            let mut r = Rule {
                ecosystem: ecosystem(get(v, "/package/ecosystem")),
                package: get(v, "/package/name").into(),
                fixed: (!fixed.is_empty()).then(|| fixed.to_string()),
                ..Rule::default()
            };
            for clause in part.split(',').map(str::trim) {
                let target = clause.trim_start_matches(['=', '>', '<', '!']).trim();
                if target.is_empty() || target.contains(' ') {
                    r.unsupported = true;
                    continue;
                }
                match &clause[..clause.len() - target.len()].trim() {
                    &">=" | &">" => {
                        r.introduced = Some(target.into());
                        r.exclusive_start = !clause.starts_with(">=");
                    }
                    &"<" | &"<=" => {
                        r.end = Some(target.into());
                        r.inclusive_end = clause.starts_with("<=");
                    }
                    &"=" | &"==" if !part.contains(',') => {
                        r.introduced = Some(target.into());
                        r.end = Some(target.into());
                        r.inclusive_end = true;
                    }
                    &"!=" => r.excluded.push(target.into()),
                    _ => r.unsupported = true,
                }
            }
            r
        })
        .collect()
}
fn osv_ranges(v: &Value) -> Vec<Rule> {
    let source = get(v, "/package/ecosystem");
    let distro = distribution(source);
    let deb = distro
        .strip_prefix("debian-")
        .is_some_and(|r| r.parse::<u16>().is_ok());
    let template = Rule {
        package: get(v, "/package/name").into(),
        ecosystem: if deb { "deb".into() } else { ecosystem(source) },
        distro: if deb { distro } else { String::new() },
        ..Rule::default()
    };
    let mut rules = vec![];
    for range in v["ranges"].as_array().into_iter().flatten() {
        let mut base = template.clone();
        base.unsupported = !matches!(get(range, "/type"), "SEMVER" | "ECOSYSTEM");
        let mut start = None;
        for event in range["events"].as_array().into_iter().flatten() {
            if let Some(v) = event["introduced"].as_str() {
                start = Some(v.to_owned());
                continue;
            }
            let mut r = base.clone();
            r.introduced = start.take();
            if let Some(v) = event["fixed"].as_str() {
                r.fixed = Some(v.into())
            } else if let Some(v) = event["last_affected"].as_str() {
                r.end = Some(v.into());
                r.inclusive_end = true
            } else if let Some(v) = event["limit"].as_str() {
                r.end = Some(v.into())
            } else {
                r.unsupported = true
            }
            rules.push(r);
        }
        if start.is_some() {
            base.introduced = start;
            rules.push(base)
        }
    }
    if rules.is_empty() {
        rules.push(Rule {
            affected: strings(&v["versions"]),
            ..template
        });
    }
    rules
}
fn aliases(a: &mut Article, mut ids: Vec<String>) {
    ids.retain(|id| !id.is_empty() && id != &a.external_id);
    ids.sort();
    ids.dedup();
    let cves = ids.iter().filter(|id| cve(id)).collect::<Vec<_>>();
    if cves.len() > 1 {
        a.related = ids;
        return;
    }
    if let Some(primary) = cves.first() {
        a.event_id = (*primary).clone();
        ids.push(a.external_id.clone());
        ids.retain(|s| s != &a.event_id);
    }
    a.aliases = ids;
}
fn adapt(format: &str, v: &Value, at: Time) -> Result<Article> {
    let a = match format {
        "kev" => {
            let id = get(v, "/cveID");
            if !cve(id) {
                return Err(err("invalid_cve"));
            }
            let mut a = article(format, id, at);
            a.kind = Kind::Signal;
            a.product = get(v, "/product").into();
            a.title = get(v, "/vulnerabilityName").into();
            if a.product.is_empty() {
                return Err(err("missing_product"));
            }
            a.published_at = Some(time(get(v, "/dateAdded")).ok_or_else(|| err("missing_date"))?);
            a.text = get(v, "/shortDescription").into();
            a.signals.kev = Some(true);
            a.url = Some(format!(
                "https://www.cisa.gov/known-exploited-vulnerabilities-catalog?search_api_fulltext={id}"
            ));
            a.meta = json!({"vendor":v["vendorProject"],"required_action":v["requiredAction"],"due":v["dueDate"]});
            a
        }
        "epss" => {
            let id = get(v, "/cve");
            if !cve(id) {
                return Err(err("invalid_cve"));
            }
            let mut a = article(format, id, at);
            a.kind = Kind::Signal;
            a.title = format!("{id} · EPSS");
            let date = get(v, "/date");
            a.published_at = Some(time(date).ok_or_else(|| err("missing_date"))?);
            a.signals.score_date = Some(date.into());
            for (key, out) in [
                ("epss", &mut a.signals.epss),
                ("percentile", &mut a.signals.percentile),
            ] {
                *out = Some(
                    number(&v[key])
                        .filter(|n| (0.0..=1.0).contains(n))
                        .ok_or_else(|| err("invalid_score"))?,
                );
            }
            a.url = Some(format!("https://api.first.org/data/v1/epss?cve={id}"));
            a
        }
        "ghsa" | "osv" => {
            let id = get(v, if format == "ghsa" { "/ghsa_id" } else { "/id" });
            let mut a = article(format, id, at);
            let mut ids = strings(&v["aliases"]);
            ids.push(get(v, "/cve_id").into());
            ids.extend(
                v["identifiers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|s| get(s, "/value").to_string()),
            );
            aliases(&mut a, ids);
            a.title = nz(get(v, "/summary"), id);
            a.text = nz(get(v, "/details"), get(v, "/description"));
            a.published_at = time(get(v, "/published")).or_else(|| time(get(v, "/published_at")));
            a.modified_at = time(get(v, "/modified")).or_else(|| time(get(v, "/updated_at")));
            a.withdrawn = v["withdrawn"].is_string() || v["withdrawn_at"].is_string();
            a.signals.severity = v["severity"].as_str().map(str::to_string);
            a.signals.cvss = number(&v["cvss"]["score"]);
            a.rules = v["affected"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(osv_ranges)
                .chain(
                    v["vulnerabilities"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .flat_map(ghsa_ranges),
                )
                .collect();
            a.product = a
                .rules
                .first()
                .map(|r| r.package.clone())
                .unwrap_or_default();
            a.url = Some(if format == "ghsa" {
                format!("https://github.com/advisories/{id}")
            } else {
                format!("https://osv.dev/vulnerability/{id}")
            });
            a
        }
        "nvd" | "cve" => {
            let nvd = format == "nvd";
            let root = if nvd && v["cve"].is_object() {
                &v["cve"]
            } else {
                v
            };
            let meta = if nvd { root } else { &root["cveMetadata"] };
            let fields = if nvd {
                root
            } else {
                &root["containers"]["cna"]
            };
            let id = get(meta, if nvd { "/id" } else { "/cveId" });
            if !cve(id) {
                return Err(err("invalid_cve"));
            }
            let mut a = article(format, id, at);
            if nvd {
                a.kind = Kind::Signal
            }
            a.product = get(fields, "/affected/0/product").into();
            a.title = nz(get(fields, "/title"), id);
            a.text = first_description(&fields["descriptions"]);
            a.published_at = time(get(meta, if nvd { "/published" } else { "/datePublished" }));
            a.modified_at = time(get(
                meta,
                if nvd { "/lastModified" } else { "/dateUpdated" },
            ));
            a.withdrawn =
                get(meta, "/state") == "REJECTED" || get(meta, "/vulnStatus") == "Rejected";
            for k in [
                "cvssMetricV40",
                "cvssMetricV31",
                "cvssMetricV30",
                "cvssMetricV2",
            ] {
                if let Some(score) = number(&fields["metrics"][k][0]["cvssData"]["baseScore"]) {
                    a.signals.cvss = Some(score);
                    break;
                }
            }
            a.url = Some(if nvd {
                format!("https://nvd.nist.gov/vuln/detail/{id}")
            } else {
                format!("https://www.cve.org/CVERecord?id={id}")
            });
            a
        }
        "asd" | "vendor" => {
            let mut a = article(format, get(v, "/id"), at);
            a.title = get(v, "/title").into();
            a.product = get(v, "/product").into();
            a.text = get(v, "/text").into();
            a.url = v["url"].as_str().map(str::to_owned);
            a.published_at = time(get(v, "/published_at"));
            a.modified_at = time(get(v, "/modified_at"));
            if let Some(publisher) = v["publisher"].as_str() {
                if !valid_id(publisher) || publisher.len() > 100 || publisher.contains('/') {
                    return Err(err("invalid_publisher"));
                }
                a.source = format!("{format}/{publisher}");
                a.event_id = format!("{publisher}/{}", a.external_id);
            }
            if format == "vendor" && v["independent"] == true {
                a.kind = Kind::Independent
            }
            aliases(&mut a, strings(&v["aliases"]));
            a.related.extend(strings(&v["related"]));
            if let Some(parent) = v["cites"].as_str() {
                if !valid_id(parent) {
                    return Err(err("invalid_reference"));
                }
                a.cites = Some(parent.into());
                a.kind = Kind::Reprint;
            }
            a.revision = v["revision"]
                .as_u64()
                .and_then(|n| n.try_into().ok())
                .unwrap_or_default();
            if let Some(r) = v.get("rules") {
                a.rules = serde_json::from_value(r.clone())?;
            }
            if let Some(sig) = v.get("signals") {
                a.signals = serde_json::from_value(sig.clone())?;
            }
            a.withdrawn = v["withdrawn"].as_bool().unwrap_or(false);
            a.meta = json!({"indicator":v["indicator"],"author":v["author"]});
            a
        }
        _ => return Err(err("unsupported_format")),
    };
    finish(a)
}

fn xml(format: &str, data: &str, at: Time) -> Result<Parsed> {
    if data.contains("<!DOCTYPE") || data.contains("<!ENTITY") {
        return Err(err("unsafe_xml"));
    }
    let doc = roxmltree::Document::parse_with_options(
        data,
        roxmltree::ParsingOptions {
            nodes_limit: 500_000,
            ..Default::default()
        },
    )
    .map_err(|_| err("invalid_xml"))?;
    let mut result = Parsed::default();
    for (n, node) in doc
        .descendants()
        .filter(|n| n.has_tag_name("item") || n.has_tag_name("entry"))
        .enumerate()
    {
        if n >= MAX_ROWS {
            return Err(err("too_many_items"));
        }
        let field = |key: &str| {
            node.children()
                .find(|n| n.has_tag_name(key))
                .and_then(|e| e.text())
                .unwrap_or("")
                .trim()
        };
        let link = node
            .children()
            .find(|n| n.has_tag_name("link") && n.attribute("rel").is_none_or(|v| v == "alternate"))
            .and_then(|e| e.attribute("href").or_else(|| e.text()))
            .unwrap_or("")
            .trim();
        let link = if format == "arxiv" {
            link.replace("http://arxiv.org/", "https://arxiv.org/")
        } else {
            link.into()
        };
        let id = [field("id"), field("guid"), &link]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or("");
        let mut a = article(format, id, at);
        a.title = field("title").into();
        a.text = [field("summary"), field("description"), field("content")]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or("")
            .into();
        a.published_at = time(field("published")).or_else(|| time(field("pubDate")));
        a.modified_at = time(field("updated"));
        a.url = (!link.is_empty()).then_some(link.clone());
        if format == "arxiv" {
            a.kind = Kind::Paper;
            let authors = node
                .children()
                .filter(|n| n.has_tag_name("author"))
                .filter_map(|n| {
                    n.descendants()
                        .find(|x| x.has_tag_name("name"))
                        .and_then(|x| x.text())
                })
                .collect::<Vec<_>>();
            let key = id.split("/abs/").last().unwrap_or(id);
            let (base, version) = key
                .rsplit_once('v')
                .filter(|(_, v)| v.parse::<u32>().is_ok())
                .unwrap_or((key, "1"));
            a.revision = version.parse().unwrap_or(1);
            a.event_id = format!("arxiv:{base}");
            a.external_id = a.event_id.clone();
            if !field("doi").is_empty() {
                a.aliases.push(format!("doi:{}", normalize(field("doi"))));
            }
            a.meta =
                json!({"authors":authors,"version":version,"abstract":a.text,"doi":field("doi")});
        }
        match finish(a) {
            Ok(item) => result.batch.articles.push(item),
            Err(e) => result.issues.push(Issue {
                row: n + 1,
                code: e.code,
            }),
        }
    }
    if result.batch.articles.is_empty()
        && result.issues.is_empty()
        && !matches!(doc.root_element().tag_name().name(), "rss" | "feed" | "RDF")
    {
        return Err(err("invalid_xml"));
    }
    Ok(result)
}

pub fn parse_feed(format: &str, bytes: &[u8], at: Time) -> Result<Parsed> {
    if bytes.len() > MAX_DOWNLOAD {
        return Err(err("file_too_large"));
    }
    let data = std::str::from_utf8(bytes)
        .map_err(|_| err("invalid_encoding"))?
        .trim_start_matches('\u{feff}');
    if matches!(format, "rss" | "atom" | "arxiv") {
        return xml(format, data, at);
    }
    if !matches!(
        format,
        "kev" | "epss" | "nvd" | "cve" | "osv" | "ghsa" | "vendor" | "asd"
    ) {
        return Err(err("unsupported_format"));
    }
    let json: Value = if format == "epss" && !data.trim_start().starts_with(['{', '[']) {
        let mut csv = csv::ReaderBuilder::new()
            .comment(Some(b'#'))
            .from_reader(data.as_bytes());
        let mut rows = Vec::new();
        for row in csv.deserialize::<BTreeMap<String, String>>() {
            if rows.len() >= MAX_ROWS {
                return Err(err("too_many_items"));
            }
            rows.push(serde_json::to_value(row.map_err(|_| err("invalid_csv"))?)?)
        }
        Value::Array(rows)
    } else {
        decode(data)?
    };
    let items = match format {
        "kev" | "nvd" if json.get("vulnerabilities").is_some() => &json["vulnerabilities"],
        "epss" if json.get("data").is_some() => &json["data"],
        _ => &json,
    };
    let rows = items
        .as_array()
        .map_or(std::slice::from_ref(items), Vec::as_slice);
    if rows.len() > MAX_ROWS {
        return Err(err("too_many_items"));
    }
    let mut result = Parsed::default();
    for (n, row) in rows.iter().enumerate() {
        match adapt(format, row, at) {
            Ok(article) => result.batch.articles.push(article),
            Err(e) => result.issues.push(Issue {
                row: n + 1,
                code: e.code,
            }),
        }
    }
    Ok(result)
}

/// Stream one authorized OSV ecosystem archive. Never expand to disk and cap
/// both claimed and actual decompressed bytes. A broken member is quarantined.
pub fn osv_archive(bytes: &[u8], at: Time) -> Result<Parsed> {
    use std::io::{Cursor, Read};
    if bytes.len() > MAX_DOWNLOAD {
        return Err(err("file_too_large"));
    }
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| err("invalid_archive"))?;
    if archive.len() > MAX_ROWS {
        return Err(err("too_many_items"));
    }
    let mut parsed = Parsed::default();
    let mut remaining = MAX_DOWNLOAD * 5;
    for i in 0..archive.len() {
        let mut item = archive.by_index(i).map_err(|_| err("invalid_archive"))?;
        if item.enclosed_name().is_none() || item.is_symlink() || item.encrypted() {
            return Err(err("unsafe_archive"));
        }
        if item.is_dir() {
            continue;
        }
        if !item.name().ends_with(".json") || item.size() > 2_097_152 {
            parsed.issues.push(Issue {
                row: i + 1,
                code: "unsupported_archive_item".into(),
            });
            continue;
        }
        let mut data = Vec::new();
        let cap = remaining.min(2_097_152);
        let status = (&mut item).take(cap as u64 + 1).read_to_end(&mut data);
        if data.len() > cap {
            return Err(err("archive_limit"));
        }
        remaining -= data.len();
        let result = if status.is_err() {
            Err(err("archive_crc"))
        } else {
            serde_json::from_slice::<Value>(&data)
                .map_err(Error::from)
                .and_then(|v| adapt("osv", &v, at))
        };
        match result {
            Ok(a) => parsed.batch.articles.push(a),
            Err(e) => parsed.issues.push(Issue {
                row: i + 1,
                code: e.code,
            }),
        }
    }
    Ok(parsed)
}
