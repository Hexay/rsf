//! WaterTreatmentWaterCatcher (Water Treatment Plant pipe producers) and the static
//! WaterTreatmentFlowRateBroadcast it reads: it produces at the broadcast flow rate, else
//! evaporates. Not ported: the plant's WaterTreatmentWaterTank (the rate's source) and the
//! broadcast's Refresh/`force_flow_rate`, so the rate stays 0 (no world we run has a tank).

use crate::catcher::{add_resource, c, has_resource, is_full, schedule_collect};
use crate::env::Env;
use crate::graph::{Io, RESERVED3, RESERVED9, Send};
use crate::liquid::{l, lm, remove_item};
use crate::trace::traced;

/// port: WaterTreatmentWaterCatcher.ServerInit — after WaterCatcher's.
pub fn server_init(io: &mut Io) {
    io.world.treatment_receivers += 1;
}

/// port: WaterTreatmentWaterCatcher.DoServerDestroy — after WaterCatcher's.
pub fn do_server_destroy(io: &mut Io) {
    io.world.treatment_receivers -= 1;
}

/// port: WaterTreatmentWaterCatcher.ToggleProducing — `Reserved3` = the plant flows.
pub fn toggle_producing(io: &mut Io, id: u64) {
    let on = io.world.treatment_flow_rate > 0.0;
    io.flags_scope(id, Some(Send::Flags), |io| io.m(id).set(RESERVED3, on));
}

/// port: WaterTreatmentWaterCatcher.CollectWater — the flow rate's share of the next interval in,
/// else `evaporationPerMinute`'s out.
pub fn collect_water(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "WaterTreatmentWaterCatcher.CollectWater", Some(id), Vec::new, |io| {
        let rate = io.world.treatment_flow_rate;
        if c(io, id).do_dripping_flags {
            let drip = io.n(id).has(RESERVED3) && has_resource(io, id) && l(io, id).push_targets.is_empty() && rate > 0.0;
            io.flags_scope(id, Some(Send::Flags), |io| io.m(id).set(RESERVED9, drip));
        }
        toggle_producing(io, id);
        let next = schedule_collect(io, env, id, "WaterTreatmentWaterCatcher.CollectWater");
        if is_full(io, id) {
            return;
        }
        if rate > 0.0 {
            add_resource(io, id, (rate * (next / 60.0)).ceil() as i32);
        } else {
            let amount = (io.world.evaporation_per_minute * (next / 60.0)).ceil();
            remove_resource(io, id, amount);
        }
    })
}

/// port: WaterTreatmentWaterCatcher.RemoveResource
fn remove_resource(io: &mut Io, id: u64, amount: f32) {
    if !has_resource(io, id) {
        return;
    }
    let x = lm(io, id);
    x.dirty = true;
    let left = x.item.as_mut().map_or(0, |i| {
        i.amount -= amount.round_ties_even() as i32;
        i.amount
    });
    if left <= 0 {
        remove_item(io, id);
    }
}
