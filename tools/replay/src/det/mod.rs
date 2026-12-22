//! Det scenarios (docs/net/replay/DET.md): a deterministic vanilla run (tools/det-record.sh, tools/tap
//! RSF_DETERMINISM) against ours in lockstep on vanilla's frames, no pins, no timing inference.
//!
//! ```text
//! replay det run <store> --out DIR --map F --frames N [--seed S] [--dt D] [--navmesh none] [--colliders F] [--server "+k v …"]
//! replay det sends <vanilla run> <run> [--exact]
//! replay regress pin-det <det run dir> <name> --world <boot .sav> --map F [--note TEXT] [--area A]
//! replay regress det-summary [name…]
//! ```
//! `run` is a det regress entry's child (`regress/spawn.rs`). An entry is exact when draws, spawns
//! and sends (bytes, frame and order: `parting.rs`) match on every frame and the end saves have 0
//! differences (no allow-list); its exact prefix is the frames before the first divergence. Exact also
//! needs the frame-0 start lists to match (`starts.rs`; outside the prefix).

mod boot;
mod join_span;
mod judge;
pub mod known;
mod parting;
mod run;
mod sends;
pub mod starts;
mod subject;
mod threaded;

use std::process::ExitCode;

use serde::{Deserialize, Serialize};

/// The vanilla run's boot save: ours boots it too.
pub const WORLD: &str = "world.sav";
/// Ours' end save beside randlog.jsonl and det-spawns.jsonl in the run dir.
pub const OURS_END: &str = crate::statediff::OURS_END;
/// The det run's files a det entry stores: required, then optional.
pub const REQUIRED: [&str; 7] = ["det-rand.jsonl", "det.jsonl", "det-end.sav", "det-spawns.jsonl", "det-invokes.txt", "tap.jsonl", "rand.jsonl"];
pub const OPTIONAL: [&str; 6] = ["scenario.txt", "det-input.bin", "det-ids.jsonl", PROBES, "probe.jsonl", "server.log"];
/// The run's probe file (tools/det-record.sh PROBES): ours traces the same fns (`replay calldiff`).
pub const PROBES: &str = "probes.toml";
/// Written by tools/det-record.sh: the run's [`Spec`], end-save mode and bot owner ids.
pub const META: &str = "det-meta.json";

/// A det entry's run settings (`[replay.det]` in its toml): DetMode's RSF_DET_FRAMES, DET_SEED, DT.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub frames: u32,
    #[serde(default = "seed")]
    pub seed: i32,
    #[serde(default = "dt")]
    pub dt: f64,
    /// det-record's `navmesh`: "none" when vanilla had no default navmesh at the start frame (no
    /// cache, and `ai.move false` holds BootstrapBuildNavMesh), so ours runs without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub navmesh: Option<String>,
}

impl Spec {
    pub fn no_navmesh(&self) -> bool {
        self.navmesh.as_deref() == Some(NO_NAVMESH)
    }
}

pub const NO_NAVMESH: &str = "none";

fn seed() -> i32 {
    1
}

fn dt() -> f64 {
    0.03125
}

/// Det entries run ours with `+rsf.physx 1` (no pins place bodies), so their child is this binary built
/// with rsf-server/physx: `<this exe>-physx` beside it (tools/det-build.sh), same commit.
pub fn physx_exe() -> Result<std::path::PathBuf, String> {
    let mut exe = std::env::current_exe().map_err(|e| e.to_string())?.into_os_string();
    exe.push("-physx");
    let exe = std::path::PathBuf::from(exe);
    let mut failed = exe.clone().into_os_string();
    failed.push(".failed");
    if let Ok(why) = std::fs::read_to_string(&failed) {
        return Err(format!("det-build failed: {}", why.trim()));
    }
    let info = std::process::Command::new(&exe).arg("--build-info").output().map_err(|e| format!("{}: {e} (tools/det-build.sh)", exe.display()))?;
    let info: serde_json::Value = serde_json::from_slice(&info.stdout).map_err(|e| format!("{} --build-info: {e}", exe.display()))?;
    if info["commit"] != env!("RSF_GIT_COMMIT") {
        return Err(format!("{} is {}, this replay {}: rerun tools/det-build.sh", exe.display(), info["commit"], env!("RSF_GIT_COMMIT")));
    }
    Ok(exe)
}

pub fn main(args: &[String]) -> ExitCode {
    // opt-in: tracing costs a det run time, so only RUST_LOG turns it on (stderr: the entry's .log)
    if let Ok(f) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt().with_env_filter(f).with_writer(std::io::stderr).with_ansi(false).init();
    }
    let res = match args.first().map(String::as_str) {
        Some("run") => run::run(&args[1..]),
        Some("judge") => run::judge_again(&args[1..]),
        Some("sends") => sends::compare(&args[1..]),
        _ => Err("usage: replay det run <store> --out DIR --map F --frames N [--seed S] [--dt D] [--navmesh none] [--colliders F] [--server ARGS] | judge <store> --out DIR --frames N | sends <vanilla run> <run> [--exact]".into()),
    };
    // the entry's port-tag hits, as main.rs writes them for a window replay (porttags select)
    if let Some(p) = std::env::var_os("RSF_COVERAGE")
        && let Err(e) = rsf_server::probe::write_hits(std::path::Path::new(&p))
    {
        eprintln!("det: RSF_COVERAGE: {e}");
    }
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("det: {e}");
            ExitCode::from(2)
        }
    }
}
