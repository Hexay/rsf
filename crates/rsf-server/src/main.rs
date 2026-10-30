//! `rsf-server +rsf.map <path> [+server.port 28015] [+server.tickrate 10] …` — see
//! docs/server/SERVER.md. Runs until Ctrl+C.

use std::process::ExitCode;

use rsf_server::conn::auth::DevAuth;
use rsf_server::{RunningServer, ServerConfig};
use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    let cfg = match ServerConfig::from_args(std::env::args().skip(1)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("rsf-server: {e}");
            return ExitCode::from(2);
        }
    };
    tracing::warn!("auth: dev (SteamIDs are trusted; local use only)");
    match RunningServer::spawn(cfg, Box::new(DevAuth::default()))
        .map(RunningServer::with_stdin_console)
        .and_then(RunningServer::run_until_ctrl_c)
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rsf-server: {e}");
            ExitCode::FAILURE
        }
    }
}
