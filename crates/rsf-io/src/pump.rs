//! WaterPump: a powered LiquidContainer filling itself from the water under it.

use crate::env::Env;
use crate::graph::{Io, RESERVED8};
use crate::liquid::{self, l};
use crate::trace::traced;

#[derive(Debug, Clone, PartialEq)]
pub struct Pump {
    pub pump_interval: f32,
    pub amount_per_pump: i32,
    pub power_consumption: i32,
}

impl Default for Pump {
    fn default() -> Self {
        Self { pump_interval: 20.0, amount_per_pump: 30, power_consumption: 5 }
    }
}

pub const CREATE_WATER: &str = "CreateWater";

fn pump(io: &Io, id: u64) -> &Pump {
    l(io, id).pump.as_ref().unwrap_or_else(|| panic!("{id} is not a WaterPump"))
}

/// port: WaterPump.CreateWater — `AmountPerPump` of `WaterResource.SV_GetAtPoint` (the host's).
pub fn create_water(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "WaterPump.CreateWater", Some(id), Vec::new, |io| {
        let x = l(io, id);
        if x.item.as_ref().is_some_and(|i| i.amount >= x.max_stack) {
            return;
        }
        let Some(short) = env.water_at(id) else { return };
        let n = pump(io, id).amount_per_pump;
        liquid::add_item(io, id, &short, n);
        liquid::update_on_flag(io, id);
    })
}

/// port: WaterPump.OnFlagsChanged — pumping while it has power.
pub fn on_flags_changed(io: &mut Io, id: u64, old: i32) {
    let next = io.n(id).flags;
    let args = || vec![("old", crate::trace::int(old)), ("next", crate::trace::int(next))];
    traced(io, "WaterPump.OnFlagsChanged", Some(id), args, |io| {
        let on = next & RESERVED8 != 0;
        if (old & RESERVED8 != 0) == on {
            return;
        }
        let t = pump(io, id).pump_interval;
        let invoking = io.is_invoking(id, CREATE_WATER);
        if on && !invoking {
            io.invoke_randomized(id, CREATE_WATER, t, t, t * 0.1);
        } else if !on && invoking {
            io.cancel_invoke(id, CREATE_WATER);
        }
        if on {
            crate::base::mark_dirty_force_update_outputs(io, id);
        }
    })
}

/// port: WaterPump.GetPassthroughAmount
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "WaterPump.GetPassthroughAmount", Some(id), || vec![("outputSlot", crate::trace::int(slot))], |io| {
        crate::base::clamp(liquid::get_liquid_count(io, id), 0, l(io, id).max_output_flow)
    })
}

/// port: WaterPump.UpdateOutputs — always re-pushes.
pub fn update_outputs(io: &mut Io, id: u64) {
    traced(io, "WaterPump.UpdateOutputs", Some(id), Vec::new, |io| {
        io.m(id).ensure_outputs_updated = true;
        liquid::update_outputs(io, id);
    })
}
