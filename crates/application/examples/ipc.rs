//! Test-only standard input driver. No sockets and no filesystem access via IPC.
use argus_application::*;
use std::{
    io::{self, BufRead},
    sync::Arc,
};
struct Headless;
impl Host for Headless {}
fn main() {
    let dir = tempfile::tempdir().unwrap();
    let app = Desktop::new(WorkspaceRoot::new(dir.path()).unwrap(), Arc::new(Headless));
    let input = io::stdin();
    for line in input.lock().lines().map_while(std::result::Result::ok) {
        let result: Result<serde_json::Value> = serde_json::from_str::<Request>(&line)
            .map_err(Error::from)
            .and_then(|r| app.execute(r));
        println!("{}", serde_json::to_string(&result).unwrap());
    }
}
