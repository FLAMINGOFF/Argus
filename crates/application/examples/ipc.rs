//! Test-only standard input driver. No sockets and no filesystem access via IPC.
use argus_application::*;
use std::{
    io::{self, BufRead},
    sync::Arc,
};
struct Headless(std::path::PathBuf);
impl Host for Headless {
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
        Arc::new(Headless(dir.path().to_owned())),
    );
    let input = io::stdin();
    for line in input.lock().lines().map_while(std::result::Result::ok) {
        let result: Result<serde_json::Value> = serde_json::from_str::<Request>(&line)
            .map_err(Error::from)
            .and_then(|r| app.execute(r));
        println!("{}", serde_json::to_string(&result).unwrap());
    }
}
