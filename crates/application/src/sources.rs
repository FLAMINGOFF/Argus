use crate::*;
use argus_domain::stable;
use reqwest::{blocking::Client, header, redirect::Policy};
use std::{
    io::Read,
    net::{IpAddr, ToSocketAddrs},
    time::Duration,
};
use url::Url;

pub const NVD_NOTICE: &str =
    "This product uses data from the NVD API but is not endorsed or certified by the NVD.";
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub category: String,
    pub url: String,
    pub format: String,
    pub mode: String,
    pub license: String,
    pub estimate: String,
    pub interval_minutes: u32,
    pub enabled: bool,
    pub save: bool,
    pub ai: bool,
    pub redistribute: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Health {
    pub config: Source,
    pub cursor: Option<String>,
    pub last_success: Option<Time>,
    pub next_due: Option<Time>,
    pub failures: u32,
    pub job_status: Option<String>,
    pub error: Option<String>,
    pub isolated: usize,
}
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SyncResult {
    pub job_id: String,
    pub status: String,
    pub stats: Option<Stats>,
    pub error: Option<String>,
    pub next: Option<Time>,
}
pub fn catalog() -> Vec<Source> {
    [
        ("kev","CISA KEV","government","https://raw.githubusercontent.com/cisagov/kev-data/develop/known_exploited_vulnerabilities.json","api","CISA • public domain (US)","2–5 MB",360),
        ("epss","FIRST EPSS","research","https://api.first.org/data/v1/epss?limit=1000","api","FIRST EPSS • attribution","150 KB/page",1440),
        ("ghsa","GitHub Advisory Database","open_source","https://api.github.com/advisories?per_page=100&type=reviewed","api","CC BY 4.0","1 MB/page",120),
        ("asd","ASD · Australian Cyber Security Centre","government","https://www.cyber.gov.au/alerts-and-advisories","manual","ASD • check page licence","—",720),
        ("cve","CVE Program","government","https://cveawg.mitre.org/api/cve/","select","CVE Terms of Use","100 KB/record",360),
        ("nvd","NIST NVD","government","https://services.nvd.nist.gov/rest/json/cves/2.0?resultsPerPage=100","api",NVD_NOTICE,"1 MB/page",360),
        ("osv","OSV","open_source","https://api.osv.dev/v1/vulns/","select","OSV • per database","100 KB/record",720),
        ("vendor","Vendor advisory","vendor","https://www.cisa.gov/news-events/cybersecurity-advisories","manual","Per publisher","—",720),
        ("arxiv","arXiv · cs.CR","papers","https://export.arxiv.org/api/query?search_query=cat%3Acs.CR&sortBy=submittedDate&sortOrder=descending&max_results=50","api","arXiv metadata • see paper licence","250 KB",1440),
        ("ncsc","UK NCSC","government","https://www.ncsc.gov.uk/section/keep-up-to-date/advisories","link","NCSC","—",1440),
        ("enisa","ENISA","government","https://www.enisa.europa.eu/","link","ENISA","—",1440),
        ("jpcert","JPCERT/CC","government","https://www.jpcert.or.jp/english/","link","JPCERT/CC","—",1440),
        ("bsi","BSI","government","https://www.bsi.bund.de/","link","BSI","—",1440),
        ("microsoft","Microsoft MSRC","vendor","https://msrc.microsoft.com/update-guide","link","Microsoft","—",1440),
        ("apple","Apple Security Releases","vendor","https://support.apple.com/100100","link","Apple","—",1440),
        ("linux","Ubuntu Security","vendor","https://ubuntu.com/security/notices","link","Canonical","—",1440),
        ("aws","AWS Security Bulletins","vendor","https://aws.amazon.com/security/security-bulletins/","link","Amazon","—",1440),
        ("gcp","Google Cloud Security","vendor","https://cloud.google.com/support/bulletins","link","Google","—",1440),
        ("k8s","Kubernetes CVEs","open_source","https://kubernetes.io/docs/reference/issues-security/official-cve-feed/","link","Kubernetes","—",1440),
        ("projectzero","Project Zero","research","https://projectzero.google/blog/","link","Google","—",1440),
        ("usenix","USENIX Security","papers","https://www.usenix.org/conferences","link","USENIX","—",1440)
    ].into_iter().map(|(id,name,category,url,mode,license,estimate,interval_minutes)|Source{
        id:id.into(),name:name.into(),category:category.into(),url:url.into(),format:id.into(),
        mode:mode.into(),license:license.into(),estimate:estimate.into(),interval_minutes,
        enabled:false,save:matches!(mode,"api"|"select"),ai:false,redistribute:false,
    }).collect()
}
pub fn allowed_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, c, _] = v.octets();
            !v.is_private()
                && !v.is_loopback()
                && !v.is_link_local()
                && !v.is_documentation()
                && !v.is_broadcast()
                && a > 0
                && a < 224
                && !(a == 100 && (64..128).contains(&b))
                && !(a == 198 && (18..=19).contains(&b))
                && !(a == 192 && b == 0 && c == 0)
                && !(a == 192 && b == 88 && c == 99)
        }
        IpAddr::V6(v) => {
            let [a, b, ..] = v.segments();
            (0x2000..0x4000).contains(&a)
                && a != 0x2002
                && !(a == 0x2001 && (b < 0x0200 || b == 0x0db8))
                && !(a == 0x3fff && b < 4096)
        }
    }
}
pub fn source_url(s: &str) -> Result<Url> {
    let u = Url::parse(s).map_err(|_| err("invalid_url"))?;
    let h = u.host_str().unwrap_or("").trim_end_matches('.');
    if s.len() > 4096
        || u.scheme() != "https"
        || u.port_or_known_default() != Some(443)
        || !u.username().is_empty()
        || u.password().is_some()
        || !h.contains('.')
        || [
            ".invalid",
            ".local",
            ".internal",
            ".localhost",
            ".test",
            ".onion",
            ".home",
            ".arpa",
        ]
        .iter()
        .any(|suffix| h.ends_with(suffix))
        || h.parse().is_ok_and(|ip: IpAddr| !allowed_ip(ip))
        || u.query_pairs().any(|(k, _)| {
            [
                "key",
                "auth",
                "token",
                "password",
                "api_key",
                "apikey",
                "signature",
                "access_token",
            ]
            .contains(&k.to_lowercase().as_str())
        })
    {
        return Err(err("forbidden_url"));
    }
    Ok(u)
}
#[derive(Debug, Clone)]
pub struct Download {
    pub status: u16,
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub etag: Option<String>,
    pub next: Option<String>,
    pub retry_after: Option<u64>,
}
pub trait Transport {
    fn fetch(&self, url: &Url, etag: Option<&str>) -> Result<Download>;
}
pub struct Https;
impl Transport for Https {
    fn fetch(&self, url: &Url, etag: Option<&str>) -> Result<Download> {
        let url = source_url(url.as_str())?;
        let host = url.host_str().ok_or_else(|| err("invalid_url"))?;
        let addresses: Vec<_> = (host, 443)
            .to_socket_addrs()
            .map_err(|_| err("network"))?
            .collect();
        if addresses.is_empty() || addresses.iter().any(|a| !allowed_ip(a.ip())) {
            return Err(err("forbidden_address"));
        }
        // Pin all approved addresses for this exact host. No automatic redirects.
        let client = Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(Policy::none())
            .resolve_to_addrs(host, &addresses)
            .timeout(Duration::from_secs(35))
            .connect_timeout(Duration::from_secs(10))
            .user_agent("Argus/7.0 (+https://github.com/FLAMINGOFF/Argus)")
            .build()
            .map_err(|_| err("network"))?;
        let mut req = client.get(url.clone());
        if let Some(tag) = etag {
            req = req.header(header::IF_NONE_MATCH, tag)
        }
        let response = req.send().map_err(|_| err("network"))?;
        if response
            .content_length()
            .is_some_and(|v| v > MAX_DOWNLOAD as u64)
        {
            return Err(err("file_too_large"));
        }
        let status = response.status().as_u16();
        let h = |key| {
            response
                .headers()
                .get(key)
                .and_then(|s| s.to_str().ok())
                .map(str::to_string)
        };
        let next = h(header::LINK).and_then(|s| {
            s.split(',')
                .find(|v| v.contains("rel=\"next\""))
                .and_then(|v| {
                    let u = Url::parse(v.trim().strip_prefix('<')?.split('>').next()?).ok()?;
                    if u.origin() != url.origin() || u.path() != url.path() {
                        return None;
                    }
                    u.query_pairs()
                        .find(|(k, _)| k == "after")
                        .map(|(_, v)| v.to_string())
                })
        });
        let mut download = Download {
            status,
            bytes: vec![],
            content_type: h(header::CONTENT_TYPE).unwrap_or_default(),
            etag: h(header::ETAG),
            next,
            retry_after: response_delay(
                host,
                status,
                response.headers(),
                chrono::Utc::now().fixed_offset(),
            ),
        };
        if status == 200 {
            response
                .take(MAX_DOWNLOAD as u64 + 1)
                .read_to_end(&mut download.bytes)?;
            if download.bytes.len() > MAX_DOWNLOAD {
                return Err(err("file_too_large"));
            }
        }
        Ok(download)
    }
}
// GitHub can signal a quota limit with 403. A reset timestamp alone also
// appears on successful requests, so require an exhausted quota first.
fn response_delay(host: &str, status: u16, headers: &header::HeaderMap, now: Time) -> Option<u64> {
    let get = |name: &str| headers.get(name)?.to_str().ok().map(str::trim);
    if host != "api.github.com" || !matches!(status, 403 | 429) {
        return get("retry-after").and_then(|s| retry_delay(s, now));
    }
    // Use the server's clock for the relative wait if available. Never let
    // a shorter reset time undercut an explicit Retry-After.
    let reference = get("date")
        .and_then(|s| Time::parse_from_rfc2822(s).ok())
        .unwrap_or(now);
    let declared = get("retry-after").and_then(|s| retry_delay(s, reference));
    if get("x-ratelimit-remaining") != Some("0") {
        return declared;
    }
    let reset = get("x-ratelimit-reset")
        .and_then(|s| s.parse::<i64>().ok())
        .map(|t| t.saturating_sub(reference.timestamp()).max(0) as u64)
        .unwrap_or_default();
    Some(reset.max(declared.unwrap_or_default()))
}
fn retry_delay(value: &str, now: Time) -> Option<u64> {
    let value = value.trim();
    if let Ok(seconds) = value.parse::<u64>() {
        return Some(seconds);
    }
    let until = chrono::DateTime::parse_from_rfc2822(value).ok()?;
    let millis = (until - now).num_milliseconds().max(0) as u64;
    Some(millis.div_ceil(1000))
}

fn url_for(source: &Source, cursor: Option<&str>) -> Result<Url> {
    let mut url = source_url(&source.url)?;
    if let Some(value) = cursor.filter(|v| !v.is_empty()) {
        if value.len() > 4096 || value.chars().any(char::is_control) {
            return Err(err("invalid_cursor"));
        }
        match source.format.as_str() {
            "epss" => {
                url.query_pairs_mut().append_pair("offset", value);
            }
            "nvd" => {
                url.query_pairs_mut().append_pair("startIndex", value);
            }
            "ghsa" => {
                url.query_pairs_mut().append_pair("after", value);
            }
            _ => {}
        }
    }
    Ok(url)
}
fn next_cursor(source: &Source, response: &Download, cursor: Option<&str>) -> Result<String> {
    if source.format == "ghsa" {
        if let Some(next) = &response.next
            && (next.is_empty()
                || next.len() > 4096
                || next.chars().any(char::is_control)
                || Some(next.as_str()) == cursor)
        {
            return Err(err("invalid_cursor"));
        }
        return Ok(response.next.clone().unwrap_or_default());
    }
    if !matches!(source.format.as_str(), "epss" | "nvd") {
        return Ok(String::new());
    }
    let v: Value = serde_json::from_slice(&response.bytes)?;
    let (pos, items, total) = if source.format == "epss" {
        (&v["offset"], &v["data"], &v["total"])
    } else {
        (&v["startIndex"], &v["vulnerabilities"], &v["totalResults"])
    };
    let count = items.as_array().map_or(0, Vec::len) as u64;
    let number = |v: &Value| v.as_u64().or_else(|| v.as_str()?.parse().ok());
    let start = number(pos)
        .or_else(|| cursor.is_none().then_some(0))
        .ok_or_else(|| err("invalid_cursor"))?;
    let expected = cursor
        .unwrap_or("0")
        .parse::<u64>()
        .map_err(|_| err("invalid_cursor"))?;
    let end = start
        .checked_add(count)
        .ok_or_else(|| err("invalid_cursor"))?;
    let total = number(total).unwrap_or(end);
    if expected != start || (count == 0 && end < total) {
        return Err(err("invalid_cursor"));
    }
    Ok(if end < total {
        end.to_string()
    } else {
        String::new()
    })
}
pub(crate) fn validate_source(s: &Source) -> Result<()> {
    let u = source_url(&s.url)?;
    if s.name.trim().is_empty()
        || s.name.len() > 160
        || s.license.len() > 1024
        || s.interval_minutes < 5
        || s.interval_minutes > 43200
        || (s.enabled && (!s.save || matches!(s.mode.as_str(), "link" | "manual")))
    {
        return Err(err("invalid_source"));
    }
    if let Some(base) = catalog().iter().find(|a| a.id == s.id) {
        if s.mode != base.mode || s.format != base.format || s.license != base.license {
            return Err(err("invalid_source"));
        }
        if s.mode == "select" {
            let id = s
                .url
                .strip_prefix(&base.url)
                .ok_or_else(|| err("invalid_source"))?;
            if !valid_id(id)
                || !id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Err(err("invalid_identifier"));
            }
        } else if base.url != s.url {
            return Err(err("invalid_source"));
        }
    } else if !matches!(s.format.as_str(), "rss" | "atom")
        || s.mode != "feed"
        || s.id != format!("feed-{}", stable(&[u.as_str()]))
    {
        return Err(err("invalid_source"));
    }
    Ok(())
}

pub struct SourcePage {
    pub response: Download,
    pub parsed: Parsed,
    pub next: String,
}
/// Fetch one authorized page, keeping parsing, redirects, conditional requests
/// and the source-specific continuation rules identical for desktop and team.
pub fn collect_page(
    cfg: &Source,
    cursor: Option<&str>,
    tag: Option<&str>,
    at: Time,
    transport: &impl Transport,
    retry_after: &mut u64,
) -> Result<SourcePage> {
    *retry_after = 0;
    validate_source(cfg)?;
    if !cfg.enabled || !cfg.save {
        return Err(err("source_disabled"));
    }
    let source = cfg.id.as_str();
    let url = url_for(cfg, cursor)?;
    let res = transport.fetch(&url, if cursor.is_none() { tag } else { None })?;
    // Both schedulers consume this out parameter even on failure.
    let wait = u32::try_from(res.retry_after.unwrap_or_default())
        .map_err(|_| err("invalid_retry_after"))?;
    *retry_after = u64::from(wait);
    if res.status == 304 && (tag.is_none_or(str::is_empty) || cursor.is_some()) {
        return Err(err("bad_response"));
    }
    match res.status {
        200 | 304 => {}
        429 => return Err(err("rate_limited")),
        403 if url.host_str() == Some("api.github.com") && res.retry_after.is_some() => {
            return Err(err("rate_limited"));
        }
        500..=599 => return Err(err("unavailable")),
        300..=399 => return Err(err("redirect_rejected")),
        401 | 403 => return Err(err("access_denied")),
        _ => return Err(err("bad_response")),
    }
    if res.bytes.len() > MAX_DOWNLOAD {
        return Err(err("file_too_large"));
    }
    let mut parsed = if res.status == 304 {
        Parsed::default()
    } else {
        let content = res
            .content_type
            .split(';')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(
            content.as_str(),
            "application/json"
                | "text/plain"
                | "text/xml"
                | "application/xml"
                | "application/atom+xml"
                | "application/rss+xml"
                | "application/vnd.github+json"
        ) {
            return Err(err("content_type"));
        }
        parse_feed(&cfg.format, &res.bytes, at)?
    };
    if parsed.batch.articles.is_empty() && !parsed.issues.is_empty() {
        return Err(err("invalid_batch"));
    }
    for a in &mut parsed.batch.articles {
        a.source = source.into();
        a.public = cfg.ai;
        a.redistributable = cfg.redistribute;
        if cfg.mode == "feed" {
            a.event_id = stable(&[source, &a.external_id]);
            a.evidence_id = stable(&[&a.document(), &a.content_hash()]);
        }
    }
    let next = if res.status == 304 {
        String::new()
    } else {
        next_cursor(cfg, &res, cursor)?
    };
    Ok(SourcePage {
        response: res,
        parsed,
        next,
    })
}
impl Store {
    pub fn sources(&self) -> Result<Vec<Health>> {
        let mut list: Vec<_> = catalog()
            .into_iter()
            .map(|config| Health {
                config,
                cursor: None,
                last_success: None,
                next_due: None,
                failures: 0,
                job_status: None,
                error: None,
                isolated: 0,
            })
            .collect();
        let mut stmt=self.db.prepare("SELECT config,cursor,last_success,next_due,failures,error,isolated,(SELECT status FROM job WHERE subject=source.id ORDER BY rowid DESC LIMIT 1) FROM source ORDER BY id")?;
        let mut r = stmt.query([])?;
        while let Some(row) = r.next()? {
            let h = Health {
                config: decode(&row.get::<_, String>(0)?)?,
                cursor: row.get(1)?,
                last_success: row.get::<_, Option<i64>>(2)?.map(from_micros).transpose()?,
                next_due: row.get::<_, Option<i64>>(3)?.map(from_micros).transpose()?,
                failures: row.get(4)?,
                error: row.get(5)?,
                isolated: row.get(6)?,
                job_status: row.get(7)?,
            };
            if let Some(existing) = list.iter_mut().find(|s| s.config.id == h.config.id) {
                *existing = h;
            } else {
                list.push(h)
            }
        }
        Ok(list)
    }
    pub fn configure_source(&mut self, id: &str, mut s: Source, at: Time) -> Result<Source> {
        if s.id.is_empty() && matches!(s.format.as_str(), "rss" | "atom") {
            s.id = format!("feed-{}", stable(&[source_url(&s.url)?.as_str()]));
        }
        validate_source(&s)?;
        once(
            &mut self.db,
            id,
            &digest("configure_source", &s)?,
            at,
            |tx| {
                let old: Option<String> = tx
                    .query_row("SELECT config FROM source WHERE id=?", [&s.id], |r| {
                        r.get(0)
                    })
                    .optional()?;
                if let Some(old) = old {
                    let previous: Source = decode(&old)?;
                    if previous != s {
                        jobs::revoke(tx, Some(&s.id))?;
                    }
                    if previous.url != s.url {
                        tx.execute(
                            "UPDATE source SET cursor=NULL,etag=NULL,last_success=NULL,failures=0,error=NULL,
                             next_due=NULL,isolated=0 WHERE id=?",
                            [&s.id],
                        )?;
                    }
                    if previous.ai && !s.ai {
                        revoke_analyses(tx, None, Some(&s.id))?;
                    }
                }
                // Resaving settings must not clear an outstanding provider cooldown.
                tx.execute("INSERT INTO source(id,config) VALUES(?,?) ON CONFLICT(id) DO UPDATE SET
                     config=excluded.config,next_due=CASE WHEN source.error IS NOT NULL THEN source.next_due END",
                     params![s.id,encode(&s)?])?;
                audit(tx, at, "source", &s.id, "ok")?;
                Ok(s)
            },
        )
    }
}

#[cfg(test)]
mod deadline_tests {
    use super::*;
    #[test]
    fn github_wait_uses_evidence_and_honors_the_longer_deadline() {
        let now: Time = "2027-01-01T01:00:00Z".parse().unwrap();
        let mut h = header::HeaderMap::new();
        h.insert("x-ratelimit-reset", "1798763400".parse().unwrap());
        h.insert("date", "Fri, 01 Jan 2027 00:00:00 GMT".parse().unwrap());
        let github = "api.github.com";
        assert_eq!(response_delay(github, 403, &h, now), None);
        h.insert("x-ratelimit-remaining", "0".parse().unwrap());
        assert_eq!(response_delay("other.invalid", 403, &h, now), None);
        assert_eq!(response_delay(github, 401, &h, now), None);
        assert_eq!(response_delay(github, 200, &h, now), None);
        assert_eq!(response_delay(github, 403, &h, now), Some(1800));
        h.insert("retry-after", "22".parse().unwrap());
        assert_eq!(response_delay(github, 429, &h, now), Some(1800));
        h.insert("retry-after", "1900".parse().unwrap());
        assert_eq!(response_delay(github, 403, &h, now), Some(1900));
        h.insert(
            "retry-after",
            "Fri, 01 Jan 2027 00:45:00 GMT".parse().unwrap(),
        );
        assert_eq!(response_delay(github, 403, &h, now), Some(2700));
        h.remove("retry-after");
        h.remove("date");
        assert_eq!(response_delay(github, 403, &h, now), Some(0));
        h.insert("x-ratelimit-reset", "invalid".parse().unwrap());
        assert_eq!(response_delay(github, 403, &h, now), Some(0));
        h.insert("x-ratelimit-remaining", "1".parse().unwrap());
        assert_eq!(response_delay(github, 403, &h, now), None);
    }
    #[test]
    fn http_retry_after_seconds_date_and_invalid() {
        let now: Time = "2027-01-01T00:00:00.500Z".parse().unwrap();
        assert_eq!(retry_delay(" 3700 ", now), Some(3700));
        assert_eq!(
            retry_delay("Fri, 01 Jan 2027 01:00:00 GMT", now),
            Some(3600)
        );
        assert_eq!(retry_delay("Thu, 31 Dec 2026 01:00:00 GMT", now), Some(0));
        assert_eq!(retry_delay("unavailable", now), None);
    }
}
