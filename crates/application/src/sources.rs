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
            retry_after: h(header::RETRY_AFTER).and_then(|s| s.parse().ok()),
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
fn url_for(source: &Source, cursor: Option<&str>) -> Result<Url> {
    let mut url = source_url(&source.url)?;
    if let Some(value) = cursor.filter(|v| !v.is_empty()) {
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
fn next_cursor(source: &Source, response: &Download) -> Result<String> {
    if source.format == "ghsa" {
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
    let end = pos.as_u64().unwrap_or_default().saturating_add(count);
    Ok(if count > 0 && end < total.as_u64().unwrap_or_default() {
        end.to_string()
    } else {
        String::new()
    })
}
fn validate_source(s: &Source) -> Result<()> {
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
    validate_source(cfg)?;
    if !cfg.enabled || !cfg.save {
        return Err(err("source_disabled"));
    }
    let source = cfg.id.as_str();
    let url = url_for(cfg, cursor)?;
    let res = transport.fetch(&url, if cursor.is_none() { tag } else { None })?;
    *retry_after = res.retry_after.unwrap_or(0).min(604800);
    match res.status {
        200 | 304 => {}
        429 => return Err(err("rate_limited")),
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
        next_cursor(cfg, &res)?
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
                error: None,
                isolated: 0,
            })
            .collect();
        let mut stmt=self.db.prepare("SELECT config,cursor,last_success,next_due,failures,error,isolated FROM source ORDER BY id")?;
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
                    if previous.url != s.url {
                        tx.execute(
                            "UPDATE source SET cursor=NULL,etag=NULL,last_success=NULL WHERE id=?",
                            [&s.id],
                        )?;
                    }
                    if previous.ai && !s.ai {
                        tx.execute("DELETE FROM model_run WHERE EXISTS(SELECT 1 FROM revision r JOIN json_each(model_run.refs) j ON j.value=r.id WHERE r.source=?)",[&s.id])?;
                    }
                }
                tx.execute("INSERT INTO source(id,config) VALUES(?,?) ON CONFLICT(id) DO UPDATE SET config=excluded.config,next_due=NULL,failures=0,error=NULL",params![s.id,encode(&s)?])?;
                audit(tx, at, "source", &s.id, "ok")?;
                Ok(s)
            },
        )
    }
    pub fn job_log(&self) -> Result<Value> {
        let jobs: Vec<Value> = rows(
            &self.db,
            "SELECT json_object('id',id,'source',subject,'status',status,'attempt',attempt,'progress',progress,'next_run',next_run,'error',error,'at',at) FROM job ORDER BY at DESC LIMIT 100",
            [],
        )?;
        let issues: Vec<Value> = rows(
            &self.db,
            "SELECT json_object('run',run,'row',row_no,'code',code) FROM quarantine ORDER BY rowid DESC LIMIT 100",
            [],
        )?;
        Ok(json!({"jobs":jobs,"issues":issues}))
    }
    pub fn cancel(&mut self, request: &str, job: &str, at: Time) -> Result<Value> {
        once(&mut self.db, request, &digest("cancel", &job)?, at, |tx| {
            let changed=tx.execute("UPDATE job SET cancelled=1,status='cancelled',lease_until=NULL WHERE id=? AND status IN ('running','retry')",[job])?;
            Ok(json!({"cancelled":changed>0}))
        })
    }
    pub fn sync(
        &mut self,
        id: &str,
        source: &str,
        at: Time,
        transport: &impl Transport,
    ) -> Result<SyncResult> {
        if !valid_id(id) {
            return Err(err("missing_request_id"));
        }
        if !self.preferences()?.online || self.is_demo()? {
            return Err(err("offline"));
        }
        let health = self
            .sources()?
            .into_iter()
            .find(|h| h.config.id == source)
            .ok_or_else(|| err("invalid_source"))?;
        let cfg = &health.config;
        if !cfg.enabled || !cfg.save {
            return Err(err("source_disabled"));
        }
        validate_source(cfg)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let old: Option<(String, String, Option<i64>, Option<String>)> = tx
            .query_row(
                "SELECT subject,status,next_run,error FROM job WHERE id=?",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        let now = at.timestamp_micros();
        let lease = now + 90_000_000;
        if let Some((original, status, next, error)) = old {
            if source != original {
                return Err(err("request_conflict"));
            }
            if status != "retry" || next.is_some_and(|t| t > now) {
                let stats = if status == "done" {
                    rows(&tx, "SELECT body FROM receipt WHERE id=?", [id])?.pop()
                } else {
                    None
                };
                return Ok(SyncResult {
                    job_id: id.into(),
                    status,
                    stats,
                    error,
                    next: next.map(from_micros).transpose()?,
                });
            }
            tx.execute("UPDATE job SET attempt=attempt+1,status='running',error=NULL,lease_until=?,heartbeat=? WHERE id=?",params![lease,now,id])?;
        } else {
            if tx
                .prepare("SELECT 1 FROM job WHERE subject=? AND status IN ('running','retry')")?
                .exists([source])?
            {
                return Err(err("busy"));
            }
            tx.execute("INSERT INTO job(id,kind,subject,status,at,attempt,lease_until,heartbeat) VALUES(?,'sync',?,'running',?,1,?,?)",params![id,source,now,lease,now])?;
        }
        tx.commit()?;
        let mut retry_after = 0;
        let run = || -> Result<(Stats, Time)> {
            let cursor = health.cursor.as_deref().filter(|s| !s.is_empty());
            let tag: Option<String> =
                self.db
                    .query_row("SELECT etag FROM source WHERE id=?", [source], |r| r.get(0))?;
            let SourcePage {
                next,
                parsed,
                response: res,
            } = collect_page(cfg, cursor, tag.as_deref(), at, transport, &mut retry_after)?;
            let delay = if next.is_empty() {
                i64::from(cfg.interval_minutes) * 60
            } else {
                15
            };
            let due = at + chrono::Duration::seconds(delay);
            let unchanged = self.preferences()?.online
                && self
                    .db
                    .query_row("SELECT config FROM source WHERE id=?", [source], |r| {
                        r.get::<_, String>(0)
                    })?
                    == encode(cfg)?;
            if !unchanged {
                return Err(err("access_revoked"));
            }
            let stats = self.accept(
                id,
                &parsed.batch,
                Run {
                    source,
                    raw_hash: &hash(&res.bytes),
                    cursor: Some(&next),
                    etag: if cursor.is_none() {
                        res.etag.as_deref()
                    } else {
                        None
                    },
                    issues: &parsed.issues,
                    next_due: Some(due.timestamp_micros()),
                    job: None,
                    pdf: None,
                },
                at,
            )?;
            Ok((stats, due))
        };
        let mut run = run;
        match run() {
            Ok((stats, next)) => Ok(SyncResult {
                job_id: id.into(),
                status: "done".into(),
                stats: Some(stats),
                error: None,
                next: Some(next),
            }),
            Err(e) => {
                let tx = self.db.transaction()?;
                let (count, cancelled): (u32, bool) =
                    tx.query_row("SELECT attempt,cancelled FROM job WHERE id=?", [id], |r| {
                        Ok((r.get(0)?, r.get(1)?))
                    })?;
                if cancelled {
                    return Err(err("cancelled"));
                }
                let retry = e.retryable && count < 4;
                let jitter = u64::from(hash(id).as_bytes()[0]) % 11;
                let wait = (30 * (1u64 << count.min(5)) + jitter).max(retry_after);
                let due = at + chrono::Duration::seconds(wait as i64);
                let status = if retry { "retry" } else { "failed" };
                tx.execute(
                    "UPDATE job SET status=?,error=?,lease_until=NULL,next_run=? WHERE id=?",
                    params![status, e.code, due.timestamp_micros(), id],
                )?;
                tx.execute(
                    "UPDATE source SET failures=failures+1,error=?,next_due=? WHERE id=?",
                    params![e.code, due.timestamp_micros(), source],
                )?;
                audit(&tx, at, "sync", source, &e.code)?;
                tx.commit()?;
                Ok(SyncResult {
                    job_id: id.into(),
                    status: status.into(),
                    stats: None,
                    error: Some(e.code),
                    next: retry.then_some(due),
                })
            }
        }
    }
    pub fn due_syncs(&mut self, at: Time) -> Result<Vec<(String, String)>> {
        if self.is_demo()? || !self.preferences()?.online {
            return Ok(vec![]);
        }
        let now = at.timestamp_micros();
        self.db.execute("UPDATE job SET status=CASE WHEN attempt<4 THEN 'retry' ELSE 'failed' END,error='interrupted',next_run=?1 WHERE status='running' AND lease_until<?1",[now])?;
        let mut due = Vec::new();
        for h in self.sources()? {
            if !h.config.enabled || h.next_due.is_some_and(|d| d > at) {
                continue;
            }
            if let Some((id, state)) = self
                .db
                .query_row(
                    "SELECT id,status FROM job WHERE subject=? ORDER BY at DESC,rowid DESC LIMIT 1",
                    [&h.config.id],
                    |r| Ok((r.get(0)?, r.get::<_, String>(1)?)),
                )
                .optional()?
            {
                if state == "retry" {
                    due.push((id, h.config.id));
                    continue;
                }
                if matches!(state.as_str(), "failed" | "running" | "cancelled") {
                    continue;
                }
            }
            due.push((Uuid::new_v4().to_string(), h.config.id));
        }
        Ok(due)
    }
}
