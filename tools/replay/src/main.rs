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
//! `replay probes-gen [--ledger …]`: writes data/probes.auto.toml (`probes_gen.rs`);
//! `--vectors <system>`: data/vector-probes/server/<system>.toml (`probes_vectors.rs`).
//! Exit 0 when no life diverges, 1 otherwise, 2 on bad input.
//! `replay regress pin|run …`: the pinned regression set (`regress/mod.rs`).
//! `replay det run …`: a det regress entry's child (`det/mod.rs`).
//! `replay statediff …`: end-of-window world-state diff of two saves (`statediff/mod.rs`).
//! `replay randdiff …`: where two draw logs part (`randdiff/mod.rs`).
//! `replay calldiff …`: the first call where vanilla's and ours' port-tagged calls part (`calldiff/mod.rs`).
//! `replay sav near <file.sav> x z r`: saved entities near a point (`sav.rs`).
//! `replay groups …`: one-sided entity sends, subscription steps and passes (`groups.rs`).
//! `replay sendcounts <run dir>…`: per paired entity, message counts one side sends ≥3× the other (`sendcounts.rs`).
//! `replay outside <run dir>… [--json F]`: packets no action's window judges, vanilla against ours (`outside/`).
//! `replay fields <run dir>…|mine`: field paths of the entity messages only one side ever fills (`fields.rs`).
//! `replay actions <report.json | dir>`: both sides' messages per action, with times (`actions.rs`).
//! The default subcommand's flow: `run.rs`.
//! `replay --build-info`: `{commit, dirty, profile, lto}` as built (botfarm's binary archive).

mod actions;
mod aicmp;
mod bootpins;
mod aim_ticks;
mod align;
mod allow;
mod animals;
mod bite_evidence;
mod bodies;
mod calldiff;
mod causes;
mod chicken_ticks;
mod clock_ticks;
mod decay_ticks;
mod decode;
mod det;
mod client;
mod drive;
mod draws;
mod eggs;
mod end_save;
mod events;
mod fast;
mod fields;
mod fire;
mod flame_ticks;
mod firstdiv;
mod firstdiv_wire;
mod give_uids;
mod groups;
mod groups_passes;
mod groups_steps;
mod joins;
mod frames;
mod group;
mod impact_tags;
mod group_invokes;
mod group_spawns;
mod hack_ticks;
mod heartbeat;
mod inventory_runs;
mod hit_health;
mod plant_ticks;
mod presence_sends;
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
mod paired;
mod payload;
mod payload_uids;
mod phases;
mod npc_throws;
mod npcs;
mod outside;
mod own_traps;
mod pins;
mod plan;
mod probe_bites;
mod probe_bradley;
mod probe_carry;
mod probe_fields;
mod probe_resplit;
mod probe_conveyor;
mod regroups;
mod rest_pins;
mod sub_passes;
mod warm_caches;
mod player_state;
mod probe_fire;
mod probe_grid;
mod probe_hurt;
mod probe_held;
mod probe_sinks;
mod probe_metabolism;
mod metab_cadence;
mod probe_npc_hits;
mod probe_npc_shots;
mod probe_relations;
mod probe_report;
mod probe_spawns;
mod probe_stage_queue;
mod probes;
mod probes_gen;
mod probes_vectors;
mod rand_bites;
mod silent_bites;
mod randdiff;
mod regress;
mod remap;
mod remote_ids;
mod replies;
mod report;
mod rewrite;
mod run;
mod sav;
mod save_gap;
mod spawn_yaw;
mod spawndiff;
mod saved;
mod server;
mod shifts;
mod shop_runs;
mod signal_pins;
mod sleeper_runs;
mod standing;
mod statediff;
mod sync_sends;
mod tap_spawns;
mod teams;
mod terrain_gate;
mod terrain_gate_fit;
mod throw_spins;
mod ticks;
mod tree_pins;
mod triage;
mod unseen_ids;
mod unseen_moves;
mod upstream;
mod vending_draws;
mod ragdoll_tracks;
mod vehicle_deaths;
mod send_rounds;
mod snapshot_viewers;
mod sendcounts;
mod vehicle_speeds;
mod vehicle_tracks;
mod vehicles;
mod view;
mod warp;
mod wire_eats;
mod world;
mod wounds;

use std::path::Path;
use std::process::ExitCode;

use tracing_subscriber::{EnvFilter, Layer, layer::SubscriberExt, util::SubscriberInitExt};

use crate::server::LogSink;

/// The staging build's world (tools/map-sav.ps1); 25675327 sessions pass `out/m2/…` explicitly.
const MAP: &str = "out/m2-26139947/proceduralmap.1000.12345.289.map";
const SAVE: &str = "out/m2-26139947/proceduralmap.1000.12345.289.sav";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("regress") => return regress::main(args[1..].to_vec()),
        Some("statediff") => return statediff::main(&args[1..]),
        Some("randdiff") => return randdiff::main(&args[1..]),
        Some("calldiff") => return calldiff::main(&args[1..]),
        Some("aicmp") => return aicmp::main(&args[1..]),
        Some("spawndiff") => return spawndiff::main(&args[1..]),
        Some("bootpins") => return bootpins::main(&args[1..]),
        Some("actions") => return actions::main(&args[1..]),
        Some("firstdiv") => return firstdiv::main(&args[1..]),
        Some("det") => return det::main(&args[1..]),
        Some("joins") => return joins::main(&args[1..]),
        Some("groups") => return groups::main(&args[1..]),
        Some("sendcounts") => return sendcounts::main(&args[1..]),
        Some("outside") => return outside::cli::main(&args[1..]),
        Some("fields") => return fields::main(&args[1..]),
        Some("heartbeat") => return heartbeat::survey::main(&args[1..]),
        Some(sub @ ("probes" | "watch")) => return decode::main(sub, &args[1..]),
        Some("vectors") => return rsf_vectors::cli::main(&args[1..]),
        Some("sav") => return sav::main(&args[1..]),
        Some("--build-info") => {
            let dirty = env!("RSF_GIT_DIRTY") == "true";
            println!("{}", serde_json::json!({ "commit": env!("RSF_GIT_COMMIT"), "dirty": dirty, "profile": env!("RSF_BUILD_PROFILE"), "lto": env!("RSF_BUILD_LTO") }));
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
    let res = run::run(&sink);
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

pub(crate) fn write(p: &Path, s: &str) -> Result<(), String> {
    write_bytes(p, s.as_bytes())
}

pub(crate) fn write_bytes(p: &Path, b: &[u8]) -> Result<(), String> {
    std::fs::write(p, b).map_err(|e| format!("{}: {e}", p.display()))
}
