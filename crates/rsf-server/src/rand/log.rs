//! Ours' draw log (`+rsf.randlog <path>`): one record per `rand::` draw, in tools/tap rand.jsonl's
//! shape (`t`, `site`, `depth`, `s0`, `s1`) plus what aligning it needs:
//!
//! - `gen`: `pin` (the recorded call's Unity stream, `call` = its index at the site), `sim` (the
//!   site's own [`SimRng`](crate::sim::SimRng); `s0`/`s1` = its u64 as `[lo, hi, 0, 0]`),
//!   `cursor` (vanilla's stream after the last recorded draw), `shared` (lockstep's one Unity
//!   stream, `rand::shared`; `key` = its fill key when not the site);
//! - `n` draws taken, `i` the record's index in the run, `frame`, `at` (the caller, file:line);
//! - `tag`: the draw's [`with_scope`](super::with_scope) tag when set (a Gen2 animal's net id,
//!   rand.jsonl's `ent`; a loot container's);
//! - with `+rsf.randstack N`: `stack`, the innermost run of rsf_server frames outside `rand` (at
//!   most N), and `sys`, the outermost of them (the system or command that drew).
//!
//! The first line, `{"t": boot, "randlog": 1}`, has no `site`. `replay randdiff` aligns two logs
//! (docs/net/replay/STREAMS.md § Draw log).

use std::io::Write;
use std::panic::Location;
use std::path::Path;
use std::sync::{Arc, Mutex};

use bevy_ecs::prelude::*;

use super::UnityRandom;
use crate::sim::{SIM_GAMMA, SimTime};

#[derive(Resource, Clone)]
pub struct RandLog(Arc<Mutex<Inner>>);

struct Inner {
    w: Box<dyn Write + Send>,
    i: u64,
    epoch0: f64,
    stack: usize,
}

/// Where a draw's number came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gen {
    Pin(usize),
    Sim,
    Cursor,
    /// Lockstep's one Unity stream (`rand::shared`).
    Shared,
}

/// Inserts [`RandLog`] when `rsf.randlog` is set. Needs `Persist` (the epoch).
pub fn install(world: &mut World, path: Option<&Path>, stack: usize) {
    let Some(path) = path else { return };
    let file = match std::fs::File::create(path) {
        Ok(f) => f,
        Err(e) => {
            tracing::error!("randlog off: {}: {e}", path.display());
            return;
        }
    };
    let epoch0 = world.resource::<crate::persist::Persist>().epoch0;
    let mut w = Box::new(std::io::BufWriter::with_capacity(1 << 16, file));
    let boot = epoch0 + world.resource::<SimTime>().now.as_secs_f64();
    _ = writeln!(w, "{}", serde_json::json!({ "t": boot, "randlog": 1 }));
    world.insert_resource(RandLog(Arc::new(Mutex::new(Inner { w, i: 0, epoch0, stack }))));
}

pub fn flush(world: &World) {
    if let Some(l) = world.get_resource::<RandLog>() {
        _ = l.0.lock().unwrap_or_else(|e| e.into_inner()).w.flush();
    }
}

pub fn on(world: &World) -> bool {
    world.contains_resource::<RandLog>()
}

pub fn sim_words(s: u64) -> [u32; 4] {
    [s as u32, (s >> 32) as u32, 0, 0]
}

/// `SIM_GAMMA`'s inverse mod 2⁶⁴ (Newton): SimRng's state advances by `GAMMA` per draw.
const SIM_GAMMA_INV: u64 = {
    let mut x = SIM_GAMMA;
    let mut k = 0;
    while k < 6 {
        x = x.wrapping_mul(2u64.wrapping_sub(SIM_GAMMA.wrapping_mul(x)));
        k += 1;
    }
    x
};

fn draws(src: Gen, s0: [u32; 4], s1: [u32; 4]) -> u64 {
    match src {
        Gen::Sim => {
            let w = |s: [u32; 4]| u64::from(s[0]) | (u64::from(s[1]) << 32);
            w(s1).wrapping_sub(w(s0)).wrapping_mul(SIM_GAMMA_INV)
        }
        Gen::Pin(_) | Gen::Cursor | Gen::Shared => {
            let mut g = UnityRandom::from_state(s0);
            for n in 0..=super::MAX_CALL_DRAWS as u64 {
                if g.s == s1 {
                    return n;
                }
                g.next_u32();
            }
            0
        }
    }
}

pub fn record(world: &World, site: &str, src: Gen, s0: [u32; 4], s1: [u32; 4], at: &Location) {
    record_keyed(world, site, None, src, s0, s1, at);
}

/// [`record`] with the draw's fill key when it isn't the site (`rand::keyed_range`).
pub fn record_keyed(world: &World, site: &str, key: Option<&str>, src: Gen, s0: [u32; 4], s1: [u32; 4], at: &Location) {
    let Some(log) = world.get_resource::<RandLog>() else { return };
    let time = world.resource::<SimTime>();
    let mut o = log.0.lock().unwrap_or_else(|e| e.into_inner());
    let (gen_name, call) = match src {
        Gen::Pin(c) => ("pin", Some(c)),
        Gen::Sim => ("sim", None),
        Gen::Cursor => ("cursor", None),
        Gen::Shared => ("shared", None),
    };
    let mut rec = serde_json::json!({
        "t": o.epoch0 + time.now.as_secs_f64(),
        "site": site,
        "depth": 0,
        "s0": s0,
        "s1": s1,
        "gen": gen_name,
        "n": draws(src, s0, s1),
        "i": o.i,
        "frame": time.frame,
        "at": format!("{}:{}", at.file(), at.line()),
    });
    if let Some(c) = call {
        rec["call"] = c.into();
    }
    if let Some(k) = key {
        rec["key"] = k.into();
    }
    if let Some(tag) = world.get_resource::<super::Draws>().map(|d| d.scope).filter(|&t| t != 0) {
        rec["tag"] = tag.into();
    }
    if o.stack > 0 {
        let (stack, sys) = stack(o.stack);
        rec["stack"] = stack.into();
        rec["sys"] = sys.into();
    }
    o.i += 1;
    let mut line = rec.to_string();
    line.push('\n');
    _ = o.w.write_all(line.as_bytes());
}

/// The innermost run of rsf_server frames outside `rand` (at most `max`, the run's last kept) and
/// the run's outermost frame: below it is bevy's schedule runner or the replay driver.
fn stack(max: usize) -> (Vec<String>, String) {
    let bt = std::backtrace::Backtrace::force_capture().to_string();
    let mut run: Vec<String> = Vec::new();
    for sym in bt.lines().filter_map(|l| l.trim_start().split_once(": ").filter(|(n, _)| n.parse::<u32>().is_ok())) {
        let name = strip_hash(sym.1);
        let ours = name.starts_with("rsf_server::") || name.starts_with("<rsf_server::");
        if ours && name.contains("rsf_server::rand::") {
            continue;
        }
        if ours {
            run.push(name);
        } else if !run.is_empty() && !name.contains("{{closure}}") && !name.starts_with("core::ops::function") {
            break;
        }
    }
    let sys = run.last().cloned().unwrap_or_default();
    if run.len() > max {
        run.truncate(max.saturating_sub(1));
        run.push(sys.clone());
    }
    (run, sys)
}

fn strip_hash(s: &str) -> String {
    let s = s.trim();
    match s.rsplit_once("::h") {
        Some((head, h)) if h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit()) => head.to_owned(),
        _ => s.to_owned(),
    }
}
