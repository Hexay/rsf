//! A worker's loop: one fresh Sim per seed, episodes until it fails or the batch ends, every op
//! recorded so a failure is a replayable case.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::case::{Case, Op};
use crate::failure::Failure;
use crate::generate::{ADMINS, Gen, Plan};
use crate::rng::Rng;
use crate::runner::{Limits, Runner};
use crate::view::View;
use crate::world::World0;

/// Episodes per Sim before a fresh one (bounds slow drift and keeps cases short).
const EPISODES: usize = 40;
/// Junk ops between view refreshes.
const VIEW_EVERY: usize = 6;

pub fn limits(slow_ms: u128) -> Limits {
    Limits { slow_ms, warm_steps: 0 }
}

pub struct Found {
    pub failure: Failure,
    pub case: Case,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Stats {
    pub sims: u64,
    pub ops: u64,
    pub episodes: u64,
    /// Slow steps that did not reproduce twice (machine load).
    #[serde(default)]
    pub slow_noise: u64,
    /// Joins, and those whose player woke up (junk only reaches gameplay handlers then).
    #[serde(default)]
    pub joins: u64,
    #[serde(default)]
    pub awake: u64,
    /// Kicks the junk earned, by reason (the server rejecting junk is fine; this is the census).
    pub junk_kicks: BTreeMap<String, u64>,
}

/// Runs seed `seed`'s batch; `Some` on the first failure. `log`: every op is appended (flushed)
/// before it runs, so a hard abort still leaves its case behind.
pub fn batch(w: &World0, g: &Gen, seed: u64, slow_ms: u128, stats: &mut Stats, log: Option<&Path>) -> Option<Found> {
    let mut rng = Rng::new(seed);
    let mut case = Case { seed, world: w.name.clone(), moderators: ADMINS.to_vec(), ops: Vec::new() };
    let mut runner = match Runner::new(w, limits(slow_ms)) {
        Ok(r) => r,
        Err(failure) => return Some(Found { failure, case }),
    };
    stats.sims += 1;
    let mut conn = 1;
    for _ in 0..EPISODES {
        stats.episodes += 1;
        let plans = g.episode(&mut rng, conn);
        conn += 2;
        let mut view: Option<View> = None;
        let mut since = 0;
        for plan in plans {
            let ops = match plan {
                Plan::Op(op) => vec![op],
                Plan::Setup { conn } => g.setup(&mut rng, conn),
                Plan::Junk { conn } => {
                    if view.is_none() || since >= VIEW_EVERY {
                        view = Some(View::read(runner.sim.world_mut(), conn));
                        since = 0;
                    }
                    since += 1;
                    let v = view.clone().unwrap_or_default();
                    g.junk(&mut rng, runner.sim.world_mut(), &v, conn)
                }
            };
            for op in ops {
                if !matches!(op, Op::Send { .. } | Op::Flood { .. }) {
                    view = None;
                }
                if let Some(p) = log {
                    append(p, &op);
                }
                stats.ops += 1;
                let r = runner.exec(&op);
                case.ops.push(op);
                if let Err(failure) = r {
                    tally(stats, &runner);
                    return Some(Found { failure, case });
                }
            }
        }
    }
    if let Some(p) = log {
        append(p, &Op::SaveLoad);
    }
    let r = runner.exec(&Op::SaveLoad);
    case.ops.push(Op::SaveLoad);
    tally(stats, &runner);
    r.err().map(|failure| Found { failure, case })
}

fn tally(stats: &mut Stats, runner: &Runner) {
    stats.joins += runner.joins;
    stats.awake += runner.awake;
    for reason in runner.kicked.values() {
        *stats.junk_kicks.entry(census_key(reason)).or_default() += 1;
    }
}

fn census_key(reason: &str) -> String {
    reason.chars().filter(|c| !c.is_ascii_digit()).take(60).collect()
}

fn append(p: &Path, op: &Op) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p)
        && let Ok(line) = serde_json::to_string(op)
    {
        _ = writeln!(f, "{line}");
        _ = f.sync_data();
    }
}

/// Replays `case`; the failure it hits, if any.
pub fn replay(w: &World0, case: &Case, slow_ms: u128) -> Option<Failure> {
    let mut r = match Runner::new(w, limits(slow_ms)) {
        Ok(r) => r,
        Err(f) => return Some(f),
    };
    case.ops.iter().find_map(|op| r.exec(op).err())
}

/// Whether time is left before `deadline`, with room for one more batch.
pub fn time_left(deadline: Instant, last_batch: Duration) -> bool {
    Instant::now() + last_batch / 2 < deadline
}
