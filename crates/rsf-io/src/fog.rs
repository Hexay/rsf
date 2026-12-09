//! FogMachine / SnowMachine power: input 0 (level), 1 (on pulse), 2 (off pulse) start and stop
//! the fog loop (`StartFogging` every `fogLength - 1` s while On). Each round burns fuel (slot 0
//! of the host's inventory, mirrored into `fuel`), blasts the nozzle (R6) and holds the fog field
//! (R10) for `fogLength`. Consumes nothing. `AlwaysOn` (R11) needs creative mode: never.

use crate::env::Env;
use crate::graph::{Io, ON, RESERVED5, RESERVED6, RESERVED9, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};

const RESERVED10: i32 = 0x40000;

pub const START_FOGGING: &str = "FogMachine.StartFogging";
pub const CHECK_TRIGGER: &str = "FogMachine.CheckTrigger";
pub const ENABLE_FOG_FIELD: &str = "FogMachine.EnableFogField";
pub const DISABLE_NOZZLE: &str = "FogMachine.DisableNozzle";
pub const FINISH_FOGGING: &str = "FogMachine.FinishFogging";
/// Host request: `slot.UseItem(fuel_used)` on the inventory's slot 0 (then `fuel_used = 0`).
pub const USE_FUEL: &str = "FogMachine.UseFuel";

#[derive(Debug, Clone, PartialEq)]
pub struct Fog {
    pub fog_length: f32,
    pub nozzle_blast_duration: f32,
    pub fuel_per_sec: f32,
    pub pending_fuel: f32,
    /// Slot 0's amount (the host's inventory; 0 when empty).
    pub fuel: i32,
    /// Fuel burnt since the host last took it.
    pub fuel_used: i32,
}

impl Default for Fog {
    fn default() -> Self {
        Self { fog_length: 60.0, nozzle_blast_duration: 5.0, fuel_per_sec: 1.0, pending_fuel: 0.0, fuel: 0, fuel_used: 0 }
    }
}

fn fog(io: &mut Io, id: u64) -> Option<&mut Fog> {
    match &mut io.m(id).kind {
        Kind::Fog(x) => Some(x),
        _ => None,
    }
}

fn fog_length(io: &mut Io, id: u64) -> f32 {
    fog(io, id).map_or(60.0, |x| x.fog_length)
}

/// port: FogMachine.HasFuel
pub fn has_fuel(io: &mut Io, id: u64) -> bool {
    fog(io, id).is_some_and(|x| x.fuel >= 1)
}

/// port: FogMachine.UseFuel
fn use_fuel(io: &mut Io, id: u64, seconds: f32) -> bool {
    let Some(x) = fog(io, id).filter(|x| x.fuel >= 1) else { return false };
    x.pending_fuel += seconds * x.fuel_per_sec;
    if x.pending_fuel >= 1.0 {
        let n = rsf_unity::mathf::floor_to_int(x.pending_fuel);
        x.fuel -= n;
        x.fuel_used += n;
        x.pending_fuel -= n as f32;
        io.host_invokes.push((id, USE_FUEL));
    }
    true
}

/// `Set(On, true)` + `InvokeRepeating(StartFogging, 0, fogLength - 1)` when idle and fuelled, or
/// `CancelInvoke` + `Set(On, false)` when On: UpdateHasPower's and the RPCs' shared tail.
pub fn switch(io: &mut Io, id: u64, on: bool) {
    io.flags_scope(id, Some(Send::Update), |io| {
        let (emitting, is_on) = (io.n(id).has(RESERVED6), io.n(id).has(ON));
        if on {
            if !emitting && !is_on && has_fuel(io, id) {
                io.m(id).set(ON, true);
                let repeat = fog_length(io, id) - 1.0;
                io.invoke_repeating(id, START_FOGGING, 0.0, repeat);
            }
        } else if is_on {
            io.cancel_invoke(id, START_FOGGING);
            io.m(id).set(ON, false);
        }
    })
}

/// port: FogMachine.UpdateHasPower
pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "FogMachine.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        crate::base::update_has_power(io, id, amount, slot);
        let on = match slot {
            0 => amount > 0,
            1 | 2 if amount == 0 => return,
            1 => true,
            _ => false,
        };
        switch(io, id, on);
    })
}

/// port: FogMachine.StartFogging
pub fn start_fogging(io: &mut Io, id: u64) {
    traced(io, "FogMachine.StartFogging", Some(id), Vec::new, |io| {
        let fuelled = io.flags_scope(id, Some(Send::Update), |io| {
            if !use_fuel(io, id, 1.0) {
                io.cancel_invoke(id, START_FOGGING);
                io.m(id).set(ON, false);
                return false;
            }
            io.m(id).set(RESERVED6, true);
            true
        });
        if !fuelled {
            return;
        }
        let (nozzle, length) = fog(io, id).map_or((5.0, 60.0), |x| (x.nozzle_blast_duration, x.fog_length));
        io.invoke_in(id, ENABLE_FOG_FIELD, 1.0);
        io.invoke_in(id, DISABLE_NOZZLE, nozzle);
        io.invoke_in(id, FINISH_FOGGING, length);
    })
}

/// port: FogMachine.EnableFogField — SnowMachine's temperature trigger is the host's (not ported).
pub fn enable_fog_field(io: &mut Io, id: u64) {
    traced(io, "FogMachine.EnableFogField", Some(id), Vec::new, |io| io.set_flag(id, RESERVED10, true))
}

/// port: FogMachine.DisableNozzle
pub fn disable_nozzle(io: &mut Io, id: u64) {
    traced(io, "FogMachine.DisableNozzle", Some(id), Vec::new, |io| io.set_flag(id, RESERVED6, false))
}

/// port: FogMachine.FinishFogging
pub fn finish_fogging(io: &mut Io, id: u64) {
    traced(io, "FogMachine.FinishFogging", Some(id), Vec::new, |io| io.set_flag(id, RESERVED10, false))
}

/// port: FogMachine.SetMotionDetection — after its `CanBuild`.
pub fn set_motion_detection(io: &mut Io, env: &mut dyn Env, id: u64, on: bool) {
    io.flags_scope(id, Some(Send::Update), |io| {
        io.m(id).set(RESERVED9, on);
        if on {
            io.m(id).set(ON, false);
        }
    });
    update_motion_mode(io, env, id);
}

/// port: FogMachine.UpdateMotionMode — also its PostServerLoad's.
pub fn update_motion_mode(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "FogMachine.UpdateMotionMode", Some(id), Vec::new, |io| {
        if io.n(id).has(RESERVED9) {
            let delay = io.range(env, "FogMachine.UpdateMotionMode", id, 0.0, 1.5);
            io.invoke_randomized(id, CHECK_TRIGGER, delay, 1.0, 0.5);
        } else {
            io.cancel_invoke(id, CHECK_TRIGGER);
        }
    })
}

/// port: FogMachine.CheckTrigger — the trigger's players are the host's ([`Env::fog_motion_sees`]).
pub fn check_trigger(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "FogMachine.CheckTrigger", Some(id), Vec::new, |io| {
        if !io.n(id).has(RESERVED6) && env.fog_motion_sees(id) {
            start_fogging(io, id);
        }
    })
}

/// port: FogMachine.PostServerLoad — R10/R6 off, R5 = HasFuel, the loop again when On, then the
/// motion check.
pub fn post_server_load(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "FogMachine.PostServerLoad", Some(id), Vec::new, |io| {
        io.flags_scope(id, Some(Send::Update), |io| {
            io.m(id).set(RESERVED10, false);
            io.m(id).set(RESERVED6, false);
            let fuel = has_fuel(io, id);
            io.m(id).set(RESERVED5, fuel);
        });
        if io.n(id).has(ON) {
            let repeat = fog_length(io, id) - 1.0;
            io.invoke_repeating(id, START_FOGGING, 0.0, repeat);
        }
        update_motion_mode(io, env, id);
    })
}

/// The host's slot-0 amount, polled.
pub fn set_fuel(io: &mut Io, id: u64, amount: i32) {
    if let Some(x) = fog(io, id) {
        x.fuel = amount;
    }
}

/// The fuel burnt since the last call ([`USE_FUEL`]).
pub fn take_used(io: &mut Io, id: u64) -> i32 {
    fog(io, id).map_or(0, |x| std::mem::take(&mut x.fuel_used))
}
