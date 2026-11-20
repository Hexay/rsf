//! ReactiveTarget: a root that, lowered (not On), passes its powered input on; knocked down it
//! bursts `activationPowerAmount` for `activationPowerTime`. Input 1 resets it, input 2 lowers it.
//! Hits (`OnHitShared`'s knockdown health) come from the host through [`on_hit`].

use crate::base::{self, mark_dirty_force_update_outputs};
use crate::device::Device;
use crate::graph::{Io, ON, RESERVED1, RESERVED8, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};

/// `QueueReset`'s `Invoke(ResetTarget, …)`.
pub const RESET_TARGET: &str = "ResetTarget";

#[derive(Debug, Clone, PartialEq)]
pub struct Reactive {
    pub activation_power_time: f32,
    pub activation_power_amount: i32,
    pub knockdown_health: f32,
    pub last_toggle_time: f32,
    pub input_reset: i32,
    pub input_lower: i32,
}

impl Default for Reactive {
    fn default() -> Self {
        Self { activation_power_time: 0.5, activation_power_amount: 1, knockdown_health: 100.0, last_toggle_time: f32::NEG_INFINITY, input_reset: 0, input_lower: 0 }
    }
}

fn r(io: &Io, id: u64) -> &Reactive {
    match &io.n(id).kind {
        Kind::Device(Device::Reactive(x)) => x,
        k => std::panic::panic_any(format!("{}class {k:?}", crate::kind::UNPORTED)),
    }
}

fn r_mut(io: &mut Io, id: u64) -> &mut Reactive {
    match &mut io.m(id).kind {
        Kind::Device(Device::Reactive(x)) => x,
        k => std::panic::panic_any(format!("{}class {k:?}", crate::kind::UNPORTED)),
    }
}

/// port: ReactiveTarget.IsLowered
pub fn is_lowered(io: &Io, id: u64) -> bool {
    !io.n(id).has(ON)
}

/// port: ReactiveTarget.IsKnockedDown
pub fn is_knocked_down(io: &Io, id: u64) -> bool {
    is_lowered(io, id) && io.n(id).has(RESERVED1)
}

/// port: ReactiveTarget.CanToggle — `Time.time > lastToggleTime + (reset input ? 0.25 : 1)`.
pub fn can_toggle(io: &mut Io, id: u64) -> bool {
    traced(io, "ReactiveTarget.CanToggle", Some(id), Vec::new, |io| {
        let x = r(io, id);
        let num = if x.input_reset > 0 { 0.25 } else { 1.0 };
        f64::from(io.clock.time) > f64::from(x.last_toggle_time) + num
    })
}

/// port: ReactiveTarget.CanLower
pub fn can_lower(io: &mut Io, id: u64) -> bool {
    traced(io, "ReactiveTarget.CanLower", Some(id), Vec::new, |io| {
        let x = r(io, id);
        x.input_lower > x.input_reset || x.input_reset == 0
    })
}

/// port: ReactiveTarget.CanReset
pub fn can_reset(io: &mut Io, id: u64) -> bool {
    traced(io, "ReactiveTarget.CanReset", Some(id), Vec::new, |io| {
        let x = r(io, id);
        x.input_reset > x.input_lower || x.input_lower == 0
    })
}

/// port: ReactiveTarget.SendPowerBurst
pub fn send_power_burst(io: &mut Io, id: u64) {
    traced(io, "ReactiveTarget.SendPowerBurst", Some(id), Vec::new, |io| {
        let t = io.clock.time;
        r_mut(io, id).last_toggle_time = t;
        mark_dirty_force_update_outputs(io, id);
        let after = r(io, id).activation_power_time * 1.01;
        io.invoke_in(id, "MarkDirtyForceUpdateOutputs", after);
    })
}

/// port: ReactiveTarget.QueueReset
pub fn queue_reset(io: &mut Io, id: u64) {
    traced(io, "ReactiveTarget.QueueReset", Some(id), Vec::new, |io| {
        let t = if r(io, id).input_reset > 0 { 0.25 } else { 6.0 };
        io.invoke_in(id, RESET_TARGET, t);
    })
}

/// port: ReactiveTarget.ResetTarget (also RPC_Reset)
pub fn reset_target(io: &mut Io, id: u64) {
    traced(io, "ReactiveTarget.ResetTarget", Some(id), Vec::new, |io| {
        if !(is_lowered(io, id) && can_toggle(io, id) && can_reset(io, id)) {
            return;
        }
        io.cancel_invoke(id, RESET_TARGET);
        io.flags_scope(id, Some(Send::Update), |io| {
            io.m(id).set(ON, true);
            io.m(id).set(RESERVED1, false);
        });
        r_mut(io, id).knockdown_health = 100.0;
        send_power_burst(io, id);
    })
}

/// port: ReactiveTarget.LowerTarget (also RPC_Lower)
pub fn lower_target(io: &mut Io, id: u64) {
    traced(io, "ReactiveTarget.LowerTarget", Some(id), Vec::new, |io| {
        if is_knocked_down(io, id) || !can_toggle(io, id) || !can_lower(io, id) {
            return;
        }
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, false));
        send_power_burst(io, id);
    })
}

/// What a hit did (`OnHitShared` after the collider checks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// Knocked down or lowered: nothing.
    Ignored,
    /// Health left: the host sends `HitEffect`.
    Damaged,
    /// Knocked down: the host runs the knockdown effect (the update is queued here).
    KnockedDown,
}

/// `OnHitShared` returns void: no traced value.
impl crate::trace::ToVal for Hit {
    fn to_val(&self) -> Option<serde_json::Value> {
        None
    }
}

/// port: ReactiveTarget.OnHitShared's health part — `damage` already scaled (turret scale,
/// ×2 on the bullseye); effects, `Hurt(1)` and the RPC are the host's.
pub fn on_hit(io: &mut Io, id: u64, damage: f32) -> Hit {
    traced(io, "ReactiveTarget.OnHitShared", Some(id), || vec![("damage", crate::trace::float(damage))], |io| {
        if is_knocked_down(io, id) || is_lowered(io, id) {
            return Hit::Ignored;
        }
        let x = r_mut(io, id);
        x.knockdown_health -= damage;
        if x.knockdown_health > 0.0 {
            return Hit::Damaged;
        }
        io.flags_scope(id, Some(Send::Update), |io| {
            io.m(id).set(ON, false);
            io.m(id).set(RESERVED1, true);
        });
        queue_reset(io, id);
        send_power_burst(io, id);
        io.send(id, Send::Update);
        Hit::KnockedDown
    })
}

/// port: ReactiveTarget.UpdateFromInput
pub fn update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "ReactiveTarget.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| match slot {
        0 => base::update_from_input(io, id, amount, slot),
        1 => {
            r_mut(io, id).input_reset = amount;
            if amount > 0 {
                reset_target(io, id);
            }
        }
        2 => {
            r_mut(io, id).input_lower = amount;
            if amount > 0 {
                lower_target(io, id);
            }
        }
        _ => {}
    })
}

/// port: ReactiveTarget.GetPassthroughAmount — the base's for slot 0 whatever `slot` is.
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "ReactiveTarget.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if !is_lowered(io, id) {
            return 0;
        }
        if io.n(id).has(RESERVED8) {
            return base::get_passthrough_amount(io, id, 0);
        }
        let x = r(io, id);
        let burst = f64::from(io.clock.time) < f64::from(x.last_toggle_time) + f64::from(x.activation_power_time);
        if is_knocked_down(io, id) && burst { x.activation_power_amount } else { 0 }
    })
}
