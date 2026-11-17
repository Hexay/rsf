//! LaserDetector (BaseDetector): while powered and its trigger holds something, a 1 s
//! `VisibilityCheck` (the host's spherecast along the beam, [`Env::laser_sees`]) sets Reserved12;
//! Reserved12 passes `currentEnergy` on. Trigger enter/leave is the host's (`io/detector.rs`).

use crate::base::{self, mark_dirty};
use crate::env::Env;
use crate::graph::{Io, RESERVED1, RESERVED8, Send};
use crate::trace::{int, traced};

/// `LaserDetector.Flag_Triggered`.
pub const RESERVED12: i32 = 0x20_0000;

/// `LaserDetector.VisibilityCheck`, a host invoke (it traces).
pub const VISIBILITY_CHECK: &str = "LaserDetector.VisibilityCheck";

fn set_triggered(io: &mut Io, id: u64, on: bool) {
    io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED12, on));
}

/// port: LaserDetector.GetPassthroughAmount
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "LaserDetector.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if io.n(id).has(RESERVED12) { io.n(id).current_energy } else { 0 }
    })
}

/// port: LaserDetector.OnFlagsChanged — powered with contents: check now and every second.
pub fn on_flags_changed(io: &mut Io, id: u64, _old: i32) {
    traced(io, "LaserDetector.OnFlagsChanged", Some(id), || vec![("old", int(_old))], |io| {
        let n = io.n(id);
        if n.has(RESERVED8) && n.has(RESERVED1) {
            io.invoke_repeating(id, VISIBILITY_CHECK, 0.0, 1.0);
        } else {
            io.cancel_invoke(id, VISIBILITY_CHECK);
        }
    })
}

/// port: LaserDetector.VisibilityCheck — `None` from the host: `entityContents` is null.
pub fn visibility_check(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "LaserDetector.VisibilityCheck", Some(id), Vec::new, |io| {
        let Some(seen) = env.laser_sees(id) else { return };
        set_triggered(io, id, seen);
        mark_dirty(io, id);
    })
}

/// port: LaserDetector.OnEmpty — port: BaseDetector.OnEmpty first.
pub fn on_empty(io: &mut Io, id: u64) {
    traced(io, "LaserDetector.OnEmpty", Some(id), Vec::new, |io| {
        crate::detector::detector_on_contents(io, id, "BaseDetector.OnEmpty", false);
        set_triggered(io, id, false);
        mark_dirty(io, id);
    })
}

/// port: LaserDetector.UpdateHasPower — `SetFlag(Reserved8)` runs OnFlagsChanged; no input
/// clears Reserved12.
pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "LaserDetector.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        let old = io.n(id).flags;
        base::update_has_power(io, id, amount, slot);
        if io.n(id).flags != old {
            on_flags_changed(io, id, old);
        }
        if amount == 0 {
            set_triggered(io, id, false);
        }
    })
}
