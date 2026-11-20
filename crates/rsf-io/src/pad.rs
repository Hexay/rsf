//! PressurePad (BaseDetector): a root. Stepping on it (`OnObjects`, powered or not) pulses
//! `max(pressPowerAmount, input)` for `pressPowerTime` (Reserved3); while occupied and powered it
//! passes its input on. Trigger enter/leave is the host's (`io/detector.rs`).

use crate::base::{self, mark_dirty};
use crate::graph::{Io, RESERVED1, RESERVED3, RESERVED8, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};

/// `PressurePad.UnpowerTime`.
pub const UNPOWER_TIME: &str = "PressurePad.UnpowerTime";

#[derive(Debug, Clone, PartialEq)]
pub struct Pad {
    pub press_power_time: f32,
    pub press_power_amount: i32,
}

impl Default for Pad {
    fn default() -> Self {
        Self { press_power_time: 0.5, press_power_amount: 2 }
    }
}

fn pad(io: &Io, id: u64) -> Pad {
    match &io.n(id).kind {
        Kind::PressurePad(p) => p.clone(),
        _ => Pad::default(),
    }
}

fn set(io: &mut Io, id: u64, flag: i32, on: bool) {
    io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(flag, on));
}

/// port: BaseDetector.OnObjects with PressurePad's overrides (`ShouldTrigger` is true):
/// port: BaseDetector.OnEmpty
/// port: PressurePad.OnDetectorTriggered — port: PressurePad.OnDetectorReleased.
pub fn on_contents(io: &mut Io, id: u64, has: bool) {
    let f = if has { "BaseDetector.OnObjects" } else { "BaseDetector.OnEmpty" };
    traced(io, f, Some(id), Vec::new, |io| {
        set(io, id, RESERVED1, has);
        if has {
            let t = pad(io, id).press_power_time;
            io.invoke_in(id, UNPOWER_TIME, t);
        }
        set(io, id, RESERVED3, has);
        mark_dirty(io, id);
    })
}

/// port: PressurePad.UnpowerTime
pub fn unpower_time(io: &mut Io, id: u64) {
    traced(io, "PressurePad.UnpowerTime", Some(id), Vec::new, |io| {
        set(io, id, RESERVED3, false);
        mark_dirty(io, id);
    })
}

/// port: PressurePad.GetPassthroughAmount — `base.GetPassthroughAmount(0)` is BaseDetector's,
/// IOEntity's once Reserved1 holds.
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "PressurePad.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if !io.n(id).has(RESERVED1) {
            return 0;
        }
        let pass = base::get_passthrough_amount(io, id, 0);
        if io.n(id).has(RESERVED3) {
            return pad(io, id).press_power_amount.max(pass);
        }
        if io.n(id).has(RESERVED8) { pass } else { 0 }
    })
}
