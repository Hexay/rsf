//! WaterTreatmentWaterTank (the Water Treatment Plant's spinner tank): its gearbox's kinetic
//! `IOInput` raises `Pressure` up to `maximumPressure`, which decays 10 s after the last rise; the
//! flow rate it gives feeds WaterTreatmentFlowRateBroadcast (`crate::treatment`). Host parts: the
//! Pressure sync var (auto-saved) and the `force_pressure` / `debug_wtp_pressure` commands.

use crate::graph::{Io, ON, Send};
use crate::kind::Kind;
use rsf_vectors::cs_format::single;
use crate::trace::{float, int, traced};

/// `InvokeRepeating(TickWaterPressure, 5, 5)` from ServerInit.
pub const TICK_WATER_PRESSURE: &str = "TickWaterPressure";
/// `timeSinceLastPressureIncrease` before the pressure decays.
const DECAY_AFTER: f32 = 10.0;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tank {
    /// `Pressure` (sync var 0, auto-saved).
    pub pressure: f32,
    pub flow_rate_per_minute: f32,
    /// `timeSinceLastPressureIncrease`'s stamp: `Time.time` when it was set to 0.
    pub last_increase: f32,
    pub latest_flow_rate: i32,
    /// `broadcaster != null` (the prefab's WaterTreatmentFlowRateBroadcast).
    pub broadcaster: bool,
    /// `QueueSyncVar(Pressure)` since the host last sent it.
    pub synced: bool,
}

impl Tank {
    /// `set_Pressure`: the sync var queues on a change.
    fn set_pressure(&mut self, v: f32) {
        if self.pressure.to_bits() != v.to_bits() {
            self.pressure = v;
            self.synced = true;
        }
    }
}

pub fn t(io: &mut Io, id: u64) -> &mut Tank {
    match &mut io.m(id).kind {
        Kind::Tank(x) => x,
        k => panic!("{id} is not a WaterTreatmentWaterTank: {k:?}"),
    }
}

/// port: WaterTreatmentWaterTank.get_PressureAsPercentage
pub fn pressure_as_percentage(io: &mut Io, id: u64) -> f32 {
    traced(io, "WaterTreatmentWaterTank.get_PressureAsPercentage", Some(id), Vec::new, |io| {
        (t(io, id).pressure / io.world.tank_maximum_pressure).clamp(0.0, 1.0)
    })
}

/// `set_Pressure` from outside the class (the vector bench's invoker).
pub fn set_pressure(io: &mut Io, id: u64, v: f32) {
    t(io, id).set_pressure(v);
}

/// `force_pressure`'s body (its port tag: host `io::treatment_cmd`): every tank's Pressure and
/// rise stamp, the reply.
pub fn force_pressure(io: &mut Io, arg: &str, v: i32) -> String {
    traced(io, "WaterTreatmentWaterTank.force_pressure", None, || vec![("arg", arg.into())], |io| {
        let (ids, now) = (io.nodes.ids_of(|k| matches!(k, Kind::Tank(_))), io.clock.time);
        for &id in &ids {
            let x = t(io, id);
            x.set_pressure(v as f32);
            x.last_increase = now;
        }
        format!("Forced pressure to ({v}) for ({}) water tanks.", ids.len())
    })
}

/// `debug_wtp_pressure`'s reply (its port tag: host `io::treatment_cmd`); tanks in id order, vanilla's
/// `FindObjectsSortMode.None` has none.
pub fn debug_pressure(io: &mut Io) -> String {
    traced(io, "WaterTreatmentWaterTank.debug_wtp_pressure", None, || vec![("arg", "".into())], debug_text)
}

fn debug_text(io: &mut Io) -> String {
    let mut text = String::from("WaterTreatmentPlant WaterTank Pressures:\n");
    for id in io.nodes.ids_of(|k| matches!(k, Kind::Tank(_))) {
        let on = if io.n(id).has(ON) { "True" } else { "False" };
        let x = t(io, id);
        let (p, f) = (single(x.pressure), single(x.flow_rate_per_minute));
        text += &format!("Water Tank id:{id} Current Pressure: {p}, Is On: {on}, Flow Rate per Minute: {f}\n");
    }
    let w = &io.world;
    text += &format!(
        "ConVar settings: maxPressure: {}, maxFlowRatePerMinute: {}, pressureDecayPerMinute: {}\n",
        single(w.tank_maximum_pressure),
        single(w.tank_max_flow_rate_per_minute),
        single(w.tank_pressure_decay_per_minute)
    );
    text
}

/// WaterTreatmentWaterTank.ServerInit after IOEntity's and its `Pressure = 0` (its port tag and
/// that call: host `io::tank`).
pub fn server_init(io: &mut Io, id: u64) {
    let x = t(io, id);
    x.flow_rate_per_minute = 0.0;
    if x.broadcaster {
        crate::treatment::set_water_tank(io, id);
    }
    io.invoke_repeating(id, TICK_WATER_PRESSURE, 5.0, 5.0);
}

/// WaterTreatmentWaterTank.DoServerDestroy after IOEntity's, once the node left the graph (its
/// port tag: host `io::tank`); every tank has its broadcaster.
pub fn do_server_destroy(io: &mut Io, id: u64) {
    io.cancel_invoke(id, TICK_WATER_PRESSURE);
    crate::treatment::clean_up(io, id);
}

/// port: WaterTreatmentWaterTank.ResetIOState
pub fn reset_io_state(io: &mut Io, id: u64) {
    traced(io, "WaterTreatmentWaterTank.ResetIOState", Some(id), Vec::new, |io| {
        let x = t(io, id);
        x.set_pressure(0.0);
        x.flow_rate_per_minute = 0.0;
        io.m(id).set(ON, false);
        io.send(id, Send::Flags);
        crate::base::reset_io_state(io, id);
    })
}

/// port: WaterTreatmentWaterTank.IOInput — positive energy raises the pressure (all of it passed
/// back once at `maximumPressure`).
pub fn io_input(io: &mut Io, id: u64, ty: i32, amount: f32, slot: i32) -> f32 {
    traced(io, "WaterTreatmentWaterTank.IOInput", Some(id), || vec![("inputType", int(ty)), ("inputAmount", float(amount)), ("slot", int(slot))], |io| {
        if amount <= 0.0 {
            return amount;
        }
        let (max, now) = (io.world.tank_maximum_pressure, io.clock.time);
        let x = t(io, id);
        if x.pressure <= 0.0 {
            x.set_pressure(0.0);
        }
        if x.pressure >= max {
            return amount;
        }
        x.set_pressure((x.pressure + amount).min(max));
        x.last_increase = now;
        0.0
    })
}

/// port: WaterTreatmentWaterTank.TickWaterPressure — the decay once 10 s passed without a rise,
/// the flow rate (a broadcast Refresh when its ceiling moved), On = pressure left.
pub fn tick_water_pressure(io: &mut Io, id: u64) {
    traced(io, "WaterTreatmentWaterTank.TickWaterPressure", Some(id), Vec::new, |io| {
        let (now, decay, max_flow) = (io.clock.time, io.world.tank_pressure_decay_per_minute, io.world.tank_max_flow_rate_per_minute);
        let x = t(io, id);
        if now - x.last_increase >= DECAY_AFTER {
            // Mono: the quotient stays wide until the store
            let p = (x.pressure as f64 - decay as f64 / 12.0) as f32;
            x.set_pressure(p);
            x.set_pressure(x.pressure.max(0.0));
        }
        // Mathf.Lerp(0, maxFlowRatePerMinute, PressureAsPercentage)
        let pct = pressure_as_percentage(io, id);
        let x = t(io, id);
        x.flow_rate_per_minute = max_flow * pct;
        let num = rsf_unity::mathf::ceil_to_int(x.flow_rate_per_minute);
        let refresh = num != x.latest_flow_rate;
        x.latest_flow_rate = num;
        let on = x.pressure > 0.0;
        if refresh {
            crate::treatment::refresh(io);
        }
        io.m(id).set(ON, on);
        io.send(id, Send::Flags);
        crate::base::mark_dirty(io, id);
    })
}

/// port: WaterTreatmentWaterTank.GetPassthroughAmount
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "WaterTreatmentWaterTank.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |_| 1)
}
