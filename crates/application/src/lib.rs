//! Local application services. Every workspace owns an independent SQLite file.
mod team_client;
pub use team_client::*;
mod recovery;
pub use recovery::*;
mod exchange;
pub use exchange::*;
mod export;
pub use export::*;
mod docx;
mod objects;
mod pdf_render;
use objects::*;
mod research;
pub use research::*;
mod paper_pdf;
pub use paper_pdf::*;
mod review;
pub use review::*;
mod differences;
pub use differences::*;
mod graph;
pub use graph::*;
mod inventory;
pub use inventory::*;
mod reports;
pub use reports::*;
mod models;
pub use models::*;
mod budget;
pub use budget::*;
mod ipc;
pub use ipc::*;
mod import_job;
mod sessions;
use import_job::ImportJob;
pub use import_job::ImportProgress;
mod imports;
pub use imports::*;
mod workspace;
pub use workspace::*;
mod jobs;
mod sources;
pub use sources::*;
mod feeds;
pub use feeds::*;
mod overview;
mod paging;
pub use overview::*;
mod query;
mod store;
use argus_domain::{Time, hash};
pub use query::*;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
pub use store::*;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, thiserror::Error)]
#[error("{code} ({trace_id})")]
pub struct Error {
    pub code: String,
    pub message_key: String,
    pub retryable: bool,
    pub trace_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Box<Value>>,
}
pub type Result<T> = std::result::Result<T, Error>;
pub fn err(code: &str) -> Error {
    Error {
        code: code.into(),
        message_key: format!("errors.{code}"),
        trace_id: Uuid::new_v4().to_string(),
        retryable: matches!(
            code,
            "storage"
                | "io"
                | "interrupted"
                | "offline"
                | "network"
                | "rate_limited"
                | "model_unavailable"
                | "busy"
                | "unavailable"
        ),
        details: None,
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode::*;
        match e.sqlite_error_code() {
            Some(ConstraintViolation) => err("id_conflict"),
            Some(DatabaseBusy | DatabaseLocked) => err("busy"),
            Some(DiskFull) => err("disk_full"),
            Some(OperationInterrupted) => err("interrupted"),
            _ => err("storage"),
        }
    }
}
impl From<serde_json::Error> for Error {
    fn from(_: serde_json::Error) -> Self {
        err("invalid_json")
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        err(match e.kind() {
            std::io::ErrorKind::StorageFull => "disk_full",
            std::io::ErrorKind::Interrupted => "interrupted",
            std::io::ErrorKind::PermissionDenied => "access_denied",
            std::io::ErrorKind::AlreadyExists => "file_exists",
            _ => "io",
        })
    }
}
pub(crate) fn encode<T: Serialize + ?Sized>(v: &T) -> Result<String> {
    Ok(serde_json::to_string(v)?)
}
pub(crate) fn decode<T: DeserializeOwned>(s: &str) -> Result<T> {
    Ok(serde_json::from_str(s)?)
}
pub(crate) fn rows<T: DeserializeOwned, P: rusqlite::Params>(
    db: &Connection,
    sql: &str,
    params: P,
) -> Result<Vec<T>> {
    let mut q = db.prepare_cached(sql)?;
    let mut list = q.query(params)?;
    let mut result = Vec::new();
    while let Some(r) = list.next()? {
        result.push(decode(&r.get::<_, String>(0)?)?);
    }
    Ok(result)
}
pub(crate) fn setting<T: DeserializeOwned + Default>(db: &Connection, key: &str) -> Result<T> {
    let v: Option<String> = db
        .query_row("SELECT body FROM setting WHERE key=?1", [key], |r| r.get(0))
        .optional()?;
    v.map(|s| decode(&s)).unwrap_or_else(|| Ok(T::default()))
}
pub(crate) fn put<T: Serialize>(db: &Connection, key: &str, v: &T) -> Result<()> {
    db.execute(
        "INSERT INTO setting VALUES(?,?) ON CONFLICT(key) DO UPDATE SET body=excluded.body",
        params![key, encode(v)?],
    )?;
    Ok(())
}
pub(crate) fn audit(
    db: &Connection,
    at: Time,
    action: &str,
    subject: &str,
    result: &str,
) -> Result<()> {
    db.execute(
        "INSERT INTO audit(at,action,subject,result) VALUES(?,?,?,?)",
        params![at.timestamp_micros(), action, subject, result],
    )?;
    Ok(())
}
pub(crate) fn once<T: Serialize + DeserializeOwned>(
    db: &mut Connection,
    id: &str,
    digest: &str,
    now: Time,
    apply: impl FnOnce(&Transaction<'_>) -> Result<T>,
) -> Result<T> {
    if !valid_id(id) {
        return Err(err("missing_request_id"));
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some((h, body)) = tx
        .query_row("SELECT digest,body FROM receipt WHERE id=?", [id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .optional()?
    {
        if h != digest {
            return Err(err("request_conflict"));
        }
        return decode(&body);
    }
    let response = apply(&tx)?;
    tx.execute(
        "INSERT INTO receipt VALUES(?,?,?,?)",
        params![id, digest, encode(&response)?, now.timestamp_micros()],
    )?;
    tx.commit()?;
    Ok(response)
}
pub fn valid_id(id: &str) -> bool {
    !id.trim().is_empty() && id.len() <= 256 && !id.chars().any(|c| c.is_control())
}
pub fn from_micros(ts: i64) -> Result<Time> {
    chrono::DateTime::from_timestamp_micros(ts)
        .map(|d| d.fixed_offset())
        .ok_or_else(|| err("invalid_time"))
}
pub(crate) fn digest(op: &str, v: &impl Serialize) -> Result<String> {
    Ok(hash(encode(&(op, v))?))
}
pub fn offline_example() -> Result<argus_domain::Batch> {
    argus_domain::parse_stream(&decode(include_str!("../../../examples/offline.json"))?)
        .map_err(err)
}
pub fn demo_clock() -> Result<Time> {
    offline_example()?
        .components
        .into_iter()
        .map(|c| c.observed_at)
        .max()
        .ok_or_else(|| err("invalid_demo"))
}
pub fn error_detail(code: &str, details: Value) -> Error {
    Error {
        details: Some(Box::new(details)),
        ..err(code)
    }
}

#[cfg(test)]
mod attachment_recovery;
