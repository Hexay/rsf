//! ah-fuzz — seeded movement fuzzing against LOCAL vanilla staging (127.0.0.1 only, enforced by
//! rsf-client) with the user's Steam login. The server-side tap (tools/ahtap) records vanilla's
//! verdicts; this writes the labels. Run through tools/antihack-oracle.ps1.
//!
//!   ah-fuzz --server 127.0.0.1:28985 --seed N --seconds S --run R --out client.jsonl

mod log;
mod plan;
mod session;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use rsf_antihack::oracle::{default_world_paths, load_world};
use rsf_client::resolve_target;
use tracing::{error, info, warn};

use session::{Input, JUMP, Session};

struct Args {
    server: String,
    seed: u64,
    seconds: f32,
    run: i64,
    out: PathBuf,
}

fn parse() -> Result<Args, String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let get = |n: &str| {
        argv.iter()
            .position(|a| a == n)
            .and_then(|i| argv.get(i + 1))
            .cloned()
    };
    let num = |n: &str, d: &str| get(n).unwrap_or_else(|| d.into());
    Ok(Args {
        server: num("--server", "127.0.0.1:28985"),
        seed: num("--seed", "1").parse().map_err(|_| "bad --seed")?,
        seconds: num("--seconds", "60")
            .parse()
            .map_err(|_| "bad --seconds")?,
        run: num("--run", "0").parse().map_err(|_| "bad --run")?,
        out: get("--out").ok_or("--out is required")?.into(),
    })
}

/// Ticks in place, tapping JUMP every 8th tick, until the sleeper wakes. A tick landing while
/// the server still holds ReceivingSnapshot eats the press, and our cached flags can lag, so
/// keep tapping for 2 s regardless.
async fn wake(s: &mut Session) -> Result<(), String> {
    for n in 0..320 {
        if n >= 64 && !s.sleeping() {
            return Ok(());
        }
        let pos = s.own_pos().ok_or("no own position")?;
        let input = Input {
            pos,
            yaw: 0.0,
            flags: rsf_antihack::env::model_flags::ON_GROUND,
            ducking: 0.0,
            buttons: if n % 8 == 1 { JUMP } else { 0 },
        };
        s.tick(input).await?;
    }
    Err("still sleeping after 10 s".into())
}

async fn run(a: Args) -> Result<(), String> {
    let server = resolve_target(&a.server).map_err(|e| e.to_string())?;
    let (map, lib) = default_world_paths();
    let world = load_world(&map, &lib)?;
    let auth = rsf_client::auth::SteamAuth::init().map_err(|e| e.to_string())?;
    let log = log::ClientLog::create(&a.out).map_err(|e| e.to_string())?;
    let mut s = Session::join(server, Box::new(auth), log).await?;
    // Disjoint tick numbers per run, so one server tap splits back into runs (oracle::trace::pack).
    s.seq = a.run * rsf_antihack::oracle::trace::RUN_SEQ;
    wake(&mut s).await?;
    let mut pos = s.own_pos().ok_or("no own position")?;
    info!(?pos, seed = a.seed, "awake; fuzzing");
    let mut planner = plan::Planner::new(a.seed, &world);
    let until = Instant::now() + Duration::from_secs_f32(a.seconds);
    while Instant::now() < until && s.kicked.is_none() {
        if let Some(f) = s.forced.take() {
            pos = f;
            planner.stuck += 1;
        } else {
            planner.stuck = planner.stuck.saturating_sub(1);
        }
        let (input, label) = planner.next(pos);
        if let Some(l) = label {
            s.log.mark(s.seq + 1, l);
        }
        pos = input.pos;
        s.tick(input).await?;
    }
    if let Some(k) = &s.kicked {
        warn!(reason = %k, "kicked");
        return Ok(());
    }
    s.disconnect().await
}

fn main() -> ExitCode {
    tracing_subscriber::fmt().with_ansi(false).init();
    let a = match parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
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
