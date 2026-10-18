//! `rsf-client join <127.0.0.1:port> [--walk M] [--idle S] [--auth steam|dev] ...`
//! Joins a loopback server, wakes, walks M metres, idles S seconds, disconnects.

use std::process::ExitCode;
use std::time::Duration;

use rsf_client::{Auth, Client, ClientOptions, DevAuth, resolve_target};
use tracing::{error, info};

const USAGE: &str = "usage: rsf-client join <127.0.0.1:port> [--walk METRES] [--idle SECS] \
[--auth steam|dev] [--userid N] [--name NAME] [--no-world] [--items] [--changeset N] [--build-time N] [-v]";

struct Args {
    target: String,
    walk: f32,
    idle: f32,
    auth: String,
    userid: u64,
    name: String,
    opts: ClientOptions,
    verbose: bool,
    /// After waking: hold the rock, move the torch to main, holster (`Client::exercise_items`).
    items: bool,
}

fn parse() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    if it.next().as_deref() != Some("join") {
        return Err(USAGE.into());
    }
    let mut a = Args {
        target: it.next().ok_or(USAGE)?,
        walk: 5.0,
        idle: 2.0,
        auth: if cfg!(feature = "steam") {
            "steam"
        } else {
            "dev"
        }
        .into(),
        userid: 76_561_197_960_265_728,
        name: "rsf-dev".into(),
        opts: ClientOptions::default(),
        verbose: false,
        items: false,
    };
    while let Some(flag) = it.next() {
        let mut val = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--walk" => a.walk = num(&val()?)?,
            "--idle" => a.idle = num(&val()?)?,
            "--auth" => a.auth = val()?,
            "--userid" => a.userid = num(&val()?)?,
            "--name" => a.name = val()?,
            "--changeset" => a.opts.join.client_changeset = num(&val()?)?,
            "--build-time" => a.opts.join.client_build_time = num(&val()?)?,
            "--no-world" => a.opts.join.request_world = false,
            "--items" => a.items = true,
            "-v" => a.verbose = true,
            other => return Err(format!("unknown flag {other}\n{USAGE}")),
        }
    }
    Ok(a)
}

fn num<T: std::str::FromStr>(s: &str) -> Result<T, String> {
    s.parse().map_err(|_| format!("not a number: {s}"))
}

fn make_auth(a: &Args) -> rsf_client::Result<Box<dyn Auth>> {
    match a.auth.as_str() {
        #[cfg(feature = "steam")]
        "steam" => Ok(Box::new(rsf_client::auth::SteamAuth::init()?)),
        "dev" => Ok(Box::new(DevAuth {
            userid: a.userid,
            username: a.name.clone(),
        })),
        other => Err(rsf_client::ClientError::Auth(format!(
            "unknown auth source {other}"
        ))),
    }
}

async fn run(a: Args) -> rsf_client::Result<()> {
    // Resolve (and refuse non-loopback) before touching Steam.
    let server = resolve_target(&a.target)?;
    let auth = make_auth(&a)?;
    let mut client = Client::join(server, auth, a.opts.clone()).await?;
    client.wake(Duration::from_secs(5)).await?;
    if a.items {
        client.exercise_items().await?;
    }
    client.walk(a.walk).await?;
    client.idle(Duration::from_secs_f32(a.idle)).await?;
    let r = client.disconnect().await?;
    info!(
        own_id = r.own_id,
        spawn = ?r.spawn,
        client_pos = ?r.client_pos,
        server_pos = ?r.server_pos,
        ticks = r.ticks,
        corrections = r.corrections,
        entities = r.entities,
        "session report"
    );
    info!(received = ?r.received, undecodable = ?r.undecodable, "packets");
    Ok(())
}

fn main() -> ExitCode {
    let a = match parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let level = if a.verbose {
        tracing::Level::DEBUG
    } else {
        tracing::Level::INFO
    };
    tracing_subscriber::fmt()
        .with_max_level(level)
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stdout()))
        .init();
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            error!("tokio: {e}");
            return ExitCode::FAILURE;
        }
    };
    match rt.block_on(run(a)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            error!("{e}");
            ExitCode::FAILURE
        }
    }
}
