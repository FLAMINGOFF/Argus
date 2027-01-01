//! Opt-in live contract check. One public GET per named adapter. No account,
//! key, inventory, persistent workspace, model traffic or unpublished URL.
use argus_application::*;
use serde_json::{Value, json};
use std::{cell::RefCell, path::Path, time::Instant};

const MODES: &[&str] = &[
    "kev", "epss", "ghsa", "cve", "nvd", "osv", "arxiv", "rss", "atom",
];

struct Observe(RefCell<Option<Value>>, bool);

// Some build environments require an outbound proxy. This independent check
// only accepts the fixed addresses below. It checks response parsing and
// transactional persistence, not the production DNS pinning or ETag logic.
fn through_curl(url: &url::Url) -> Result<Download> {
    if !MODES
        .iter()
        .filter_map(|mode| source(mode).ok())
        .any(|s| s.url == url.as_str())
    {
        return Err(err("invalid_source"));
    }
    let output = std::process::Command::new("curl")
        .args([
            "-q",
            "--silent",
            "--max-time",
            "45",
            "--connect-timeout",
            "10",
            "--proto",
            "=https",
            "--max-filesize",
            "33554432",
            "--write-out",
            "\n%{http_code}\n%{content_type}",
            url.as_str(),
        ])
        .output()?;
    if !output.status.success() {
        return Err(err("network"));
    }
    let mut parts = output.stdout.rsplitn(3, |&byte| byte == b'\n');
    let content_type = String::from_utf8_lossy(parts.next().unwrap_or_default()).into_owned();
    let status = String::from_utf8_lossy(parts.next().unwrap_or_default())
        .parse::<u16>()
        .map_err(|_| err("bad_response"))?;
    let bytes = parts.next().ok_or_else(|| err("bad_response"))?.to_vec();
    Ok(Download {
        status,
        content_type,
        bytes,
        next: None,
        retry_after: None,
        etag: None,
    })
}
impl Transport for Observe {
    fn fetch(&self, url: &url::Url, etag: Option<&str>) -> Result<Download> {
        if self.0.borrow().is_some() {
            return Err(err("unexpected_call"));
        }
        let response = if self.1 {
            through_curl(url)?
        } else {
            Https.fetch(url, etag)?
        };
        *self.0.borrow_mut() = Some(json!({
            "status":response.status,
            "bytes":response.bytes.len(),
            "sha256":argus_domain::hash(&response.bytes),
            "etag_present":response.etag.is_some(),
            "retry_after_seconds":response.retry_after
        }));
        Ok(response)
    }
}
fn source(mode: &str) -> Result<Source> {
    let mut s = if matches!(mode, "rss" | "atom") {
        Source {
            id: String::new(),
            name: mode.to_string(),
            category: "vendor".into(),
            mode: "feed".into(),
            format: mode.into(),
            url: if mode == "rss" {
                "https://www.cisa.gov/cybersecurity-advisories/all.xml"
            } else {
                "https://github.com/rust-lang/rust/releases.atom"
            }
            .into(),
            license: "Diagnostic read, source terms apply".into(),
            estimate: "5 MB".into(),
            interval_minutes: 1440,
            enabled: true,
            save: true,
            ai: false,
            redistribute: false,
        }
    } else {
        catalog()
            .into_iter()
            .find(|s| s.id == mode)
            .ok_or_else(|| err("invalid_source"))?
    };
    match mode {
        "cve" => s.url.push_str("CVE-2021-44228"),
        "osv" => s.url.push_str("GHSA-jfh8-c2jp-5v3q"),
        _ => (),
    }
    s.enabled = true;
    Ok(s)
}
fn check(mode: &str, kind: &str) -> Result<bool> {
    let now = chrono::Utc::now().fixed_offset();
    let mut db = Store::open(Path::new(":memory:"))?;
    db.save_preferences(
        "temporary",
        Preferences {
            online: true,
            ..Default::default()
        },
        now,
    )?;
    let s = db.configure_source("source", source(mode)?, now)?;
    let transport = Observe(RefCell::default(), kind == "curl_response");
    let start = Instant::now();
    let result = db.sync("live", &s.id, now, &transport)?;
    let health = db
        .sources()?
        .into_iter()
        .find(|h| h.config.id == s.id)
        .ok_or_else(|| err("invalid_source"))?;
    // Only diagnostic row numbers and error codes leave the in-memory store.
    // The job log caps this list at the most recent 100 isolated records.
    let log = db.job_log()?;
    let issues: Vec<_> = log["issues"]
        .as_array()
        .ok_or_else(|| err("storage"))?
        .iter()
        .map(|issue| json!({"row": issue["row"], "code": issue["code"]}))
        .collect();
    let received = result.stats.as_ref().is_some_and(|s| s.added > 0);
    let passed = result.status == "done"
        && received
        && health.last_success.is_some()
        && transport.0.borrow().is_some();
    println!(
        "{}",
        json!({
            "checked_at":now,"adapter":mode,"kind":kind,"pass":passed,
            "response":transport.0.into_inner(),"state":result.status,"error":result.error,
            "stats":result.stats,"issues":issues,"elapsed_ms":start.elapsed().as_millis(),
            "more_pages":health.cursor.is_some_and(|c|!c.is_empty()),
        })
    );
    Ok(passed)
}
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() < 2
        || !matches!(args[0].as_str(), "--public" | "--public-via-curl")
        || args.iter().skip(1).any(|v| !MODES.contains(&v.as_str()))
    {
        eprintln!(
            "Usage: check_online (--public|--public-via-curl) {}",
            MODES.join(" ")
        );
        std::process::exit(2);
    }
    let kind = if args[0] == "--public" {
        "native_https"
    } else {
        "curl_response"
    };
    let mut ok = true;
    for mode in MODES.iter().filter(|m| args[1..].iter().any(|s| s == **m)) {
        match check(mode, kind) {
            Ok(pass) => ok &= pass,
            Err(e) => {
                ok = false;
                println!(
                    "{}",
                    json!({"checked_at":chrono::Utc::now(),"adapter":mode,"kind":kind,"pass":false,"error":e.code})
                );
            }
        }
    }
    if !ok {
        std::process::exit(1)
    }
}
