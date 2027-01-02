//! Restricted desktop command surface shared by Tauri and the test driver.
use crate::*;
use argus_domain::Decision;
use chrono::Utc;
use std::path::PathBuf;
use std::sync::Arc;

pub trait Host: Send + Sync {
    /// Native clock. WebView requests have no way to override the current instant.
    fn now(&self) -> Time {
        Utc::now().fixed_offset()
    }
    fn download(&self, url: &url::Url, tag: Option<&str>) -> Result<Download> {
        Https.fetch(url, tag)
    }
    fn api_key(&self, _workspace: &str) -> Result<zeroize::Zeroizing<String>> {
        Err(err("credential_unavailable"))
    }
    fn import_key(&self, _workspace: &str) -> Result<()> {
        Err(err("credential_unavailable"))
    }
    fn clear_key(&self, _workspace: &str) -> Result<()> {
        Err(err("credential_unavailable"))
    }
    fn choose_file(&self, _format: &str) -> Result<PathBuf> {
        Err(err("native_required"))
    }
    fn choose_folder(&self) -> Result<PathBuf> {
        Err(err("native_required"))
    }
    fn save_as(&self, _suggested: &str) -> Result<PathBuf> {
        Err(err("native_required"))
    }
    fn open_link(&self, _url: &str) -> Result<()> {
        Err(err("native_required"))
    }
}
#[derive(Deserialize)]
pub struct Request {
    #[serde(default)]
    pub workspace: String,
    #[serde(default)]
    pub request_id: String,
    #[serde(default)]
    pub as_of: Option<Time>,
    #[serde(flatten)]
    pub command: Command,
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Team {
        operation: TeamOperation,
    },
    List,
    Restore {
        name: String,
        passphrase: String,
    },
    Backup {
        passphrase: String,
    },
    DeleteWorkspace {
        confirmation: String,
    },
    DiagnosticCounts,
    ExportDiagnostics,
    Create {
        name: String,
        demo: bool,
    },
    Home,
    ChangeMarker,
    Metrics {
        days: u32,
    },
    Inbox {
        cursor: Option<String>,
    },
    MarkRead {
        keys: Vec<String>,
    },
    EventSources,
    Events {
        query: Query,
    },
    Detail {
        id: String,
        #[serde(default)]
        current_rules: bool,
    },
    Tasks {
        #[serde(default)]
        filter: String,
        #[serde(default)]
        offset: usize,
        #[serde(default)]
        state: String,
    },
    Coverage,
    Crosscheck {
        event_id: String,
    },
    ResolveEvent {
        event_id: String,
    },
    Regroup {
        change: Regroup,
    },
    Policies,
    SetPolicy {
        edit: PolicyEdit,
    },
    Compare {
        span: Interval,
    },
    AddDifference {
        span: Interval,
        report_id: String,
    },
    Graph {
        query: GraphQuery,
    },
    Snapshots {
        #[serde(default)]
        offset: usize,
    },
    Inventory {
        #[serde(default)]
        snapshot: String,
        #[serde(default)]
        filter: String,
        #[serde(default)]
        offset: usize,
    },
    ImportPreview {
        options: ImportOptions,
    },
    ImportStatus {
        preview_id: String,
    },
    CancelImport {
        preview_id: String,
        attempt: String,
    },
    ImportCommit {
        preview_id: String,
        hash: String,
    },
    ExportIssues {
        issues: Vec<Issue>,
    },
    SavePreferences {
        preferences: Preferences,
    },
    SaveView {
        name: String,
        query: Option<Query>,
    },
    Note {
        event_id: String,
        reference: String,
        text: String,
        kind: String,
    },
    Decide {
        decision: Decision,
    },
    ConfigureSource {
        config: Source,
    },
    Sources,
    Sync {
        source: String,
    },
    Rebuild,
    Cancel {
        job: String,
    },
    Study {
        id: String,
    },
    Studies {
        #[serde(default)]
        q: String,
        #[serde(default)]
        favorites: bool,
        #[serde(default)]
        offset: usize,
    },
    Uses {
        reference: String,
    },
    Restrict {
        reference: String,
        block_ai: bool,
        block_copy: bool,
    },
    TracePreview {
        references: Vec<String>,
    },
    TraceExport {
        references: Vec<String>,
        fingerprint: String,
        verified: bool,
    },
    ArchivePreview {
        reference: String,
    },
    ArchiveFolder,
    ArchiveGrant {
        revoke: bool,
    },
    Archive {
        reference: String,
        fingerprint: String,
    },
    Artifacts,
    Publication {
        id: String,
    },
    ExportReport {
        id: String,
        format: Format,
        fingerprint: String,
    },
    ReportIndex {
        cursor: Option<String>,
    },
    Report {
        id: String,
    },
    Reports,
    Generate {
        kind: ReportKind,
        at: Option<Time>,
    },
    Models,
    ModelConfig {
        config: ModelConfig,
    },
    ModelProbe,
    Credential {
        clear: bool,
    },
    AnalysisPreview {
        args: AnalysisArgs,
    },
    Analyze {
        args: AnalysisArgs,
        preview_key: String,
    },
    Analyses {
        event_id: String,
        selected: Option<String>,
    },
    CitedExcerpt {
        run: String,
        reference: String,
    },
    Reconcile {
        id: String,
        amount: u64,
    },
    Diagnostics,
    Notifications,
    OpenSource {
        reference: String,
    },
    OpenDirectoryLink {
        source: String,
    },
}
impl Command {
    fn historical(&self) -> bool {
        matches!(
            self,
            Self::Events { .. }
                | Self::EventSources
                | Self::Detail { .. }
                | Self::Inventory { .. }
                | Self::Snapshots { .. }
                | Self::Coverage
                | Self::Crosscheck { .. }
                | Self::ResolveEvent { .. }
                | Self::Policies
                | Self::Compare { .. }
                | Self::Graph { .. }
                | Self::OpenSource { .. }
                | Self::Analyses { .. }
                | Self::CitedExcerpt { .. }
        )
    }
}
pub struct Desktop {
    pub root: WorkspaceRoot,
    pub host: Arc<dyn Host>,
    pub previews: Previews,
    pub archives: ArchiveFolders,
    team: TeamClient,
    worker: jobs::Worker,
    sessions: sessions::Sessions,
    lifecycle: std::sync::RwLock<()>,
}
impl Transport for Desktop {
    fn fetch(&self, url: &url::Url, tag: Option<&str>) -> Result<Download> {
        self.host.download(url, tag)
    }
}
impl Desktop {
    pub fn new(root: WorkspaceRoot, host: Arc<dyn Host>) -> Self {
        Self {
            root,
            host,
            previews: Previews::default(),
            archives: ArchiveFolders::default(),
            team: TeamClient::default(),
            worker: jobs::Worker::default(),
            sessions: sessions::Sessions::default(),
            lifecycle: std::sync::RwLock::new(()),
        }
    }
    pub fn execute(&self, request: Request) -> Result<Value> {
        let now = self.host.now();
        let Request {
            workspace,
            request_id,
            as_of,
            command,
        } = request;
        let rid = request_id.as_str();
        if as_of.is_some() && !command.historical() {
            return Err(err("read_only"));
        }
        if let Command::Team { operation } = command {
            if !workspace.is_empty() {
                return Err(err("access_denied"));
            }
            return self.team.handle(rid, operation, self.host.as_ref());
        }
        if let Command::DeleteWorkspace { confirmation } = command {
            let _guard = self.lifecycle.try_write().map_err(|_| err("busy"))?;
            if !valid_id(rid) {
                return Err(err("missing_request_id"));
            }
            self.sessions.leave(Some(&workspace))?;
            self.root
                .remove_personal(&workspace, &confirmation, self.host.as_ref())?;
            self.previews.clear(&workspace);
            self.archives.revoke(&workspace)?;
            return Ok(json!(true));
        }
        let _guard = self.lifecycle.read().map_err(|_| err("busy"))?;
        match command {
            Command::Restore { name, passphrase } => {
                let path = self.host.choose_file("backup")?;
                return Ok(json!(
                    self.root.restore(rid, &name, &path, passphrase, now)?
                ));
            }
            Command::ImportStatus { preview_id } => {
                return Ok(json!(self.previews.status(&workspace, &preview_id)?));
            }
            Command::CancelImport {
                preview_id,
                attempt,
            } => {
                if !valid_id(rid) || !valid_id(&attempt) {
                    return Err(err("missing_request_id"));
                }
                return Ok(
                    json!({"cancelled":self.previews.cancel(&workspace,&preview_id,&attempt)?}),
                );
            }
            Command::List => {
                self.sessions.leave(None)?;
                return Ok(json!(self.root.list()?));
            }
            Command::Create { name, demo } => {
                return Ok(json!(self.root.create(rid, &name, demo, now)?));
            }
            _ => {}
        }
        let mut session = self.sessions.open(&self.root, &workspace, true)?;
        let store = &mut session.store;
        let demo = store.is_demo()?;
        let now = if demo { demo_clock()? } else { now };
        let at = as_of.unwrap_or(now);
        if at > now {
            return Err(err("future_view"));
        }
        let db = &store.db;
        Ok(match command {
            Command::Metrics { days } => json!(store.metrics(days, now)?),
            Command::Inbox { cursor } => json!(store.inbox(cursor.as_deref(), now)?),
            Command::MarkRead { keys } => json!(store.mark_read(rid, &keys, now)?),
            Command::ChangeMarker => json!(db.query_row(
                "SELECT coalesce(max(seq),0) FROM audit",
                [],
                |r| r.get::<_, i64>(0)
            )?),
            Command::Home => {
                let consistent = db.unchecked_transaction()?;
                let count =
                    |sql: &str| -> Result<usize> { Ok(db.query_row(sql, [], |r| r.get(0))?) };
                let tasks:Vec<argus_domain::Task>=rows(db,
                  "SELECT body FROM task WHERE json_extract(body,'$.outstanding')
                   ORDER BY priority,json_extract(body,'$.critical') DESC,julianday(json_extract(body,'$.since')),id LIMIT 10",[])?;
                let recent: Vec<Value> = rows(
                    db,
                    "SELECT json_object('at',at,'task',json(body)) FROM assessment ORDER BY at DESC,task_id,version DESC LIMIT 25",
                    [],
                )?;
                let source_health = store.sources()?;
                let last_success = source_health.iter().filter_map(|s| s.last_success).max();
                let notifications: usize = db.query_row(
                    "SELECT count(*) FROM notification WHERE opened_at IS NULL AND at<=?",
                    [now.timestamp_micros()],
                    |r| r.get(0),
                )?;
                let view = json!({"workspace":workspace,"now":now,"demo":demo,"preferences":store.preferences()?,
                    "marker":count("SELECT coalesce(max(seq),0) FROM audit")?,
                    "events":count("SELECT count(*) FROM event_view")?,
                    "components":count("SELECT count(DISTINCT component_key) FROM component")?,
                    "snapshots":count("SELECT count(*) FROM snapshot")?,
                    "open":count("SELECT count(*) FROM task WHERE json_extract(body,'$.outstanding')")?,
                    "review":count("SELECT count(*) FROM task WHERE json_extract(body,'$.state')='needs_review'")?,
                    "verified":count("SELECT count(*) FROM task WHERE json_extract(body,'$.state')='verified'")?,
                    "reopened":count("SELECT count(*) FROM task WHERE json_extract(body,'$.state')='reopened'")?,
                    "tasks":tasks,"changes":recent,"notifications":notifications,"last_success":last_success,
                    "views":store.views()?,"failed_sources":source_health.iter().filter(|s|s.error.is_some()).count(),
                    "since":setting::<Option<Time>>(db,"created_at")?});
                consistent.commit()?;
                view
            }
            Command::EventSources => json!(store.event_sources(at, as_of.is_some())?),
            Command::Events { mut query } => {
                if as_of.is_some() {
                    query.as_of = as_of;
                }
                json!(store.events(&query, now)?)
            }
            Command::Tasks {
                filter,
                offset,
                state,
            } => json!(store.task_page(&filter, &state, offset)?),
            Command::Graph { query } => json!(store.graph(&query, as_of, now)?),
            Command::Compare { span } => json!(store.compare(&span, at)?),
            Command::AddDifference { span, report_id } => {
                json!(store.add_difference(rid, &report_id, &span, now)?)
            }
            Command::Crosscheck { event_id } => {
                json!(store.check_sources(&event_id, at, as_of.is_some())?)
            }
            Command::ResolveEvent { event_id } => json!(store.resolve_event(&event_id, at)?),
            Command::Regroup { change } => json!(store.regroup(rid, change, now)?),
            Command::Policies => json!(store.policies(at)?),
            Command::SetPolicy { edit } => json!(store.set_policy(rid, edit, now)?),
            Command::Coverage => {
                let status:Vec<Value>=rows(db,"WITH eco AS (
             SELECT DISTINCT r.id, r.observed, json_extract(rule.value,'$.ecosystem') name FROM revision r, json_each(r.body,'$.rules') rule WHERE r.source='osv' AND r.observed<=?1)
             SELECT json_object('ecosystem',name,'count',count(*),'last',max(observed),'stale',json(max(observed)<?2 AND 1)) FROM eco GROUP BY name ORDER BY name",
             params![at.timestamp_micros(),at.timestamp_micros()-7*86_400_000_000i64])?;
                json!(status)
            }
            Command::Snapshots { offset } => store.snapshots(at, offset)?,
            Command::Detail { id, current_rules } => {
                // Use one WAL snapshot for the evidence, task and model queries.
                // A concurrent import must not change the view between reads.
                let consistent = db.unchecked_transaction()?;
                let mut detail = json!(store.detail(&id, at, current_rules)?);
                // The model_scope index covers this check. Do not transfer the history
                // unless there is a run visible at this exact observation time.
                let has_analyses: bool = db
                    .prepare_cached(
                        "SELECT EXISTS(SELECT 1 FROM model_run WHERE event_id=? AND at<=?)",
                    )?
                    .query_row(params![id, at.timestamp_micros()], |r| r.get(0))?;
                detail["has_analyses"] = json!(has_analyses);
                // Browsing evidence needs only the selector labels. The settings page
                // still checks the OS keychain and loads the full budget separately.
                if as_of.is_none() {
                    detail["model_options"] = json!(store.model_config().ok().map(|c| json!({
                        "mode": c.mode, "local": c.local, "review": c.review, "cloud": c.cloud
                    })));
                }
                consistent.commit()?;
                detail
            }
            Command::Inventory {
                filter,
                offset,
                snapshot,
            } => json!(store.inventory_page(at, &filter, offset, &snapshot)?),
            Command::ImportPreview { options } => {
                let path = if options.input.is_none() {
                    Some(self.host.choose_file(&options.format)?)
                } else {
                    None
                };
                json!(self.previews.preview(store, &options, path, now)?)
            }

            Command::ImportCommit { preview_id, hash } => {
                json!(self.previews.commit(store, rid, &preview_id, &hash, now)?)
            }
            Command::ExportIssues { issues } => {
                let file = self.host.save_as("Argus-issues.csv")?;
                atomic_new(&file, &issues_csv(&issues)?)?;
                json!({"saved":true})
            }
            Command::SavePreferences { preferences } => {
                json!(store.save_preferences(rid, preferences, now)?)
            }
            Command::SaveView { name, query } => store.save_view(rid, &name, query, now)?,
            Command::Decide { mut decision } => {
                decision.request_id = rid.to_owned();
                json!(store.decide(decision, now)?)
            }
            Command::Note {
                event_id,
                reference,
                text,
                kind,
            } => store.note(rid, &event_id, &reference, &text, &kind, now)?,
            Command::Sources => json!(store.sources()?),
            Command::ConfigureSource { config } => json!(store.configure_source(rid, config, now)?),
            Command::Sync { source } => {
                json!(store.sync_for(rid, &source, now, self, &self.worker)?)
            }
            Command::Cancel { job } => store.cancel(rid, &job, now)?,
            Command::Rebuild => json!({"events":store.rebuild(rid,now)?}),
            Command::Study { id } => store.study(&id, at)?,
            Command::Studies {
                q,
                favorites,
                offset,
            } => json!(store.studies(&q, favorites, offset)?),
            Command::Uses { reference } => json!(store.uses(&reference)?),
            Command::Restrict {
                reference,
                block_ai,
                block_copy,
            } => json!(store.restrict(rid, &reference, block_ai, block_copy, now)?),
            Command::TracePreview { references } => json!(store.trace_preview(&references, now)?),
            Command::TraceExport {
                references,
                fingerprint,
                verified,
            } => {
                if !verified {
                    return Err(err("confirmation_required"));
                }
                let dir = self.host.choose_folder()?;
                json!(store.export_trace(rid, &references, &fingerprint, &dir, now)?)
            }
            Command::ArchivePreview { reference } => json!(store.archive_preview(&reference)?),
            Command::ArchiveFolder => json!(self.archives.label(&workspace)?),
            Command::ArchiveGrant { revoke } => {
                if revoke {
                    self.archives.revoke(&workspace)?;
                } else {
                    let path = self.host.choose_folder()?;
                    self.archives.allow(&workspace, &path)?;
                }
                audit(
                    db,
                    now,
                    "archive_folder",
                    "aether",
                    if revoke { "revoked" } else { "granted" },
                )?;
                json!(self.archives.label(&workspace)?)
            }
            Command::Archive {
                reference,
                fingerprint,
            } => json!(store.archive_paper(rid, &reference, &fingerprint, now, &self.archives)?),
            Command::Artifacts => json!(store.artifacts()?),
            Command::Publication { id } => json!(store.publication(&id)?),
            Command::ExportReport {
                id,
                format,
                fingerprint,
            } => json!(store.export_report(
                rid,
                &id,
                format,
                &fingerprint,
                now,
                self.host.as_ref()
            )?),
            Command::ReportIndex { cursor } => json!(store.report_index(cursor.as_deref())?),
            Command::Report { id } => json!(store.report(&id)?),
            Command::Reports => json!(store.reports()?),
            Command::Generate { kind, at } => {
                json!(store.generate(rid, kind, at.unwrap_or(now), now)?)
            }
            Command::Models => {
                json!({"config":store.model_config()?,"budget":store.budget(now)?,"credential":self.host.api_key(&workspace).is_ok()})
            }
            Command::ModelConfig { config } => json!(store.configure_models(rid, config, now)?),
            Command::Credential { clear } => {
                if demo {
                    return Err(err("access_denied"));
                }
                if clear {
                    self.host.clear_key(&workspace)?
                } else {
                    self.host.import_key(&workspace)?
                }
                json!(true)
            }
            Command::ModelProbe => json!(probe_local(&store.model_config()?)?),
            Command::AnalysisPreview { args } => json!(store.plan(&args, now)?),
            Command::Analyze { args, preview_key } => json!(store.analyze(
                rid,
                &args,
                &preview_key,
                now,
                &ModelHttp {
                    host: self.host.as_ref(),
                    workspace: &workspace
                }
            )?),
            Command::CitedExcerpt { run, reference } => {
                json!(store.cited_excerpt(&run, &reference, at)?)
            }
            Command::Analyses { event_id, selected } => {
                json!(store.history_with_selected(&event_id, at, selected.as_deref())?)
            }
            Command::Reconcile { id, amount } => store.reconcile(rid, &id, amount, now)?,
            Command::Backup { passphrase } => {
                let path = self
                    .host
                    .save_as(&format!("Argus-{}.age", now.format("%Y-%m-%d")))?;
                json!(store.backup(rid, passphrase, &path, now)?)
            }
            Command::DiagnosticCounts => store.diagnostic_counts(now)?,
            Command::ExportDiagnostics => {
                if !valid_id(rid) {
                    return Err(err("missing_request_id"));
                }
                let dest = self.host.save_as("Argus-diagnostics.json")?;
                validate_extension(&dest, "json")?;
                let doc = serde_json::to_vec_pretty(&store.diagnostic_counts(now)?)?;
                once(&mut store.db, rid, "export_diagnostics", now, |tx| {
                    audit(tx, now, "diagnostics", "aggregate", "saved")?;
                    atomic_new(&dest, &doc)?;
                    Ok(json!({"digest":hash(&doc),"bytes":doc.len()}))
                })?
            }
            Command::Diagnostics => store.job_log()?,
            Command::Notifications => json!(store.notifications()?),
            Command::OpenSource { reference } => {
                if !store.preferences()?.online || demo {
                    return Err(err("offline"));
                }
                let url=db.query_row("SELECT json_extract(body,'$.url') FROM revision WHERE id=? AND observed<=?",
                    params![reference,at.timestamp_micros()],|r|r.get::<_,Option<String>>(0)).optional()?.flatten().ok_or_else(||err("not_found"))?;
                self.host.open_link(source_url(&url)?.as_str())?;
                json!(true)
            }
            Command::OpenDirectoryLink { source } => {
                if !store.preferences()?.online || demo {
                    return Err(err("offline"));
                }
                let config = store
                    .sources()?
                    .into_iter()
                    .find(|s| s.config.id == source)
                    .ok_or_else(|| err("invalid_source"))?
                    .config;
                self.host.open_link(source_url(&config.url)?.as_str())?;
                json!(true)
            }
            Command::Team { .. }
            | Command::ImportStatus { .. }
            | Command::CancelImport { .. }
            | Command::List
            | Command::Create { .. }
            | Command::Restore { .. }
            | Command::DeleteWorkspace { .. } => unreachable!(),
        })
    }
    pub fn tick(&self) -> Result<()> {
        self.worker.ready()?;
        self.team.expire();
        let mut queue = Vec::new();
        let mut first_error = None;
        {
            let _guard = self.lifecycle.read().map_err(|_| err("busy"))?;
            for w in self.root.list()?.into_iter().filter(|w| !w.demo) {
                let now = self.host.now();
                let mut session = match self.sessions.open(&self.root, &w.id, false) {
                    Ok(session) => session,
                    Err(e) => {
                        first_error.get_or_insert(e);
                        continue;
                    }
                };
                let store = &mut session.store;
                for result in [
                    store.recover_models(now).map(|_| ()),
                    store.catch_up(now).map(|_| ()),
                    store.refresh_due(now).map(|_| ()),
                ] {
                    if let Err(e) = result {
                        first_error.get_or_insert(e);
                    }
                }
                match store.due_syncs(now) {
                    Ok(items) => {
                        queue.extend(items.into_iter().map(|(job, src)| (w.id.clone(), job, src)))
                    }
                    Err(e) => {
                        first_error.get_or_insert(e);
                    }
                }
            }
        }
        // Finish all local schedules first. Bound concurrent source transfers
        // across workspaces so one slow publisher cannot starve other jobs.
        for group in queue.chunks(4) {
            self.worker.ready()?;
            std::thread::scope(|workers| {
                for (workspace, id, source) in group {
                    workers.spawn(move || {
                        if let Ok(_guard) = self.lifecycle.read()
                            && let Ok(mut session) =
                                self.sessions.open(&self.root, workspace, false)
                        {
                            let _ = session.store.sync_for(
                                id,
                                source,
                                self.host.now(),
                                self,
                                &self.worker,
                            );
                        }
                    });
                }
            });
        }
        first_error.map_or(Ok(()), Err)
    }

    /// Stop issuing work before releasing only leases owned by this instance.
    /// Other processes continue normally. A crash uses the lease timeout.
    pub fn shutdown(&self) -> Result<usize> {
        self.worker.stop();
        let _guard = self.lifecycle.read().map_err(|_| err("busy"))?;
        self.sessions.leave(None)?;
        let mut count = 0;
        let mut first_error = None;
        for w in self.root.list()?.into_iter().filter(|w| !w.demo) {
            match self
                .sessions
                .open(&self.root, &w.id, false)
                .and_then(|s| s.store.release(&self.worker, self.host.now()))
            {
                Ok(n) => count += n,
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        first_error.map_or(Ok(count), Err)
    }
}

#[cfg(test)]
mod scheduling {
    use super::*;
    struct Fixed(Time);
    impl Host for Fixed {
        fn now(&self) -> Time {
            self.0
        }
    }

    #[test]
    fn future_schema_cannot_starve_a_sibling() {
        let temp = tempfile::tempdir().unwrap();
        let at = demo_clock().unwrap();
        let first = at - chrono::Duration::days(2);
        let root = WorkspaceRoot::new(temp.path()).unwrap();
        let broken = root.create("one", "Future", false, first).unwrap();
        let ok = root
            .create("two", "Existing", false, first + chrono::Duration::hours(1))
            .unwrap();
        root.open(&broken.id)
            .unwrap()
            .db
            .execute_batch("PRAGMA user_version=999;")
            .unwrap();
        let app = Desktop::new(root, Arc::new(Fixed(at)));
        assert_eq!(app.tick().unwrap_err().code, "newer_schema");
        assert_eq!(app.root.open(&ok.id).unwrap().reports().unwrap().len(), 2);
        assert_eq!(app.shutdown().unwrap_err().code, "newer_schema");
        assert_eq!(app.tick().unwrap_err().code, "interrupted");
    }

    #[test]
    fn shutdown_releases_only_its_own_work() {
        let temp = tempfile::tempdir().unwrap();
        let at = demo_clock().unwrap();
        let root = WorkspaceRoot::new(temp.path()).unwrap();
        let w = root.create("one", "One", false, at).unwrap();
        let app = Desktop::new(root, Arc::new(Fixed(at)));
        let other = Desktop::new(app.root.clone(), Arc::new(Fixed(at)));
        let mut db = app.root.open(&w.id).unwrap();
        db.save_preferences(
            "enable",
            Preferences {
                online: true,
                ..Default::default()
            },
            at,
        )
        .unwrap();
        let mut s = catalog()[0].clone();
        s.enabled = true;
        db.configure_source("setup", s, at).unwrap();
        struct Stop<'a>(&'a Desktop, &'a Desktop);
        impl Transport for Stop<'_> {
            fn fetch(&self, _: &url::Url, _: Option<&str>) -> Result<Download> {
                assert_eq!(self.1.shutdown().unwrap(), 0);
                assert_eq!(self.0.shutdown().unwrap(), 1);
                Err(err("network"))
            }
        }
        assert_eq!(
            db.sync_for("in-flight", "kev", at, &Stop(&app, &other), &app.worker)
                .unwrap_err()
                .code,
            "lease_expired"
        );
        let job = db.job_log().unwrap()["jobs"][0].clone();
        assert_eq!(job["status"], "retry");
        assert_eq!(job["error"], "interrupted");
        assert_eq!(job["progress"], 10);
        assert_eq!(
            db.due_syncs(at).unwrap(),
            vec![("in-flight".into(), "kev".into())]
        );
    }
}
