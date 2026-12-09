//! TeslaCoil: powered and healthy enough (`CanDischarge`, health fraction ≥ 0.1: the host's), it
//! discharges every 0.25 s — the shock to its trigger's combat entities and the self damage are
//! the host's ([`DISCHARGE`]); Reserved1/Reserved3 = weak/strong shorting.

use crate::base;
use rsf_unity::cast::MonoClamp;
use crate::graph::{Io, ON, RESERVED1, RESERVED3, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};

/// Invoke and host request: `TeslaCoil.Discharge`.
pub const DISCHARGE: &str = "TeslaCoil.Discharge";

#[derive(Debug, Clone, PartialEq)]
pub struct Tesla {
    pub power_to_damage_ratio: f32,
    pub discharge_tick_rate: f32,
    pub max_discharge_self_damage_seconds: f32,
    pub max_damage_output: f32,
    pub power_for_heavy_shorting: i32,
    pub last_discharge_time: f32,
    /// `CanDischarge()`: `healthFraction >= 0.1`, refreshed by the host.
    pub can_discharge: bool,
}

impl Default for Tesla {
    fn default() -> Self {
        Self {
            power_to_damage_ratio: 2.0,
            discharge_tick_rate: 0.25,
            max_discharge_self_damage_seconds: 120.0,
            max_damage_output: 35.0,
            power_for_heavy_shorting: 10,
            last_discharge_time: 0.0,
            can_discharge: true,
        }
    }
}

pub fn tesla(io: &mut Io, id: u64) -> Option<&mut Tesla> {
    match &mut io.m(id).kind {
        Kind::Tesla(x) => Some(x),
        _ => None,
    }
}

/// port: TeslaCoil.ConsumptionAmount
pub fn consumption(x: &Tesla) -> i32 {
    crate::trace::mark("TeslaCoil.ConsumptionAmount");
    rsf_unity::mathf::ceil_to_int(x.max_damage_output / x.power_to_damage_ratio)
}

/// port: TeslaCoil.DesiredPower
pub fn desired_power(io: &mut Io, id: u64, input: i32) -> i32 {
    traced(io, "TeslaCoil.DesiredPower", Some(id), || vec![("inputIndex", int(input))], |io| {
        let energy = io.n(id).current_energy;
        match tesla(io, id) {
            Some(x) if x.can_discharge => energy.mono_clamp(0, consumption(x)),
            _ => 0,
        }
    })
}

/// port: TeslaCoil.UpdateFromInput
pub fn update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "TeslaCoil.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::update_from_input(io, id, amount, slot);
        let now = io.clock.time;
        let Some(x) = tesla(io, id).cloned() else { return };
        let on = amount > 0 && x.can_discharge;
        if on {
            let since = (now - x.last_discharge_time).max(0.0);
            let time = (x.discharge_tick_rate - since).min(x.discharge_tick_rate);
            io.invoke_repeating(id, DISCHARGE, time, x.discharge_tick_rate);
        } else {
            io.cancel_invoke(id, DISCHARGE);
        }
        io.flags_scope(id, Some(Send::Update), |io| {
            let n = io.m(id);
            n.set(RESERVED1, on && amount < x.power_for_heavy_shorting);
            n.set(RESERVED3, on && amount >= x.power_for_heavy_shorting);
            n.set(ON, on);
        });
    })
}

/// port: TeslaCoil.Discharge's graph side — `(shock damage, self-damage fraction of MaxHealth)`;
/// stamps `lastDischargeTime`.
pub fn discharge(io: &mut Io, id: u64) -> (f32, f32) {
    let energy = io.n(id).current_energy;
    let now = io.clock.time;
    let Some(x) = tesla(io, id) else { return (0.0, 0.0) };
    let damage = (energy as f32 * x.power_to_damage_ratio).mono_clamp(0.0, x.max_damage_output) * x.discharge_tick_rate;
    x.last_discharge_time = now;
    (damage, x.discharge_tick_rate / x.max_discharge_self_damage_seconds)
}

/// port: TeslaCoil.OnRepair — a repair that leaves the coil under max health, `can` = the
/// host's `CanDischarge()` after it: able, the circuit re-runs (even if it already was).
pub fn on_repair(io: &mut Io, id: u64, can: bool) {
    if tesla(io, id).is_none() {
        return;
    }
    set_can_discharge(io, id, can);
    if can {
        base::send_changed_to_root(io, id, true);
    }
}

/// The host's `CanDischarge()` after a health change; `true` when it went false → true or
/// true → false (Discharge / OnRepair then `SendChangedToRoot(forceUpdate: true)`).
pub fn set_can_discharge(io: &mut Io, id: u64, can: bool) -> bool {
    let Some(x) = tesla(io, id) else { return false };
    let changed = x.can_discharge != can;
    x.can_discharge = can;
    changed
}
