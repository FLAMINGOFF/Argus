//! Validate a public response from stdin. Only aggregate diagnostics go to stdout.
use argus_application::*;
use std::io::Read;
fn main() -> Result<()> {
    let format = std::env::args()
        .nth(1)
        .ok_or_else(|| err("missing_format"))?;
    let mut bytes = vec![];
    std::io::stdin()
        .take(MAX_DOWNLOAD as u64 + 1)
        .read_to_end(&mut bytes)?;
    let at = chrono::Utc::now().fixed_offset();
    let feed = parse_feed(&format, &bytes, at)?;
    let mut db = Store::open(std::path::Path::new(":memory:"))?;
    let result = db.ingest("check", &format, &feed.batch, at)?;
    println!(
        "{}",
        serde_json::json!({"checked_at":at,"source":format,"bytes":bytes.len(),"sha256":argus_domain::hash(&bytes),"ingested":result,"quarantine":feed.issues.len()})
    );
    if result.added == 0 {
        return Err(err("empty_feed"));
    }
    Ok(())
}
