//! Native-only transport for the self-hosted service. The WebView sees neither
//! an OAuth authorization code, a PKCE verifier nor a bearer credential.
use crate::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::blocking::{Client, Response};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use url::Url;
use zeroize::Zeroizing;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TeamOperation {
    Begin {
        server: String,
    },
    Login {
        ticket: Uuid,
    },
    Cancel {
        ticket: Uuid,
    },
    Workspaces,
    Logout,
    Prepare {
        team: Uuid,
        options: Box<ImportOptions>,
    },
    Upload {
        team: Uuid,
        preview: Uuid,
        digest: String,
    },
    Api {
        team: Uuid,
        action: String,
        #[serde(default)]
        id: String,
        #[serde(default)]
        payload: Value,
    },
}
#[derive(Default)]
pub struct TeamClient(Mutex<ConnectionState>);
#[derive(Default)]
struct ConnectionState {
    waiting: Option<PendingLogin>,
    active: Option<(Uuid, Arc<AtomicBool>)>,
    session: Option<Arc<Session>>,
    outgoing: Option<Outgoing>,
}
struct PendingLogin {
    ticket: Uuid,
    base: Url,
    browser: Url,
    callback: String,
    verifier: Zeroizing<String>,
    challenge: Uuid,
    state: String,
    listener: TcpListener,
    started: Instant,
    cancel: Arc<AtomicBool>,
    client: Client,
}
struct Session {
    base: Url,
    client: Client,
    token: Zeroizing<String>,
    expires_at: Time,
}
#[derive(Deserialize)]
struct Challenge {
    authorization_url: String,
    issuer: String,
    challenge_id: Uuid,
    state: String,
}
#[derive(Deserialize)]
struct Issued {
    subject: String,
    token: String,
    expires_at: Time,
}
fn network<T>(_: T) -> Error {
    err("network")
}
fn endpoint(raw: &str, local: bool) -> Result<Url> {
    let u = Url::parse(raw).map_err(|_| err("invalid_server"))?;
    if u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.fragment().is_some()
        || !(u.scheme() == "https"
            || local && u.scheme() == "http" && u.host_str() == Some("127.0.0.1"))
    {
        return Err(err("invalid_server"));
    }
    Ok(u)
}
fn respond(response: Response) -> Result<Value> {
    let status = response.status();
    let mut data = Zeroizing::new(Vec::new());
    response
        .take(24 * 1024 * 1024 + 1)
        .read_to_end(&mut data)
        .map_err(network)?;
    if data.len() > 24 * 1024 * 1024 {
        return Err(err("response_too_large"));
    }
    if !status.is_success() {
        let code = serde_json::from_slice::<Error>(&data)
            .ok()
            .map(|e| e.code)
            .filter(|s| s.len() <= 64 && s.bytes().all(|c| c.is_ascii_lowercase() || c == b'_'));
        return Err(err(code.as_deref().unwrap_or(if status == 401 {
            "login_required"
        } else {
            "network"
        })));
    }
    serde_json::from_slice(&data).map_err(|_| err("bad_response"))
}
fn code_from_callback(header: &str, callback: &str, expected: &str) -> Option<String> {
    let mut lines = header.lines();
    let mut request = lines.next()?.split_whitespace();
    if request.next()? != "GET" {
        return None;
    }
    let target = request.next()?;
    if !target.starts_with("/callback?") || !matches!(request.next()?, "HTTP/1.1" | "HTTP/1.0") {
        return None;
    }
    let url = Url::parse(callback).ok()?;
    let host = format!("127.0.0.1:{}", url.port()?);
    let headers: Vec<_> = lines
        .filter_map(|s| s.split_once(':'))
        .filter_map(|(k, v)| k.eq_ignore_ascii_case("host").then_some(v.trim()))
        .collect();
    if headers != [host.as_str()] {
        return None;
    }
    let query = url.join(target).ok()?;
    let mut state = None;
    let mut code = None;
    for (k, v) in query.query_pairs() {
        match k.as_ref() {
            "state" if state.is_none() => state = Some(v.into_owned()),
            "code" if code.is_none() => code = Some(v.into_owned()),
            "state" | "code" | "error" => return None,
            _ => {}
        }
    }
    if state.as_deref() != Some(expected) {
        return None;
    }
    code.filter(|v| !v.is_empty() && v.len() <= 8192 && v.bytes().all(|c| c.is_ascii_graphic()))
}
fn callback(mut stream: TcpStream, target: &str, expected: &str) -> Option<String> {
    stream
        .set_read_timeout(Some(Duration::from_millis(500)))
        .ok()?;
    stream
        .set_write_timeout(Some(Duration::from_millis(500)))
        .ok()?;
    let start = Instant::now();
    let mut bytes = Zeroizing::new(Vec::new());
    let mut part = [0; 1024];
    while bytes.len() <= 12288 && start.elapsed().as_secs() < 2 {
        let n = stream.read(&mut part).ok()?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&part[..n]);
        if bytes.windows(4).any(|s| s == b"\r\n\r\n") {
            break;
        }
    }
    let code = code_from_callback(std::str::from_utf8(&bytes).ok()?, target, expected);
    let (status, message) = if code.is_some() {
        (
            "200 OK",
            "Argus received the sign-in response. Return to the desktop app.",
        )
    } else {
        ("400 Bad Request", "Return to Argus and retry sign-in.")
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{message}",
        message.len()
    );
    code
}
impl PendingLogin {
    fn begin(server: &str, rid: &str) -> Result<(Self, Value)> {
        let base = endpoint(server, true)?;
        if base.path() != "/" || base.query().is_some() {
            return Err(err("invalid_server"));
        }
        let listener =
            TcpListener::bind(("127.0.0.1", 0)).map_err(|_| err("callback_unavailable"))?;
        listener.set_nonblocking(true)?;
        let callback = format!("http://{}/callback", listener.local_addr()?);
        let verifier = Zeroizing::new(format!(
            "{}{}",
            Uuid::new_v4().simple(),
            Uuid::new_v4().simple()
        ));
        let hash = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(45))
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()
            .map_err(network)?;
        let data = respond(
            client
                .post(base.join("/v1/auth/challenge").map_err(network)?)
                .json(&json!({"redirect_uri":callback,"code_challenge":hash,"request_id":rid}))
                .send()
                .map_err(network)?,
        )?;
        let response: Challenge = serde_json::from_value(data).map_err(|_| err("bad_response"))?;
        let local = base.scheme() == "http";
        let browser = endpoint(&response.authorization_url, local)?;
        let issuer = endpoint(&response.issuer, local)?;
        if response.state.len() < 32 || !valid_id(&response.state) || issuer.query().is_some() {
            return Err(err("bad_response"));
        }
        for (key, value) in [
            ("response_type", "code"),
            ("code_challenge_method", "S256"),
            ("redirect_uri", &callback),
            ("code_challenge", &hash),
            ("state", &response.state),
            ("scope", "openid"),
        ] {
            if browser
                .query_pairs()
                .filter(|(k, _)| k == key)
                .map(|(_, v)| v.into_owned())
                .collect::<Vec<_>>()
                != [value]
            {
                return Err(err("bad_response"));
            }
        }
        let ticket = Uuid::new_v4();
        let summary = json!({"ticket":ticket,"server":base.origin().ascii_serialization(),"issuer":issuer.as_str(),"authorization_origin":browser.origin().ascii_serialization()});
        Ok((
            Self {
                ticket,
                base,
                browser,
                callback,
                verifier,
                challenge: response.challenge_id,
                state: response.state,
                listener,
                started: Instant::now(),
                cancel: Arc::new(AtomicBool::new(false)),
                client,
            },
            summary,
        ))
    }
    fn exchange(self, host: &dyn Host, rid: &str) -> Result<(Session, Value)> {
        if self.started.elapsed() >= Duration::from_secs(180) {
            return Err(err("login_expired"));
        }
        host.open_link(self.browser.as_str())?;
        let code = loop {
            if self.cancel.load(Ordering::Acquire) {
                return Err(err("cancelled"));
            }
            if self.started.elapsed() >= Duration::from_secs(180) {
                return Err(err("login_expired"));
            }
            match self.listener.accept() {
                Ok((stream, addr)) if addr.ip().is_loopback() => {
                    if let Some(v) = callback(stream, &self.callback, &self.state) {
                        break Zeroizing::new(v);
                    }
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(40))
                }
                Err(_) => return Err(err("callback_unavailable")),
            }
        };
        drop(self.listener);
        let response=respond(self.client.post(self.base.join("/v1/auth/session").map_err(network)?)
            .json(&json!({"request_id":rid,"challenge_id":self.challenge,"code":code.as_str(),"verifier":self.verifier.as_str()}))
            .send().map_err(network)?)?;
        let issued: Issued = serde_json::from_value(response).map_err(|_| err("bad_response"))?;
        if !valid_id(&issued.subject)
            || issued.token.len() != 43
            || !issued
                .token
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
        {
            return Err(err("bad_response"));
        }
        let data = json!({"server":self.base.origin().ascii_serialization(),"subject":issued.subject,"expires_at":issued.expires_at});
        Ok((
            Session {
                client: self.client,
                base: self.base,
                token: Zeroizing::new(issued.token),
                expires_at: issued.expires_at,
            },
            data,
        ))
    }
}

struct Outgoing {
    team: Uuid,
    id: Uuid,
    digest: String,
    options: ImportOptions,
    path: Option<std::path::PathBuf>,
    created: Instant,
}
impl Outgoing {
    fn prepare(team: Uuid, mut options: ImportOptions, host: &dyn Host) -> Result<(Self, Value)> {
        let allowed = match options.format.as_str() {
            "stream" | "vendor" | "kev" | "ghsa" | "cve" | "osv" | "device_json" | "cyclonedx"
            | "spdx" | "npm_lock" => "json",
            "device_csv" => "csv",
            "cargo_lock" | "uv_lock" => "lock",
            _ => return Err(err("unsupported_format")),
        };
        let mut path = None;
        if options.input.is_none() {
            let selected = host.choose_file(&options.format)?;
            validate_extension(&selected, allowed)?;
            options.input = Some(
                String::from_utf8(read_selected(&selected, 5 * 1024 * 1024)?)
                    .map_err(|_| err("invalid_encoding"))?,
            );
            path = Some(selected);
        }
        let text = options
            .input
            .as_deref()
            .ok_or_else(|| err("missing_input"))?;
        if text.len() > 5 * 1024 * 1024 {
            return Err(err("file_too_large"));
        }
        if private_fragment(text) || private_fragment(&options.project) {
            return Err(err("private_evidence"));
        }
        let parsed = decode_import(&options, text.as_bytes(), chrono::Utc::now().fixed_offset())?;
        let id = Uuid::new_v4();
        let digest = hash(text);
        let data = json!({"preview":id,"digest":digest,"input":text,"articles":parsed.batch.articles.len(),"components":parsed.batch.components.len(),"issues":parsed.issues,
            "format":options.format,"project":options.project,"allow_exchange":options.allow_exchange});
        Ok((
            Self {
                team,
                id,
                digest,
                options,
                path,
                created: Instant::now(),
            },
            data,
        ))
    }
    fn checked(&self, team: Uuid, preview: Uuid, digest: &str) -> Result<Value> {
        if team != self.team
            || self.id != preview
            || digest != self.digest
            || self.created.elapsed().as_secs() > 900
        {
            return Err(err("preview_changed"));
        }
        if let Some(file) = &self.path
            && hash(read_selected(file, 5 * 1024 * 1024)?) != self.digest
        {
            return Err(err("file_changed"));
        }
        Ok(json!(self.options))
    }
}
impl Session {
    fn send(
        &self,
        team: Option<Uuid>,
        path: &[&str],
        rid: Option<&str>,
        mut data: Value,
    ) -> Result<Value> {
        if self.expires_at <= chrono::Utc::now() {
            return Err(err("login_required"));
        }
        let mut url = self.base.clone();
        {
            let mut segments = url.path_segments_mut().map_err(|_| err("invalid_server"))?;
            segments.clear().push("v1");
            for s in path {
                if !valid_id(s) || matches!(*s, "." | "..") {
                    return Err(err("invalid_id"));
                }
                segments.push(s);
            }
        }
        if data.is_null() {
            data = json!({})
        }
        if !data.is_object() {
            return Err(err("invalid_request"));
        }
        let mut req = if let Some(id) = rid {
            data["request_id"] = json!(id);
            self.client.post(url).json(&data)
        } else {
            self.client.get(url).query(&data)
        };
        if let Some(ws) = team {
            req = req.header("X-Argus-Workspace", ws.to_string())
        }
        respond(
            req.bearer_auth(self.token.as_str())
                .send()
                .map_err(network)?,
        )
    }
    fn api(
        &self,
        team: Uuid,
        action: &str,
        id: &str,
        payload: Value,
        rid: &str,
        host: &dyn Host,
    ) -> Result<Value> {
        let (write, path) = match action {
            "events" | "tasks" | "reports" | "graph" | "sources" | "jobs" | "audit" | "budget"
            | "members" => (false, vec![action]),
            "event" => (false, vec!["events", id]),
            "evidence" => (false, vec!["evidence", id]),
            "diff" => (false, vec!["events", id, "diff"]),
            "task" => (false, vec!["tasks", id]),
            "transition" => (true, vec!["tasks", id, "transition"]),
            "notes" | "analysis" => (true, vec![action]),
            "commit" => (true, vec!["imports", "commit"]),
            "make_report" => (true, vec!["reports"]),
            "report" => (false, vec!["reports", id]),
            "export" => (true, vec!["reports", id, "export"]),
            "member" => (true, vec!["members"]),
            "set_budget" => (true, vec!["budget"]),
            "audit_export" => (true, vec!["audit", "export"]),
            "configure" => (true, vec!["sources", id]),
            "sync" => (true, vec!["sources", id, "sync"]),
            "cancel_job" => (true, vec!["jobs", id, "cancel"]),
            "retry_job" => (true, vec!["jobs", id, "retry"]),
            _ => return Err(err("unsupported_operation")),
        };
        let dest = match action {
            "export" => Some(host.save_as("Argus-team.md")?),
            "audit_export" => Some(host.save_as("Argus-audit.json")?),
            _ => None,
        };
        let result = self.send(Some(team), &path, write.then_some(rid), payload)?;
        if let Some(dest) = dest {
            let bytes = if action == "export" {
                validate_extension(&dest, "md")?;
                let text = result["text"].as_str().ok_or_else(|| err("bad_response"))?;
                if result["digest"] != hash(text)
                    || text.len() > 65536
                    || private_fragment(text)
                    || text.contains(['<', '>', '[', ']', '\0'])
                    || !text.starts_with("# Argus")
                {
                    return Err(err("bad_response"));
                }
                text.as_bytes().to_vec()
            } else {
                validate_extension(&dest, "json")?;
                if !result["items"].is_array() {
                    return Err(err("bad_response"));
                }
                let raw = serde_json::to_vec_pretty(&result)?;
                if private_fragment(&String::from_utf8_lossy(&raw)) {
                    return Err(err("private_evidence"));
                }
                raw
            };
            atomic_new(&dest, &bytes)?;
            return Ok(
                json!({"saved":true,"digest":hash(&bytes),"bytes":bytes.len(),"more":result["more"]}),
            );
        }
        Ok(result)
    }
}
impl TeamClient {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, ConnectionState>> {
        self.0.lock().map_err(|_| err("busy"))
    }
    pub(crate) fn expire(&self) {
        if let Ok(mut state) = self.lock() {
            if state
                .waiting
                .as_ref()
                .is_some_and(|p| p.started.elapsed().as_secs() > 180)
            {
                state.waiting = None
            }
            if state
                .session
                .as_ref()
                .is_some_and(|s| s.expires_at <= chrono::Utc::now())
            {
                state.session = None;
                state.outgoing = None
            }
            if state
                .outgoing
                .as_ref()
                .is_some_and(|p| p.created.elapsed().as_secs() > 900)
            {
                state.outgoing = None
            }
        }
    }
    pub fn handle(&self, rid: &str, op: TeamOperation, host: &dyn Host) -> Result<Value> {
        if !valid_id(rid) {
            return Err(err("missing_request_id"));
        }
        self.expire();
        match op {
            TeamOperation::Begin { server } => {
                let (pending, summary) = PendingLogin::begin(&server, rid)?;
                let mut state = self.lock()?;
                if state.active.is_some() || state.session.is_some() {
                    return Err(err("busy"));
                }
                state.waiting = Some(pending);
                Ok(summary)
            }
            TeamOperation::Cancel { ticket } => {
                let mut state = self.lock()?;
                if state.waiting.as_ref().is_some_and(|v| v.ticket == ticket) {
                    state.waiting = None
                }
                if let Some((id, flag)) = &state.active
                    && *id == ticket
                {
                    flag.store(true, Ordering::Release)
                }
                Ok(json!(true))
            }
            TeamOperation::Login { ticket } => {
                let pending = {
                    let mut state = self.lock()?;
                    let p = state
                        .waiting
                        .take_if(|p| p.ticket == ticket)
                        .ok_or_else(|| err("login_expired"))?;
                    state.active = Some((ticket, p.cancel.clone()));
                    p
                };
                let result = pending.exchange(host, rid);
                let mut state = self.lock()?;
                let cancelled = state
                    .active
                    .take()
                    .is_none_or(|(_, v)| v.load(Ordering::Acquire));
                let (session, response) = result?;
                if cancelled {
                    drop(state);
                    let _ = session.send(
                        None,
                        &["auth", "logout"],
                        Some(&Uuid::new_v4().to_string()),
                        json!({}),
                    );
                    return Err(err("cancelled"));
                }
                state.session = Some(Arc::new(session));
                Ok(response)
            }
            TeamOperation::Logout => {
                let session = {
                    let mut state = self.lock()?;
                    state.outgoing = None;
                    state.session.take()
                };
                if let Some(s) = session {
                    s.send(None, &["auth", "logout"], Some(rid), json!({}))
                } else {
                    Ok(json!({"logged_out":true}))
                }
            }
            _ => {
                let session = self
                    .lock()?
                    .session
                    .clone()
                    .ok_or_else(|| err("login_required"))?;
                let res = match op {
                    TeamOperation::Workspaces => {
                        session.send(None, &["workspaces"], None, json!({}))
                    }
                    TeamOperation::Api {
                        team,
                        action,
                        id,
                        payload,
                    } => session.api(team, &action, &id, payload, rid, host),
                    TeamOperation::Prepare { team, options } => {
                        let (pending, info) = Outgoing::prepare(team, *options, host)?;
                        let mut state = self.lock()?;
                        if !state
                            .session
                            .as_ref()
                            .is_some_and(|v| Arc::ptr_eq(&session, v))
                        {
                            return Err(err("login_required"));
                        }
                        state.outgoing = Some(pending);
                        Ok(info)
                    }
                    TeamOperation::Upload {
                        team,
                        preview,
                        digest,
                    } => {
                        let data = self
                            .lock()?
                            .outgoing
                            .as_ref()
                            .ok_or_else(|| err("preview_changed"))?
                            .checked(team, preview, &digest)?;
                        let received =
                            session.send(Some(team), &["imports", "preview"], Some(rid), data)?;
                        if received["hash"] != digest {
                            return Err(err("preview_changed"));
                        }
                        self.lock()?.outgoing.take_if(|p| p.id == preview);
                        Ok(received)
                    }
                    _ => unreachable!(),
                };
                let mut state = self.lock()?;
                if !state
                    .session
                    .as_ref()
                    .is_some_and(|s| Arc::ptr_eq(s, &session))
                {
                    return Err(err("login_required"));
                }
                if res.as_ref().is_err_and(|e| e.code == "login_required") {
                    state.session = None;
                    state.outgoing = None
                }
                res
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_loopback_callback_is_bound_to_exact_origin_path_and_state() {
        let target = "http://127.0.0.1:58249/callback";
        let good = "GET /callback?state=one&code=code123 HTTP/1.1\r\nHost: 127.0.0.1:58249\r\n\r\n";
        assert_eq!(code_from_callback(good, target, "one").unwrap(), "code123");
        for (from, to) in [
            ("GET", "POST"),
            ("one", "two"),
            ("state=", "state=one&state="),
            ("code=", "error=x&code="),
            ("58249", "58250"),
            ("/callback", "/other"),
        ] {
            assert!(code_from_callback(&good.replace(from, to), target, "one").is_none())
        }
        for u in [
            "http://localhost",
            "http://team.invalid",
            "https://user@team.invalid",
            "file:///etc",
            "http://192.0.2.42",
        ] {
            assert!(endpoint(u, true).is_err())
        }
        assert!(endpoint("http://127.0.0.1:8000", false).is_err());
        assert!(endpoint("https://team.invalid", false).is_ok())
    }
}
