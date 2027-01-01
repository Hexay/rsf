//! `rsf-server +rsf.map <path> [+server.port 28015] [+rsf.auth steam|dev] …` — see
//! docs/server/SERVER.md. Runs until Ctrl+C or SIGTERM.

use std::process::ExitCode;

use rsf_server::conn::auth::{Auth, AuthKind, DevAuth};
use rsf_server::{RunningServer, ServerConfig};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::prelude::*;

fn main() -> ExitCode {
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .with(tracing_subscriber::fmt::layer())
        .with(rsf_server::rcon::log::Layer)
        .init();
    let mut cfg = match rsf_server::config::boot::init_config(std::env::args().skip(1).collect()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("rsf-server: {e}");
            return ExitCode::from(2);
        }
    };
    rsf_server::item_physics::live_physx::off_if_unusable(&mut cfg);
    let auth = match provider(&cfg) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("rsf-server: {e}");
            return ExitCode::FAILURE;
        }
    };
    match RunningServer::spawn(cfg, auth)
        .map(RunningServer::with_stdin_console)
        .and_then(RunningServer::run_until_stopped)
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rsf-server: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Before `RunningServer::spawn`: Steam's init sets environment variables (single-threaded only).
fn provider(cfg: &ServerConfig) -> Result<Box<dyn Auth>, String> {
    match cfg.auth.kind {
        AuthKind::Dev => {
            tracing::warn!("auth: dev (SteamIDs are trusted; local use only)");
            Ok(Box::new(DevAuth::default()))
        }
        #[cfg(feature = "steam")]
        AuthKind::Steam => {
            let version = rsf_net::PROTOCOL.to_string();
            Ok(Box::new(rsf_server::conn::auth::steam::SteamAuth::init(cfg.bind, &version)?))
        }
        #[cfg(not(feature = "steam"))]
        AuthKind::Steam => {
            Err("built without the `steam` feature: rebuild with it or pass `+rsf.auth dev`".into())
        }
    }
}
