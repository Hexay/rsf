//! Invokes rsf-io queues while a node spawns, moved to lockstep's `InvokeHandler` where vanilla
//! lists them with every other invoke (det start list): LiquidContainer.OnItemAddedOrRemoved's
//! 0.1 s pair (a water catcher's AddResource), SlidingProgressDoor.Spawn's 10 Hz ServerUpdate,
//! WaterTreatmentWaterTank.ServerInit's 5 s TickWaterPressure.
//! TODO(exact): later queuings but UpdateDrainAmount's (`force_update::carry_queued`) stay on rsf-io's
//! handler, and its `IsInvoking` guards don't see a carried one.

use bevy_ecs::prelude::*;

use super::with_io;
use crate::entity::{invoke_handler, invoke_lockstep};

pub const DRAIN: &str = "LiquidContainer.UpdateDrainAmount";
pub const PUSH_TARGETS: &str = "LiquidContainer.UpdatePushLiquidTargets";
pub const SLIDING_UPDATE: &str = "SlidingProgressDoor.ServerUpdate";
pub const TICK_PRESSURE: &str = "WaterTreatmentWaterTank.TickWaterPressure";

/// The liquid pair and the sliding door's update node `id` queued at `ServerInit`/`Spawn`.
pub fn carry(world: &mut World, e: Entity, id: u64) {
    carry_one(world, e, id, rsf_io::liquid::UPDATE_DRAIN_AMOUNT, DRAIN);
    carry_one(world, e, id, rsf_io::liquid::UPDATE_PUSH_TARGETS, PUSH_TARGETS);
    carry_one(world, e, id, rsf_io::kinetic::SERVER_UPDATE, SLIDING_UPDATE);
}

/// WaterTreatmentWaterTank.ServerInit's `InvokeRepeating(TickWaterPressure, 5, 5)`.
pub fn carry_tank(world: &mut World, e: Entity, id: u64) {
    carry_one(world, e, id, rsf_io::tank::TICK_WATER_PRESSURE, TICK_PRESSURE);
}

fn carry_one(world: &mut World, e: Entity, id: u64, io_name: &str, method: &'static str) {
    if !invoke_lockstep::on_handler(world) {
        return;
    }
    if let Some(a) = with_io(world, |io| io.take_queued(id, io_name)) {
        invoke_handler::invoke_randomized(world, e, method, a.initial, a.repeat, a.random);
    }
}

/// A carried invoke's run.
pub fn run(world: &mut World, e: Entity, method: &str) {
    let Some(id) = super::node_id(world, e) else { return };
    match method {
        DRAIN => with_io(world, |io| rsf_io::liquid_drain::update_drain_amount(io, id)),
        PUSH_TARGETS => with_io(world, |io| rsf_io::liquid_push::update_push_liquid_targets(io, id)),
        SLIDING_UPDATE => with_io(world, |io| rsf_io::kinetic::server_update(io, id)),
        TICK_PRESSURE => with_io(world, |io| rsf_io::tank::tick_water_pressure(io, id)),
        _ => {}
    }
}
