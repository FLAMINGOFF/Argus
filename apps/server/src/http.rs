use super::*;
use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State, rejection::BytesRejection},
    http::{HeaderMap, HeaderValue, Method, Uri},
    routing::any,
};
use team::Scope;

pub(crate) fn router(app: App) -> Router {
    Router::new()
        .fallback(any(endpoint))
        .layer(DefaultBodyLimit::max(8 * 1024 * 1024))
        .with_state(app)
}
async fn endpoint(
    State(app): State<App>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: std::result::Result<Bytes, BytesRejection>,
) -> Response {
    let outcome = route(&app, method, uri, headers, body).await;
    let mut res = outcome.map(Json).into_response();
    for (key, v) in [
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        (
            "content-security-policy",
            "default-src 'none'; frame-ancestors 'none'",
        ),
    ] {
        res.headers_mut().insert(key, HeaderValue::from_static(v));
    }
    res
}
async fn route(
    app: &App,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: std::result::Result<Bytes, BytesRejection>,
) -> Result<Value> {
    let body = body.map_err(|_| fault(413, "file_too_large"))?;
    if headers.contains_key("origin") {
        return Err(denied());
    }
    if uri.path() == "/v1/health" && method == Method::GET {
        app.pool
            .get()
            .await?
            .query_one("SELECT 1 FROM argus_meta WHERE schema_version=1", &[])
            .await?;
        return Ok(json!({"status":"ok","schema":1,"version":env!("CARGO_PKG_VERSION")}));
    }
    let write = method == Method::POST;
    let path = uri.path().strip_prefix("/v1/").ok_or_else(missing)?;
    let query = uri.query().unwrap_or("");
    if path.len() > 1536 || query.len() > 8192 {
        return Err(bad("invalid_query"));
    }
    let mut payload = if write {
        if !query.is_empty() {
            return Err(bad("invalid_query"));
        }
        if headers
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split(';').next())
            != Some("application/json")
        {
            return Err(fault(415, "json_required"));
        }
        serde_json::from_slice::<Value>(&body).map_err(|_| bad("invalid_json"))?
    } else {
        json!({})
    };
    let request = if write {
        payload
            .as_object_mut()
            .and_then(|v| v.remove("request_id"))
            .and_then(|v| v.as_str().map(str::to_owned))
            .filter(|s| valid_id(s))
            .ok_or_else(|| bad("missing_request_id"))?
    } else {
        String::new()
    };
    match path {
        "auth/challenge" if write => return app.challenge(&request, payload).await,
        "auth/session" if write => return app.login(payload).await,
        _ => {}
    }
    let bearer = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .filter(|v| v.len() == 43)
        .ok_or_else(unauthorized)?;
    let session = hash(bearer);
    let mut client = app.pool.get().await?;
    let tx = client.transaction().await?;
    tx.batch_execute("SET LOCAL statement_timeout='25s'; SET LOCAL lock_timeout='8s'")
        .await?;
    let actor = current(&tx, &session, path == "auth/logout").await?;
    if path == "workspaces" && method == Method::GET {
        let items:Vec<Value>=tx.query("SELECT w.id,w.name,m.role,m.admin,m.can_export FROM argus_member m INNER JOIN argus_workspace w ON w.id=m.ws WHERE active AND subject=$1 AND m.reauth_after <= (SELECT issued_at FROM argus_session WHERE digest=$2) ORDER BY w.name,w.id FOR SHARE OF m",&[&actor,&session]).await?
            .into_iter().map(|r|json!({"id":r.get::<_,Uuid>(0),"name":r.get::<_,String>(1),"role":r.get::<_,String>(2),"admin":r.get::<_,bool>(3),"can_export":r.get::<_,bool>(4)})).collect();
        tx.commit().await?;
        return Ok(json!({"items":items}));
    }
    if path == "auth/logout" && write {
        tx.execute(
            "UPDATE argus_session SET revoked=true WHERE digest=$1",
            &[&session],
        )
        .await?;
        audit_login(&tx, &actor, "logout", "ok").await?;
        tx.commit().await?;
        return Ok(json!({"logged_out":true}));
    }
    let ws = headers
        .get("x-argus-workspace")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(denied)?;
    let mut parts = vec![];
    for part in path.split('/') {
        let s = percent_encoding::percent_decode_str(part)
            .decode_utf8()
            .map_err(|_| bad("invalid_id"))?;
        if !valid_id(&s) || matches!(s.as_ref(), "." | "..") {
            return Err(bad("invalid_id"));
        }
        parts.push(s)
    }
    let segments: Vec<_> = parts.iter().map(|s| s.as_ref()).collect();
    let (op, id) = match (method.as_str(), segments.as_slice()) {
        ("GET", ["events"]) => ("events", ""),
        ("GET", ["events", id]) => ("events.detail", *id),
        ("GET", ["events", id, "diff"]) => ("events.diff", *id),
        ("GET", ["evidence", id]) => ("evidence", *id),
        ("GET", ["tasks"]) => ("tasks", ""),
        ("GET", ["tasks", id]) => ("tasks.detail", *id),
        ("POST", ["tasks", id, "transition"]) => ("tasks.transition", *id),
        ("POST", ["notes"]) => ("notes", ""),
        ("GET", ["graph"]) => ("graph", ""),
        ("POST", ["imports", "preview"]) => ("imports.preview", ""),
        ("POST", ["imports", "commit"]) => ("imports.commit", ""),
        ("POST", ["analysis"]) => ("analysis", ""),
        ("POST", ["reports"]) => ("reports.create", ""),
        ("GET", ["reports"]) => ("reports", ""),
        ("GET", ["reports", id]) => ("reports.detail", *id),
        ("POST", ["reports", id, "export"]) => ("reports.export", *id),
        ("GET", ["members"]) => ("members.list", ""),
        ("POST", ["members"]) => ("members", ""),
        ("GET", ["audit"]) => ("audit", ""),
        ("POST", ["audit", "export"]) => ("audit.export", ""),
        ("GET", ["budget"]) => ("budget.read", ""),
        ("POST", ["budget"]) => ("budget", ""),
        ("GET", ["sources"]) => ("sources", ""),
        ("POST", ["sources", id]) => ("sources.configure", *id),
        ("POST", ["sources", id, "sync"]) => ("sources.sync", *id),
        ("GET", ["jobs"]) => ("jobs", ""),
        ("GET", ["jobs", id]) => ("jobs.detail", *id),
        ("POST", ["jobs", id, "cancel"]) => ("jobs.cancel", *id),
        ("POST", ["jobs", id, "retry"]) => ("jobs.retry", *id),
        (_, ["audit", ..]) => ("audit.mutate", ""),
        _ => return Err(missing()),
    };
    let resource = if !id.is_empty() {
        id
    } else {
        ["subject", "preview_id", "reference", "snapshot_id"]
            .iter()
            .find_map(|k| payload.get(k)?.as_str())
            .unwrap_or(op)
    }
    .to_owned();
    // Lock in a fixed order. Revocation, import, report and review commits are
    // serialized within a workspace. No network I/O while holding this lock.
    let scope = Scope::authorize(&tx, ws, &actor, &session, write, op).await;
    let scope = match scope {
        Ok(scope) => scope,
        Err(e) => {
            audit(&tx, Some(ws), &actor, op, &resource, e.reason()).await?;
            tx.commit().await?;
            return Err(e);
        }
    };
    tx.batch_execute("SAVEPOINT business").await?;
    let digest = hash(serde_json::to_vec(&(op, id, &payload)).expect("JSON payload"));
    let result=async{
        if write&&let Some(r)=tx.query_opt("SELECT digest,body FROM argus_receipt WHERE ws=$1 AND subject=$2 AND request=$3",&[&ws,&actor,&request]).await?{
            if r.get::<_,String>(0)!=digest{return Err(conflict("request_conflict"))}
            let mut receipt: Value = r.get(1);
            if op=="reports.export"{scope.report(id,true).await?;}
            if op=="imports.preview" {
                let preview_id:Uuid=parse(receipt["id"].clone())?;
                let mut summary:Value=tx.query_opt("SELECT summary FROM argus_preview WHERE ws=$1 AND subject=$2 AND id=$3 AND expires_at>now()",
                    &[&ws,&actor,&preview_id]).await?.ok_or_else(||conflict("preview_expired"))?.get(0);
                summary["audit_id"]=receipt["audit_id"].take();
                receipt=summary;
            }
            return Ok((receipt,true))
        }
        let data=scope.dispatch(op,id,&request,payload,query).await?;
        if !tx.query_one("SELECT expires_at>clock_timestamp() FROM argus_session WHERE digest=$1",&[&session]).await?.get::<_,bool>(0){return Err(unauthorized())}
        Ok((data,false))
    }.await;
    match result {
        Ok((mut output, repeat)) => {
            if write && !repeat {
                let trace = audit(&tx, Some(ws), &actor, op, &resource, "ok").await?;
                output["audit_id"] = json!(trace);
                let stored = if op == "imports.preview" {
                    json!({"id":output["id"],"audit_id":trace})
                } else {
                    output.clone()
                };
                tx.execute("INSERT INTO argus_receipt(ws,subject,request,digest,body) VALUES($1,$2,$3,$4,$5)",
                    &[&ws,&actor,&request,&digest,&stored]).await?;
            } else if repeat {
                audit(&tx, Some(ws), &actor, op, &resource, "duplicate").await?;
            }
            tx.commit().await?;
            Ok(output)
        }
        Err(e) => {
            tx.batch_execute("ROLLBACK TO SAVEPOINT business").await?;
            audit(&tx, Some(ws), &actor, op, &resource, e.reason()).await?;
            tx.commit().await?;
            Err(e)
        }
    }
}
