//! `rsf-client join <127.0.0.1:port> [--walk M] [--idle S] [--auth steam|dev] ...`
//! Joins a loopback server, wakes, walks M metres, idles S seconds, disconnects.

use std::process::ExitCode;
use std::time::Duration;

use rsf_client::gather::GatherPlan;
use rsf_client::{Auth, Client, ClientOptions, DevAuth, resolve_target};
use rsf_net::Vector3;
use tracing::{error, info};

const USAGE: &str = "usage: rsf-client join <127.0.0.1:port> [--walk METRES] [--idle SECS] \
[--auth steam|dev] [--userid N] [--name NAME] [--no-world] [--items] [--cmd LINE]... [--changeset N] [--build-time N] \
[--gather] [--map F.map] [--start x,y,z] [--tree UID] [--ore UID] [--swings N] [--hemp-wait SECS] [-v]";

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
    /// After waking: client console commands, one second apart.
    cmds: Vec<String>,
    /// After waking: the hemp → tree → ore session (`Client::gather_session`).
    gather: Option<GatherPlan>,
    /// A `.map` for terrain heights at teleport destinations.
    map: Option<String>,
}

fn vec3(s: &str) -> Result<Vector3, String> {
    let v: Vec<f32> = s.split(',').map(num).collect::<Result<_, _>>()?;
    match v.as_slice() {
        [x, y, z] => Ok(Vector3 {
            x: *x,
            y: *y,
            z: *z,
        }),
        _ => Err(format!("want x,y,z: {s}")),
    }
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
        cmds: Vec::new(),
        gather: None,
        map: None,
    };
    fn plan(a: &mut Args) -> &mut GatherPlan {
        a.gather.get_or_insert_with(|| GatherPlan {
            swings: 3,
            hemp_wait: Duration::from_secs(90),
            ..GatherPlan::default()
        })
    }
    while let Some(flag) = it.next() {
        let mut val = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--gather" => _ = plan(&mut a),
            "--map" => a.map = Some(val()?),
            "--start" => plan(&mut a).start = Some(vec3(&val()?)?),
            "--tree" => plan(&mut a).tree = Some(num(&val()?)?),
            "--ore" => plan(&mut a).ore = Some(num(&val()?)?),
            "--swings" => plan(&mut a).swings = num(&val()?)?,
            "--hemp-wait" => plan(&mut a).hemp_wait = Duration::from_secs_f32(num(&val()?)?),
            "--walk" => a.walk = num(&val()?)?,
            "--idle" => a.idle = num(&val()?)?,
            "--auth" => a.auth = val()?,
            "--userid" => a.userid = num(&val()?)?,
            "--name" => a.name = val()?,
            "--changeset" => a.opts.join.client_changeset = num(&val()?)?,
            "--build-time" => a.opts.join.client_build_time = num(&val()?)?,
            "--no-world" => a.opts.join.request_world = false,
            "--items" => a.items = true,
            "--cmd" => a.cmds.push(val()?),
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
    for line in &a.cmds {
        client.console(line)?;
        client.idle(Duration::from_secs(1)).await?;
    }
    if let Some(plan) = &a.gather {
        let terrain = match &a.map {
            Some(p) => Some(load_terrain(p)?),
            None => None,
        };
        let height = |x: f32, z: f32| terrain.as_ref().map(|t| t.height(x, z));
        client.gather_session(plan, &height).await?;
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
    info!(notes = ?r.notes, "note.inv (itemid, amount)");
    Ok(())
}

/// The `.map`'s `TerrainMeta.HeightMap` (rsf-physics' bit-exact port).
fn load_terrain(path: &str) -> rsf_client::Result<rsf_physics::Terrain> {
    let err = |e: String| rsf_client::ClientError::Protocol(format!("{path}: {e}"));
    let bytes = std::fs::read(path).map_err(|e| err(e.to_string()))?;
    let map = rustmap_format::parse(&bytes).map_err(|e| err(format!("{e:?}")))?;
    rsf_physics::Terrain::from_map(&map).map_err(err)
}

enum Command {
    Join(Args),
    Bot(rsf_client::bot::BotConfig),
}

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("rallies") {
        tracing_subscriber::fmt().with_ansi(false).init();
        return match rsf_client::bot::rally::main(std::env::args().skip(2)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(2)
            }
        };
    }
    let parsed =if std::env::args().nth(1).as_deref() == Some("bot") {
        rsf_client::bot::parse(std::env::args().skip(2)).map(|(c, v)| (Command::Bot(c), v))
    } else {
        parse().map(|a| {
            let v = a.verbose;
            (Command::Join(a), v)
        })
    };
    let (cmd, verbose) = match parsed {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let level = if verbose {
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
    let result = match cmd {
        Command::Join(a) => rt.block_on(run(a)),
        Command::Bot(c) => rt.block_on(rsf_client::bot::run(c)),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            error!("{e}");
            ExitCode::FAILURE
        }
    }
}
