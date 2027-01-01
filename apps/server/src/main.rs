//! The desktop never listens for this service. Run it next to a private PostgreSQL instance.
use argus_server::*;

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 1
        || !matches!(
            args[0].as_str(),
            "serve" | "migrate" | "init" | "verify" | "healthcheck"
        )
    {
        eprintln!("Usage: argus-server serve|migrate|init|verify|healthcheck");
        return std::process::ExitCode::FAILURE;
    }
    match run(&args[0]).await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Argus error {} ({})", e.reason(), e.trace());
            std::process::ExitCode::FAILURE
        }
    }
}
