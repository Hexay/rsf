//! replay: re-sends a real client's vanilla session to rsf-server and diffs the responses. See
//! docs/net/REPLAY.md.
//!
//! ```text
//! replay <vanilla tap.jsonl> [--out DIR] [--life N|all] [--until SECONDS] [--session first|last|#N|<conn>|all|<a,b,…>]
//!        [--from-mark LABEL] [--to-mark LABEL]
//!        [--map FILE] [--save FILE] [--truth DIR] [--colliders FILE|none] [--names FILE] [--server "+k v …"]
//!        [--server-log <vanilla server.log>] [--fast] [--console] [--probes FILE|none]
//!        [--save-end <vanilla's end .sav> [--save-mark LABEL]] [--warp false]
//! ```
//! Capture stamps run on vanilla's `Time.time` unless `--warp false` (`warp.rs`).
//! `--save-end`: ours' save + idmap.json at vanilla's end-of-window save (`end_save.rs`).
//! `--probes`: with vanilla's probe.jsonl beside the capture, function probes compared (`probe_report.rs`).
//! `--fast`: lockstep on a virtual clock, no RakNet (`fast.rs`); the default is real time.
//! `--console`: ConsoleMessage replies compared too, reported apart (`replies.rs`).
//! Several sessions or a marker window: one sim for all (`multi.rs`, lockstep only).
//! `replay probes-gen [--ledger …]`: writes data/probes.auto.toml (`probes_gen.rs`).
//! Exit 0 when no life diverges, 1 otherwise, 2 on bad input.
//! `replay regress pin|run …`: the pinned regression set (`regress/mod.rs`).
//! `replay statediff …`: end-of-window world-state diff of two saves (`statediff/mod.rs`).
//! `replay randdiff …`: where two draw logs part (`randdiff/mod.rs`).
//! `replay --build-info`: `{commit, dirty, profile}` as built (botfarm's binary archive).

mod aicmp;
mod aim_ticks;
mod align;
mod allow;
mod animals;
mod bodies;
mod causes;
mod chicken_ticks;
mod clock_ticks;
mod decay_ticks;
mod decode;
mod client;
mod drive;
mod draws;
mod eggs;
mod end_save;
mod events;
mod fast;
mod fire;
mod firstdiv;
mod joins;
mod frames;
mod group;
mod hack_ticks;
mod plant_ticks;
mod idmap;
mod impacts;
mod item_tracks;
mod merges;
mod missions;
mod modifier_sends;
mod inject;
mod inputs;
mod launches;
mod life;
mod loot_ticks;
mod marks;
mod multi;
mod multi_drive;
mod multi_pins;
mod npc_hits;
mod fire_saved;
mod phases;
mod npc_throws;
mod npcs;
mod pins;
mod plan;
mod probe_bites;
mod probe_carry;
mod probe_conveyor;
mod probe_fire;
mod probe_hurt;
mod probe_sinks;
mod probe_metabolism;
mod probe_npc_hits;
mod probe_npc_shots;
mod probe_report;
mod probe_spawns;
mod probes;
mod probes_gen;
mod randdiff;
mod regress;
mod remap;
mod remote_ids;
mod replies;
mod report;
mod rewrite;
mod save_gap;
mod spawndiff;
mod saved;
mod server;
mod statediff;
mod sync_sends;
mod teams;
mod terrain_gate;
mod terrain_gate_fit;
mod ticks;
mod triage;
mod vehicle_deaths;
mod send_rounds;
mod vehicle_tracks;
mod vehicles;
mod view;
mod warp;
mod world;
mod wounds;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use capdiff::session::{self, Select};
use tracing_subscriber::{EnvFilter, Layer, layer::SubscriberExt, util::SubscriberInitExt};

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
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("regress") => return regress::main(args[1..].to_vec()),
        Some("statediff") => return statediff::main(&args[1..]),
        Some("randdiff") => return randdiff::main(&args[1..]),
        Some("aicmp") => return aicmp::main(&args[1..]),
        Some("spawndiff") => return spawndiff::main(&args[1..]),
        Some("firstdiv") => return firstdiv::main(&args[1..]),
        Some("joins") => return joins::main(&args[1..]),
        Some(sub @ ("probes" | "watch")) => return decode::main(sub, &args[1..]),
        Some("vectors") => return rsf_vectors::cli::main(&args[1..]),
        Some("--build-info") => {
            let dirty = env!("RSF_GIT_DIRTY") == "true";
            println!("{}", serde_json::json!({ "commit": env!("RSF_GIT_COMMIT"), "dirty": dirty, "profile": env!("RSF_BUILD_PROFILE") }));
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    let sink = LogSink::default();
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn,replay=info"));
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer().with_filter(filter))
        .with(sink.clone().with_filter(EnvFilter::new("rsf_server=debug")))
        .init();
    let res = run(&sink);
    if let Some(p) = std::env::var_os("RSF_COVERAGE")
        && let Err(e) = rsf_server::probe::write_hits(Path::new(&p))
    {
        eprintln!("replay: RSF_COVERAGE {}: {e}", Path::new(&p).display());
    }
    match res {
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
    if a.capture == "probes-gen" {
        return probes_gen::main(&a.flags).map(|()| true);
    }
    let colliders = a.get("colliders").unwrap_or(DEFAULT_COLLIDERS);
    let mut opts = ServerOpts {
        map: a.path("map", MAP),
        save: a.path("save", SAVE),
        truth: a.path("truth", DEFAULT_TRUTH),
        colliders: (!colliders.eq_ignore_ascii_case("none")).then(|| colliders.into()),
        extra: a.get("server").map_or(Vec::new(), |s| s.split_whitespace().map(str::to_owned).collect()),
    };
    // The in-process server's world loads while the recording is read and the pins are built.
    if a.get("fast").is_some()
        && let Ok(cfg) = server::config(&opts, None, Path::new(""))
    {
        rsf_server::runtime::preload(&cfg);
    }
    let default_names = format!("{DEFAULT_TRUTH}/stringpool.json");
    let inputs::Inputs { names, mut clocks, mut rand, mut aim, mut recs, mut marks } = inputs::load(&a.capture, a.get("names").unwrap_or(&default_names))?;
    let allow_path = a.get("allow").unwrap_or("data/replay-allow.toml");
    let allow = if Path::new(allow_path).exists() { allow::AllowList::load(allow_path)? } else { allow::AllowList::default() };
    let warp = warp::Warp::for_capture(&clocks, a.get("warp") != Some("false"));
    let wall = warp::wall_offsets(&clocks);
    recs.iter_mut().filter_map(|r| r.frame.as_mut()).for_each(|f| f.start = warp.frame_start(f));
    recs.iter_mut().map(|r| &mut r.t).chain(marks.iter_mut().map(|m| &mut m.t)).chain(rand.iter_mut().map(|r| &mut r.t)).chain(aim.iter_mut().map(|r| &mut r.t)).chain(clocks.iter_mut().map(|r| &mut r.t)).for_each(|t| *t = warp.at(*t));
    if a.get("frames") != Some("false") {
        frames::derive(&mut recs, &clocks);
    }
    clocks.extend([loot_ticks::derive(&a.capture, &clocks, &rand, |t| warp.at(t)), decay_ticks::derive(&a.capture, &clocks, |t| warp.at(t))].concat());
    let out = a.path("out", "out/replay/latest");
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let probes = probe_report::setup(&a.capture, a.get("probes"), &warp);
    if let Some(p) = &probes {
        opts.extra.extend(p.server_args());
    }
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
        let probes = probes.as_ref();
        let cx = multi::Cx { names: &names, allow: &allow, opts: &opts, out: &out, sink, pins, console: console.as_ref(), replies, probes, aim: &aim, clocks: &clocks, wall: &wall };
        let save_end = a.get("save-end").map(|p| (Path::new(p), a.get("save-mark")));
        return multi::run(&cx, &recs, &marks, &rand, &multi::Selection { which, from, to, until, save_end });
    }
    if a.get("save-end").is_some() {
        return Err("--save-end needs a marker window or several sessions".into());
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
    let mut probe_json = Vec::new();
    for life in &lives {
        let pin_spots = a.get("pins") != Some("false");
        let injects = console
            .as_ref()
            .map_or(Vec::new(), |(log, ids)| inject::from_server_log(log, ids, &plan, life));
        for j in &injects {
            tracing::info!("life {}: server console at {:.3}s: {}", life.index, j.t - life.finish_loading, j.command);
        }
        let cx = life::LifeCx {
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
            aim: &aim,
            fast: a.get("fast").is_some(),
            replies: a.get("console").is_some(),
        };
        let (r, remap) = life::replay_life(&cx, life, until)?;
        clean &= r.first_divergence.is_none() && r.kicked.is_none();
        text.push_str(&report::text(&r));
        if let Some(p) = &probes {
            let m = probe_report::Member { conn: plan.session.conn, user: plan.session.userid, report: &r, remap: &remap };
            probe_json.push(probe_report::compare(p, &out.join("probe.jsonl"), &[m], &Default::default(), &mut text)?.json);
        }
        reports.push(r);
    }
    let json = serde_json::json!({ "census": census, "lives": reports, "probes": probe_json });
    write(&out.join("report.json"), &serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?)?;
    write(&out.join("report.txt"), &text)?;
    print!("{text}");
    println!("report: {}", out.join("report.txt").display());
    Ok(clean)
}

pub(crate) fn write(p: &Path, s: &str) -> Result<(), String> {
    write_bytes(p, s.as_bytes())
}

pub(crate) fn write_bytes(p: &Path, b: &[u8]) -> Result<(), String> {
    std::fs::write(p, b).map_err(|e| format!("{}: {e}", p.display()))
}
