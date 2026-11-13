//! WaterCatcher (water catchers, oil pumps, monument collectors): the collect clock on
//! `WaterCatcher.CollectWorkQueue`, its draws and flags. Catchers live in [`Io::catchers`], outside
//! the power graph: LiquidContainer's fluid IO is not ported, so their pipes stay invisible. The
//! liquid itself (IsFull, climate, the outside test, `AddResource`) is the host's:
//! [`ADD_RESOURCE`] / [`COLLECT`] in `host_invokes`.

use crate::env::Env;
use crate::graph::{Io, RESERVED3, RESERVED4, RESERVED9, Send};
use crate::trace::traced;
use crate::workq::Which;

/// Host: `AddResource(1)` (ServerInit).
pub const ADD_RESOURCE: &str = "WaterCatcher.AddResource";
/// Host: `CollectWater` past the draw (`IsFull`, the collection rate, `AddResource`).
pub const COLLECT: &str = "WaterCatcher.CollectWater";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Catcher {
    pub flags: i32,
    /// `TimeUntil nextCollect`'s stored `Time.time`.
    pub next_collect: f32,
    pub override_collect_interval: f32,
    pub conditional_spawning: bool,
    pub do_dripping_flags: bool,
    pub required_powergrid_stage: i32,
    /// `hasResource()` and `pushTargets.Count` (the host's inventory and fluid outputs).
    pub has_resource: bool,
    pub push_targets: i32,
}

/// The runtime types ported here (WaterTreatmentWaterCatcher overrides both and is not).
pub fn is_catcher(ty: &str) -> bool {
    ty == "WaterCatcher"
}

fn c(io: &Io, id: u64) -> &Catcher {
    &io.catchers[&id]
}

fn cm(io: &mut Io, id: u64) -> &mut Catcher {
    io.catchers.get_mut(&id).unwrap_or_else(|| panic!("water catcher {id} missing"))
}

/// `StartSetFlags(SendNetworkUpdate_Flags)` setting one flag.
fn set_flag(io: &mut Io, id: u64, f: i32, on: bool) {
    let p = cm(io, id);
    let before = p.flags;
    p.flags = if on { p.flags | f } else { p.flags & !f };
    if p.flags != before {
        io.send(id, Send::Flags);
    }
}

fn interval(c: &Catcher) -> f32 {
    if c.override_collect_interval > 0.0 { c.override_collect_interval } else { 60.0 }
}

/// `nextCollect = interval + Random.Range(0, interval * 0.1)` drawn in `site`.
fn schedule(io: &mut Io, env: &mut dyn Env, id: u64, site: &'static str) {
    let num = interval(c(io, id));
    let r = io.range(env, site, id, 0.0, num * 0.1);
    let t = io.clock.time;
    cm(io, id).next_collect = t + (num + r);
}

/// port: WaterCatcher.ServerInit — `AddResource(1)`, the first collect a minute (+ up to 10 %)
/// away, queued, `Reserved4` = needs the powergrid. Oil pumps' receiver registration is not ported.
pub fn server_init(io: &mut Io, env: &mut dyn Env, id: u64) {
    io.host_invokes.push((id, ADD_RESOURCE));
    schedule(io, env, id, "WaterCatcher.ServerInit");
    io.work.get(Which::Catcher).add(id);
    let on = c(io, id).required_powergrid_stage > 0;
    set_flag(io, id, RESERVED4, on);
}

/// port: WaterCatcher.WaterCatcherWorkQueue.RunJob — collects once `nextCollect` is due.
pub fn run_job(io: &mut Io, env: &mut dyn Env, id: u64) {
    if c(io, id).next_collect - io.clock.time <= 0.0 {
        collect_water(io, env, id);
    }
}

/// port: WaterCatcher.CollectWater — the dripping flag, the conditional-spawning gate, the next
/// collect's draw; the rest is the host's ([`COLLECT`]).
pub fn collect_water(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "WaterCatcher.CollectWater", Some(id), Vec::new, |io| {
        let p = c(io, id).clone();
        let produce = p.flags & RESERVED3 != 0;
        if p.do_dripping_flags {
            set_flag(io, id, RESERVED9, produce && p.has_resource && p.push_targets == 0);
        }
        if !io.world.force_enable_conditional_spawning && p.conditional_spawning && !produce {
            return;
        }
        schedule(io, env, id, "WaterCatcher.CollectWater");
        io.host_invokes.push((id, COLLECT));
    })
}

/// port: WaterCatcher.DoServerDestroy — out of the queue (oil receivers are not ported).
pub fn do_server_destroy(io: &mut Io, id: u64) {
    io.work.get(Which::Catcher).remove(id);
    io.catchers.remove(&id);
    io.sends.retain(|&(s, _)| s != id);
}
