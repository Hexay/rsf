//! WaterTreatmentWaterCatcher (Water Treatment Plant pipe producers) and the static
//! WaterTreatmentFlowRateBroadcast it reads: it produces at the broadcast flow rate (the sum of the
//! tanks' flow rates, `crate::tank`), else evaporates. `force_flow_rate` is the host's.

use crate::catcher::{add_resource, c, has_resource, is_full, schedule_collect};
use crate::env::Env;
use crate::graph::{Io, RESERVED3, RESERVED9, Send};
use crate::liquid::{l, lm, remove_item};
use crate::trace::traced;

/// port: WaterTreatmentFlowRateBroadcast.SetWaterTank
pub fn set_water_tank(io: &mut Io, tank: u64) {
    crate::trace::mark("WaterTreatmentFlowRateBroadcast.SetWaterTank");
    if !io.world.treatment_tanks.contains(&tank) {
        io.world.treatment_tanks.push(tank);
    }
    refresh(io);
}

/// port: WaterTreatmentFlowRateBroadcast.CleanUp — ListHashSet.Remove: the last takes its place.
pub fn clean_up(io: &mut Io, tank: u64) {
    if let Some(i) = io.world.treatment_tanks.iter().position(|&x| x == tank) {
        io.world.treatment_tanks.swap_remove(i);
    }
}

/// port: WaterTreatmentFlowRateBroadcast.Refresh — the forced rate, else the tanks' flow rates
/// summed in broadcaster order, capped at `maxFlowRatePerMinute`.
pub fn refresh(io: &mut Io) {
    traced(io, "WaterTreatmentFlowRateBroadcast.Refresh", None, Vec::new, |io| {
        let (forced, cap) = (io.world.treatment_forced_flow_rate, io.world.tank_max_flow_rate_per_minute);
        if forced >= 0.0 {
            io.world.treatment_flow_rate = forced;
            return;
        }
        let tanks = io.world.treatment_tanks.iter().filter_map(|id| match io.nodes.get(id).map(|n| &n.kind) {
            Some(crate::kind::Kind::Tank(x)) => Some(x.flow_rate_per_minute),
            _ => None,
        });
        let rate = tanks.fold(0.0f32, |a, x| a + x);
        io.world.treatment_flow_rate = rate.min(cap);
    })
}

/// `force_flow_rate`'s body (its port tag: host `io::treatment_cmd`): the override (< 0 = none),
/// Refresh, the reply.
pub fn force_flow_rate(io: &mut Io, arg: &str, rate: f32) -> String {
    traced(io, "WaterTreatmentFlowRateBroadcast.force_flow_rate", None, || vec![("arg", arg.into())], |io| {
        io.world.treatment_forced_flow_rate = rate;
        refresh(io);
        let now = rsf_vectors::cs_format::single(io.world.treatment_flow_rate);
        if rate < 0.0 {
            format!("Forced water treatment switch broadcast override cleared. Current state: {now}")
        } else {
            format!("Forced water treatment switch broadcast to: {now} (override active)")
        }
    })
}

/// `get_num_listeners`'s reply (its port tag: host `io::treatment_cmd`).
pub fn get_num_listeners(io: &mut Io) -> String {
    traced(io, "WaterTreatmentFlowRateBroadcast.get_num_listeners", None, || vec![("arg", "".into())], |io| {
        format!("Number of listeners: {}", io.world.treatment_receivers)
    })
}

/// `get_num_broadcasters`'s reply (its port tag: host `io::treatment_cmd`).
pub fn get_num_broadcasters(io: &mut Io) -> String {
    traced(io, "WaterTreatmentFlowRateBroadcast.get_num_broadcasters", None, || vec![("arg", "".into())], |io| {
        format!("Number of broadcasters: {}", io.world.treatment_tanks.len())
    })
}

/// port: WaterTreatmentWaterCatcher.ServerInit — after WaterCatcher's.
pub fn server_init(io: &mut Io) {
    crate::trace::mark("WaterTreatmentWaterCatcher.ServerInit");
    io.world.treatment_receivers += 1;
}

/// port: WaterTreatmentWaterCatcher.DoServerDestroy — after WaterCatcher's.
pub fn do_server_destroy(io: &mut Io) {
    io.world.treatment_receivers -= 1;
}

/// port: WaterTreatmentWaterCatcher.ToggleProducing — `Reserved3` = the plant flows.
pub fn toggle_producing(io: &mut Io, id: u64) {
    crate::trace::mark("WaterTreatmentWaterCatcher.ToggleProducing");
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
            add_resource(io, id, rsf_unity::mathf::ceil_to_int(rate * (next / 60.0)));
        } else {
            let amount = (io.world.evaporation_per_minute * (next / 60.0)).ceil();
            remove_resource(io, id, amount);
        }
    })
}

/// port: WaterTreatmentWaterCatcher.RemoveResource
fn remove_resource(io: &mut Io, id: u64, amount: f32) {
    crate::trace::mark("WaterTreatmentWaterCatcher.RemoveResource");
    if !has_resource(io, id) {
        return;
    }
    let x = lm(io, id);
    x.dirty = true;
    let left = x.item.as_mut().map_or(0, |i| {
        i.amount -= rsf_unity::mathf::round_to_int(amount);
        i.amount
    });
    if left <= 0 {
        remove_item(io, id);
    }
}
