//! replay: re-sends a real client's vanilla session to rsf-server and diffs the responses. See
//! docs/net/REPLAY.md.
//!
//! ```text
//! replay <vanilla tap.jsonl> [--out DIR] [--life N|all] [--until SECONDS] [--session first|last|#N|<conn>|all|<a,b,…>]
//!        [--from-mark LABEL] [--to-mark LABEL]
//!        [--map FILE] [--save FILE] [--truth DIR] [--colliders FILE|none] [--names FILE] [--server "+k v …"]
//!        [--server-log <vanilla server.log>] [--fast] [--console]
//! ```
//! `--fast`: lockstep on a virtual clock, no RakNet (`fast.rs`); the default is real time.
//! `--console`: ConsoleMessage replies compared too, reported apart (`replies.rs`).
//! Several sessions or a marker window: one sim for all (`multi.rs`, lockstep only).
//! Exit 0 when no life diverges, 1 otherwise, 2 on bad input.

mod align;
mod allow;
mod animals;
mod bodies;
mod causes;
mod client;
mod drive;
mod draws;
mod events;
mod fast;
mod fire;
mod group;
mod impacts;
mod merges;
mod missions;
mod inject;
mod marks;
mod multi;
mod multi_drive;
mod multi_pins;
mod npc_hits;
mod fire_saved;
mod phases;
mod npcs;
mod pins;
mod plan;
mod remap;
mod remote_ids;
mod replies;
mod report;
mod rewrite;
mod saved;
mod server;
mod ticks;
mod vehicle_tracks;
mod vehicles;
mod view;
mod world;
mod wounds;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use capdiff::names::Names;
use capdiff::session::{self, Select};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer};

use rsf_server::config::{DEFAULT_COLLIDERS, DEFAULT_TRUTH};

use crate::server::{LogSink, ServerOpts};

/// The staging build's world (tools/map-sav.ps1); 25675327 sessions pass `out/m2/…` explicitly.
const MAP: &str = "out/m2-26139947/proceduralmap.1000.12345.289.map";
const SAVE: &str = "out/m2-26139947/proceduralmap.1000.12345.289.sav";

/// Flags that take no value.
const SWITCHES: [&str; 2] = ["fast", "console"];

struct Args {
    capture: String,
    flags: Vec<(String, String)>,
}

impl Args {
    fn parse() -> Result<Self, String> {
        let mut it = std::env::args().skip(1);
        let mut capture = None;
        let mut flags = Vec::new();
        while let Some(a) = it.next() {
            match a.strip_prefix("--") {
                Some(k) if SWITCHES.contains(&k) => flags.push((k.to_owned(), "true".to_owned())),
                Some(k) => flags.push((k.to_owned(), it.next().ok_or(format!("--{k} needs a value"))?)),
                None => capture = Some(a),
            }
        }
        Ok(Self {
            capture: capture.ok_or("usage: see tools/replay/src/main.rs")?,
            flags,
        })
    }

    fn get(&self, k: &str) -> Option<&str> {
        self.flags.iter().rev().find(|f| f.0 == k).map(|f| f.1.as_str())
    }

    fn path(&self, k: &str, default: &str) -> PathBuf {
        PathBuf::from(self.get(k).unwrap_or(default))
    }
}

fn main() -> ExitCode {
    let sink = LogSink::default();
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn,replay=info"));
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer().with_filter(filter))
        .with(sink.clone().with_filter(EnvFilter::new("rsf_server=debug")))
        .init();
    match run(&sink) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("replay: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(sink: &LogSink) -> Result<bool, String> {
    let a = Args::parse()?;
    let default_names = format!("{DEFAULT_TRUTH}/stringpool.json");
    let names = Names::load(a.get("names").unwrap_or(&default_names))?;
    let allow_path = a.get("allow").unwrap_or("data/replay-allow.toml");
    let allow = if Path::new(allow_path).exists() {
        allow::AllowList::load(allow_path)?
    } else {
        allow::AllowList::default()
    };
    let rand = draws::load(&a.capture)?;
    let (recs, marks) = session::load_with_marks(&a.capture)?;
    let out = a.path("out", "out/replay/latest");
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let colliders = a.get("colliders").unwrap_or(DEFAULT_COLLIDERS);
    let opts = ServerOpts {
        map: a.path("map", MAP),
        save: a.path("save", SAVE),
        truth: a.path("truth", DEFAULT_TRUTH),
        colliders: (!colliders.eq_ignore_ascii_case("none")).then(|| colliders.into()),
        extra: a.get("server").map_or(Vec::new(), |s| s.split_whitespace().map(str::to_owned).collect()),
    };
    let until = a.get("until").map(str::parse::<f64>).transpose().map_err(|e| format!("--until: {e}"))?;
    let console = match a.get("server-log") {
        Some(p) => {
            let log = std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?;
            let items = opts.truth.join("items.json");
            let items = std::fs::read_to_string(&items).map_err(|e| format!("{}: {e}", items.display()))?;
            Some((log, inject::item_ids(&items)?))
        }
        None => None,
    };
    let which = a.get("session").unwrap_or("last");
    let (from, to) = (a.get("from-mark"), a.get("to-mark"));
    if which == "all" || which.contains(',') || from.is_some() || to.is_some() {
        if a.get("fast").is_none() {
            return Err("several sessions or a marker window replay in lockstep only (--fast)".into());
        }
        let pins = a.get("pins") != Some("false");
        let replies = a.get("console").is_some();
        let cx = multi::Cx { names: &names, allow: &allow, opts: &opts, out: &out, sink, pins, console: console.as_ref(), replies };
        return multi::run(&cx, &recs, &marks, &rand, &multi::Selection { which, from, to, until });
    }
    let plan = plan::build(session::select(&recs, Select::parse(which)?, &names)?, &names)?;
    drop(recs);
    let census = report::census(&plan.session, &names);
    let mut text = report::census_text(&census);
    for l in &plan.lives {
        _ = std::fmt::Write::write_fmt(
            &mut text,
            format_args!("life {}: spawn {:?} yaw {:.1}, {:.3}..{:.3}s ({})\n", l.index, l.spawn, l.yaw, l.finish_loading, l.end, l.end_reason),
        );
    }
    let lives: Vec<_> = match a.get("life").unwrap_or("1") {
        "all" => plan.lives.clone(),
        n => {
            let n: usize = n.parse().map_err(|e| format!("--life: {e}"))?;
            vec![plan.lives.get(n.wrapping_sub(1)).cloned().ok_or(format!("no life {n}"))?]
        }
    };
    let saved: HashSet<u64> = rsf_server::world::sav::load(&opts.save)
        .map_err(|e| e.to_string())?
        .entities
        .iter()
        .filter_map(|e| e.base_networkable.as_ref().map(|n| n.uid.0))
        .collect();
    let mut clean = true;
    let mut reports = Vec::new();
    for life in &lives {
        let pin_spots = a.get("pins") != Some("false");
        let injects = console
            .as_ref()
            .map_or(Vec::new(), |(log, ids)| inject::from_server_log(log, ids, &plan, life));
        for j in &injects {
            tracing::info!("life {}: server console at {:.3}s: {}", life.index, j.t - life.finish_loading, j.command);
        }
        let cx = LifeCx {
            plan: &plan,
            names: &names,
            allow: &allow,
            opts: &opts,
            out: &out,
            sink,
            pin_spots,
            saved: &saved,
            injects: &injects,
            rand: &rand,
            fast: a.get("fast").is_some(),
            replies: a.get("console").is_some(),
        };
        let r = replay_life(&cx, life, until)?;
        clean &= r.first_divergence.is_none() && r.kicked.is_none();
        text.push_str(&report::text(&r));
        reports.push(r);
    }
    let json = serde_json::json!({ "census": census, "lives": reports });
    write(&out.join("report.json"), &serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?)?;
    write(&out.join("report.txt"), &text)?;
    print!("{text}");
    println!("report: {}", out.join("report.txt").display());
    Ok(clean)
}

fn write(p: &Path, s: &str) -> Result<(), String> {
    std::fs::write(p, s).map_err(|e| format!("{}: {e}", p.display()))
}

struct LifeCx<'a> {
    plan: &'a plan::Plan,
    names: &'a Names,
    allow: &'a allow::AllowList,
    opts: &'a ServerOpts,
    out: &'a Path,
    sink: &'a LogSink,
    pin_spots: bool,
    /// Net ids of the .sav's entities.
    saved: &'a HashSet<u64>,
    injects: &'a [inject::Inject],
    rand: &'a [draws::Rec],
    fast: bool,
    replies: bool,
}

fn replay_life(cx: &LifeCx, life: &plan::Life, until: Option<f64>) -> Result<align::LifeReport, String> {
    let LifeCx { plan, names, allow, opts, out, sink, .. } = *cx;
    let capture = out.join(format!("life{}-ours.jsonl", life.index));
    tracing::info!("life {}: booting rsf-server at {:?}", life.index, life.spawn);
    let world = world::runtime_world(plan, life, cx.saved, names);
    let impacts = impacts::impacts(plan, life, names);
    let merges = merges::merges(plan, life, names, &impacts.iter().map(|i| i.uid).collect());
    let pins = serde_json::json!({
        "spots": pins::bonus_spots(plan, life, names),
        "world": world.world,
        "gone": world.gone,
        "gives": pins::gives(plan, life, names),
        "consumes": pins::consumes(plan, life, names),
        "launches": pins::launches(plan, life, names),
        "fireballs": fire::fireballs(plan, life, names),
        "draws": draws::for_life(cx.rand, plan, life),
        "animals": animals::animals(plan, life, names),
        "lookups": pins::lookups(plan, life, names),
        "despawns": pins::despawns(plan, life),
        "impacts": impacts,
        "bodies": bodies::bodies(plan, life, names),
        "fixed_grid": bodies::fixed_grid(plan, life, names),
        "inventory_ticks": ticks::inventory_ticks(plan, life, names),
        "start_health": { (plan.session.userid.to_string()): [plan::spawn_health(plan, life).filter(|_| !life.dead)] },
        "merges": merges,
        "update_phases_by_user": phases::by_user_of_life(plan, life),
        "npcs": npcs::npcs(plan, life, cx.saved, names),
    });
    let pins_path = out.join(format!("life{}-pins.json", life.index));
    write(&pins_path, &serde_json::to_string_pretty(&pins).map_err(|e| e.to_string())?)?;
    let mut opts = opts.clone();
    if cx.pin_spots {
        opts.extra.extend(["+rsf.pins".into(), pins_path.display().to_string()]);
    }
    sink.take();
    let started = std::time::Instant::now();
    let outcome = if cx.fast {
        let cfg = server::config(&opts, Some((life.spawn, life.yaw)), &capture)?;
        fast::run(cfg, plan, life, until, names, cx.injects, sink)?
    } else {
        let srv = server::boot(&opts, life.spawn, life.yaw, &capture)?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let outcome = rt.block_on(drive::run(srv.local_addr(), plan, life, until, names, cx.injects));
        srv.shutdown().map_err(|e| format!("shutdown: {e}"))?;
        outcome?
    };
    tracing::info!("life {}: replayed in {:.1}s", life.index, started.elapsed().as_secs_f64());
    let logs = sink.take();
    let log_text: String = logs
        .iter()
        .map(|l| format!("{:.6} {} {}: {}\n", l.t, l.level, l.target, l.message))
        .collect();
    write(&out.join(format!("life{}-server.log", life.index)), &log_text)?;
    let ours = session::select(
        &session::load(&capture.display().to_string())?,
        Select::Last,
        names,
    )?;
    let sides = align::Sides { plan, ours: &ours, names, logs: &logs, allow, ours_start: None, console: cx.replies };
    align::life_report(&sides, life, &outcome, until)
}
