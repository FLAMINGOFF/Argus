//! Opt-in native installation check. All data stays inside a disposable profile.
//! The normal handler does not register the completion command or inject scripts.
use argus_application::*;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::{Manager, State, webview::PageLoadEvent};
use uuid::Uuid;

struct Isolated(PathBuf);
impl Host for Isolated {
    fn save_as(&self, suggested: &str) -> Result<PathBuf> {
        if !suggested.starts_with("Argus-")
            || !suggested.ends_with(".pdf")
            || suggested.contains(['/', '\\', ':'])
            || Path::new(suggested).components().count() != 1
        {
            return Err(err("access_denied"));
        }
        Ok(self.0.join(suggested))
    }
}
pub(super) struct SelfCheck {
    root: PathBuf,
    second: bool,
    started: std::time::Instant,
    // Only the optional isolated profile has this record. Never capture
    // arguments, URLs, local paths, messages, IDs, evidence or return values.
    calls: Mutex<Vec<(&'static str, &'static str)>>,
}

impl SelfCheck {
    pub(super) fn begin(&self, command: &Command) -> Option<usize> {
        let label = match command {
            Command::Home => "home",
            Command::Events { .. } => "events",
            Command::Detail { .. } => "detail",
            Command::ReportIndex { .. } => "report_index",
            Command::Generate { .. } => "generate",
            Command::Report { .. } => "report",
            Command::Publication { .. } => "publication",
            Command::ExportReport { .. } => "export_report",
            Command::Artifacts => "artifacts",
            _ => "other",
        };
        let mut calls = self.calls.lock().ok()?;
        let slot = calls.len();
        if slot >= 96 {
            return None;
        }
        calls.push((label, "running"));
        Some(slot)
    }
    pub(super) fn finish(&self, slot: usize, result: &Result<serde_json::Value>) {
        let status = match result.as_ref().err().map(|e| e.code.as_str()) {
            None => "ok",
            Some("busy") => "busy",
            Some("storage") => "storage",
            Some("io") => "io",
            Some("not_found") => "not_found",
            Some("access_denied") => "access_denied",
            Some("invalid_workspace") => "invalid_workspace",
            Some("missing_workspace") => "missing_workspace",
            Some("interrupted") => "interrupted",
            Some("unknown_reference") => "unknown_reference",
            Some("workspace_mismatch") => "workspace_mismatch",
            Some(_) => "other_error",
        };
        if let Ok(mut calls) = self.calls.lock()
            && let Some(row) = calls.get_mut(slot)
        {
            row.1 = status;
        }
    }
}

pub(super) fn install(
    app: &tauri::App,
    run: Uuid,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let parent = app.path().app_data_dir()?.join("install-checks");
    fs::create_dir_all(&parent)?;
    if parent.is_symlink() {
        return Err("unsafe test folder".into());
    }
    let root = parent.join(run.to_string());
    let second = root.exists();
    if second {
        if root.is_symlink()
            || !root.is_dir()
            || !root.join("first.json").is_file()
            || root.join("reopen.json").exists()
        {
            return Err("choose a new check identifier".into());
        }
    } else {
        fs::create_dir(&root)?;
    }
    let workspace = WorkspaceRoot::new(&root)?;
    if second && !workspace.list()?.iter().any(|w| w.demo) {
        return Err("missing demo".into());
    }
    app.manage(Arc::new(Desktop::new(
        workspace,
        Arc::new(Isolated(root.clone())),
    )));
    app.manage(SelfCheck {
        root,
        second,
        started: std::time::Instant::now(),
        calls: Mutex::default(),
    });
    Ok(())
}

pub(super) fn loaded(webview: &tauri::Webview, load: &tauri::webview::PageLoadPayload<'_>) {
    if webview.label() == "main" && load.event() == PageLoadEvent::Finished {
        let script = include_str!("selfcheck.js");
        let second = webview.state::<SelfCheck>().second;
        if webview
            .eval(format!(
                "(()=>{{{script}\nreturn runInstallationCheck({second});}})()"
            ))
            .is_err()
        {
            webview.app_handle().exit(2);
        }
    }
}

#[tauri::command]
pub(super) fn finish_install_check(
    app: tauri::AppHandle,
    state: State<'_, SelfCheck>,
    step: u8,
    probe: u8,
    signals: u16,
) {
    let success = step == 9;
    let name = if state.second {
        "reopen.json"
    } else {
        "first.json"
    };
    let calls = state.calls.lock().map(|x| x.clone()).unwrap_or_default();
    let record = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"), "reopen": state.second,
        "step": step, "probe": probe, "elapsed_ms": state.started.elapsed().as_millis(),
        "arch": std::env::consts::ARCH, "os": std::env::consts::OS,
        "signals": signals, "ipc": calls,
    });
    let saved = atomic_new(&state.root.join(name), record.to_string().as_bytes());
    app.exit(if success && saved.is_ok() { 0 } else { 1 });
}
