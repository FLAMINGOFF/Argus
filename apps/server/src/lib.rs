//! Self-hosted team service. No access to a personal database or model credentials.
mod auth;
mod db;
mod evidence;
mod http;
mod jobs;
mod reports;
mod tasks;
mod team;
mod views;
use argus_application::{err, valid_id};
use argus_domain::{Time, hash, stable};
use auth::*;
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use db::*;
use deadpool_postgres::{Pool, Transaction};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{env, time::Duration};
use uuid::Uuid;
type Result<T> = std::result::Result<T, Fault>;
type Tx<'a> = Transaction<'a>;

#[derive(Debug)]
pub struct Fault(StatusCode, Box<argus_application::Error>);
impl Fault {
    pub fn reason(&self) -> &str {
        &self.1.code
    }
    pub fn trace(&self) -> &str {
        &self.1.trace_id
    }
    fn detail(mut self, v: Value) -> Self {
        self.1.details = Some(Box::new(v));
        self
    }
}
impl IntoResponse for Fault {
    fn into_response(self) -> Response {
        (self.0, Json(self.1)).into_response()
    }
}
fn fault(status: u16, code: &str) -> Fault {
    Fault(
        StatusCode::from_u16(status).expect("HTTP status"),
        Box::new(err(code)),
    )
}
fn bad(code: &str) -> Fault {
    fault(400, code)
}
fn denied() -> Fault {
    fault(403, "access_denied")
}
fn unauthorized() -> Fault {
    fault(401, "login_required")
}
fn missing() -> Fault {
    fault(404, "not_found")
}
fn conflict(code: &str) -> Fault {
    fault(409, code)
}
fn unavailable() -> Fault {
    fault(503, "unavailable")
}
impl From<tokio_postgres::Error> for Fault {
    fn from(e: tokio_postgres::Error) -> Self {
        // Never include PostgreSQL's query, hint or values.
        match e.code().map(|v| v.code()) {
            Some("23505") => conflict("id_conflict"),
            Some("40001" | "40P01" | "55P03") => fault(503, "busy"),
            _ => unavailable(),
        }
    }
}
impl From<deadpool_postgres::PoolError> for Fault {
    fn from(_: deadpool_postgres::PoolError) -> Self {
        unavailable()
    }
}
impl From<argus_application::Error> for Fault {
    fn from(error: argus_application::Error) -> Self {
        match error.code.as_str() {
            "file_too_large" => fault(413, "file_too_large"),
            "id_conflict" | "version_conflict" => conflict(&error.code),
            _ => bad(&error.code),
        }
    }
}
fn parse<T: DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|_| bad("invalid_request"))
}
fn stored<T: DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|_| fault(500, "storage"))
}
fn now() -> Time {
    Utc::now().fixed_offset()
}
fn required(name: &str) -> Result<String> {
    env::var(name)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| bad(&format!("missing_{name}")))
}
fn valid_subject(value: &str) -> bool {
    valid_id(value)
        && value.trim() == value
        && value.chars().all(|c| c.is_ascii_graphic())
        && value.len() <= 255
}
fn bind() -> Result<std::net::SocketAddr> {
    env::var("ARGUS_BIND")
        .unwrap_or_else(|_| "127.0.0.1:8042".into())
        .parse()
        .map_err(|_| bad("invalid_ARGUS_BIND"))
}
#[derive(Clone)]
struct App {
    pool: Pool,
    auth: Provider,
}
pub async fn run(op: &str) -> Result<()> {
    if op == "healthcheck" {
        let port = bind()?.port();
        let url = format!("http://127.0.0.1:{port}/v1/health");
        let res = reqwest::Client::builder()
            .timeout(Duration::from_secs(3))
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| unavailable())?
            .get(url)
            .send()
            .await
            .map_err(|_| unavailable())?;
        return if res.status() == StatusCode::OK {
            Ok(())
        } else {
            Err(unavailable())
        };
    }
    let app = App {
        pool: pool()?,
        auth: Provider::read()?,
    };
    match op {
        "migrate" => {
            app.schema(true).await?;
            println!("{}", json!({"schema":1}));
        }
        "init" => {
            app.schema(false).await?;
            println!("{}", app.initialize().await?);
        }
        "verify" => {
            app.schema(false).await?;
            println!("{}", app.verify().await?);
        }
        "serve" => {
            app.schema(false).await?;
            let listener = tokio::net::TcpListener::bind(bind()?)
                .await
                .map_err(|_| bad("bind_failed"))?;
            let worker = match env::var("ARGUS_WORKER").as_deref() {
                Ok("paused") => None,
                Ok("enabled") | Err(_) => Some(tokio::spawn(jobs::worker(app.clone()))),
                _ => return Err(bad("invalid_ARGUS_WORKER")),
            };
            let result = axum::serve(listener, http::router(app))
                .with_graceful_shutdown(shutdown())
                .await;
            if let Some(worker) = worker {
                worker.abort();
            }
            result.map_err(|_| unavailable())?;
        }
        _ => return Err(bad("unsupported_operation")),
    }
    Ok(())
}
async fn shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {_ = tokio::signal::ctrl_c()=>{},_=term.recv()=>{}}
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
