#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod selfcheck;
use argus_application::*;
use std::{path::PathBuf, sync::Arc};
use tauri::{Manager, State};

struct Native;
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn key_entry(workspace: &str) -> Result<keyring::Entry> {
    keyring::Entry::new("io.github.flamingoff.argus.openai", workspace)
        .map_err(|_| err("credential_unavailable"))
}
impl Host for Native {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn api_key(&self, workspace: &str) -> Result<zeroize::Zeroizing<String>> {
        key_entry(workspace)?
            .get_password()
            .map(zeroize::Zeroizing::new)
            .map_err(|_| err("credential_missing"))
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn import_key(&self, workspace: &str) -> Result<()> {
        let file = self.choose_file("credential")?;
        let bytes = zeroize::Zeroizing::new(read_selected(&file, 2048)?);
        let key = std::str::from_utf8(&bytes)
            .map_err(|_| err("invalid_credential"))?
            .trim();
        if !key.starts_with("sk-") || key.len() < 16 || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(err("invalid_credential"));
        }
        key_entry(workspace)?
            .set_password(key)
            .map_err(|_| err("credential_unavailable"))
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn clear_key(&self, workspace: &str) -> Result<()> {
        match key_entry(workspace)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            _ => Err(err("credential_unavailable")),
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn clear_key(&self, _workspace: &str) -> Result<()> {
        Ok(())
    }
    fn choose_file(&self, _format: &str) -> Result<PathBuf> {
        rfd::FileDialog::new()
            .pick_file()
            .ok_or_else(|| err("cancelled"))
    }
    fn choose_folder(&self) -> Result<PathBuf> {
        rfd::FileDialog::new()
            .pick_folder()
            .ok_or_else(|| err("cancelled"))
    }
    fn save_as(&self, suggested: &str) -> Result<PathBuf> {
        rfd::FileDialog::new()
            .set_file_name(suggested)
            .save_file()
            .ok_or_else(|| err("cancelled"))
    }
    fn open_link(&self, url: &str) -> Result<()> {
        webbrowser::open(url).map_err(|_| err("open_failed"))
    }
}

#[tauri::command]
async fn request(
    window: tauri::Window,
    state: State<'_, Arc<Desktop>>,
    input: Request,
) -> Result<serde_json::Value> {
    if window.label() != "main" {
        return Err(err("access_denied"));
    }
    let app = state.inner().clone();
    let diagnostic = window.try_state::<selfcheck::SelfCheck>();
    let slot = diagnostic.as_ref().and_then(|d| d.begin(&input.command));
    let result = tauri::async_runtime::spawn_blocking(move || app.execute(input))
        .await
        .map_err(|_| err("interrupted"))?;
    if let (Some(log), Some(slot)) = (diagnostic, slot) {
        log.finish(slot, &result);
    }
    result
}
fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--argus-pdf")) {
        pdf_worker();
        return;
    }
    let check =
        if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--offline-check")) {
            let Some(run) = std::env::args_os()
                .nth(2)
                .and_then(|v| v.to_str().and_then(|s| uuid::Uuid::parse_str(s).ok()))
            else {
                std::process::exit(2);
            };
            Some(run)
        } else {
            None
        };
    let builder = tauri::Builder::default().setup(move |app| {
        if let Some(run) = check {
            return selfcheck::install(app, run);
        }
        let root = WorkspaceRoot::new(&app.path().app_data_dir()?)?;
        let desktop = Arc::new(Desktop::new(root, Arc::new(Native)));
        app.manage(desktop.clone());
        std::thread::spawn(move || {
            loop {
                let _ = desktop.tick();
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
        });
        Ok(())
    });
    let builder = if check.is_some() {
        builder
            .on_page_load(selfcheck::loaded)
            .invoke_handler(tauri::generate_handler![
                request,
                selfcheck::finish_install_check
            ])
    } else {
        builder.invoke_handler(tauri::generate_handler![request])
    };
    builder
        .build(tauri::generate_context!())
        .expect("Argus could not initialize the desktop runtime")
        .run(|handle, event| {
            if matches!(event, tauri::RunEvent::Exit)
                && let Some(desktop) = handle.try_state::<Arc<Desktop>>()
            {
                let _ = desktop.shutdown();
            }
        });
}
