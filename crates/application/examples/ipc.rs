//! Test-only standard input driver. No sockets and no filesystem access via IPC.
use argus_application::*;
use std::{
    io::{self, BufRead},
    sync::Arc,
};
struct Headless(std::path::PathBuf, std::time::Instant);
impl Host for Headless {
    // Keep UI calendar tests independent of the machine's date without
    // freezing the ordering of two actions on the same task.
    fn now(&self) -> argus_domain::Time {
        "2027-01-01T08:00:00+11:00"
            .parse::<argus_domain::Time>()
            .unwrap()
            + chrono::Duration::from_std(self.1.elapsed()).unwrap()
    }
    fn download(&self, url: &url::Url, _: Option<&str>) -> Result<Download> {
        // Test-only transport. Never contact live sources from the UI driver.
        if !std::env::args().any(|a| a == "--fixture-sources") || url.as_str() != catalog()[0].url {
            return Err(err("unexpected_call"));
        }
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if n == 0 {
            std::thread::sleep(std::time::Duration::from_millis(1400));
        }
        let payload = serde_json::json!({"catalogVersion":"test","vulnerabilities":[{
            "cveID":if n==0{"CVE-2099-7001"}else{"CVE-2099-7002"},"vendorProject":"Example",
            "product":"Aster","vulnerabilityName":"Aster review","dateAdded":"2026-12-29",
            "shortDescription":"Synthetic bulletin","requiredAction":"Review"}]});
        Ok(Download {
            status: if n >= 2 { 429 } else { 200 },
            bytes: serde_json::to_vec(&payload)?,
            content_type: "application/json".into(),
            etag: None,
            next: None,
            retry_after: Some(180),
        })
    }
    // In the integration suite only, visit our isolated issuer and deliver
    // its redirect to the real native loopback receiver. Never leave loopback.
    fn open_link(&self, url: &str) -> Result<()> {
        let issuer = std::env::var("ARGUS_TEST_ISSUER").map_err(|_| err("native_required"))?;
        let u = url::Url::parse(url).map_err(|_| err("invalid_server"))?;
        if u.scheme() != "http"
            || u.host_str() != Some("127.0.0.1")
            || u.origin().ascii_serialization() != issuer
            || u.path() != "/authorize"
        {
            return Err(err("invalid_server"));
        }
        let callback = u
            .query_pairs()
            .find(|(k, _)| k == "redirect_uri")
            .map(|(_, v)| v.into_owned())
            .ok_or_else(|| err("bad_response"))?;
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .timeout(std::time::Duration::from_secs(4))
            .build()
            .map_err(|_| err("network"))?;
        let r = client.get(u).send().map_err(|_| err("network"))?;
        let redirect = r
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| err("bad_response"))?;
        if !redirect.starts_with(&(callback + "?")) || !redirect.starts_with("http://127.0.0.1:") {
            return Err(err("bad_response"));
        }
        let url = redirect.to_owned();
        std::thread::spawn(move || {
            let _ = client.get(url).send();
        });
        Ok(())
    }
    fn clear_key(&self, _workspace: &str) -> Result<()> {
        Ok(())
    }
    fn choose_folder(&self) -> Result<std::path::PathBuf> {
        let path = self.0.join("Reading Room");
        std::fs::create_dir_all(&path)?;
        Ok(path.canonicalize()?)
    }
    fn save_as(&self, suggested: &str) -> Result<std::path::PathBuf> {
        if !suggested.starts_with("Argus-") || suggested.contains(['/', '\\']) {
            return Err(err("native_required"));
        }
        Ok(self.0.join(suggested))
    }
    fn choose_file(&self, format: &str) -> Result<std::path::PathBuf> {
        if format == "device_csv" {
            let path = self.0.join("测试 大批次.csv");
            let mut data = String::from("asset,product,platform,version,collected_at,coverage\n");
            use std::fmt::Write;
            for n in 0..10000 {
                writeln!(
                    data,
                    "Lab-{n},Willow,linux,2.3.4,2024-01-01T00:00:00Z,complete"
                )
                .unwrap();
            }
            std::fs::write(&path, data)?;
            return Ok(path);
        }
        if format == "backup" {
            return std::fs::read_dir(&self.0)?
                .filter_map(|v| v.ok().map(|d| d.path()))
                .find(|p| p.extension().is_some_and(|e| e == "age"))
                .ok_or_else(|| err("not_found"));
        }
        if format != "paper_pdf" {
            return Err(err("native_required"));
        }
        Ok(std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/two-column.pdf")
            .canonicalize()?)
    }
}
fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--argus-pdf")) {
        pdf_worker();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let app = Desktop::new(
        WorkspaceRoot::new(dir.path()).unwrap(),
        Arc::new(Headless(dir.path().to_owned(), std::time::Instant::now())),
    );
    let input = io::stdin();
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--concurrent")) {
        // Exercise out-of-order responses like Tauri's spawn_blocking handler.
        std::thread::scope(|workers| {
            for line in input.lock().lines().map_while(std::result::Result::ok) {
                let (seq, request): (u64, Request) = serde_json::from_str(&line).unwrap();
                let app = &app;
                let run = move || {
                    let result = app.execute(request);
                    println!("{}", serde_json::to_string(&(seq, result)).unwrap());
                };
                workers.spawn(run);
            }
        });
        return;
    }
    for line in input.lock().lines().map_while(std::result::Result::ok) {
        let result: Result<serde_json::Value> = serde_json::from_str::<Request>(&line)
            .map_err(Error::from)
            .and_then(|r| app.execute(r));
        println!("{}", serde_json::to_string(&result).unwrap());
    }
}
