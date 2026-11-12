//! The fuel tank's `onItemAddedRemoved` (`EntityFuelSystem.OnFuelAddedRemoved`, a DPV's
//! `SendClientFuelInfo`) and vanilla's unsaved `Time.time` zero.

use bevy_ecs::prelude::*;
use rsf_vehicle::{Kind, Vehicle};

use super::{Engine, with_engine};

/// Vanilla's `Time.time` 0 (an unsaved time field's default) on our model clock: lockstep runs on
/// vanilla's clock; a replay's is offset by vanilla's uptime (`frame_origin`), else assumed ≥ 1 h.
pub(super) fn vanilla_time_zero(world: &World) -> f32 {
    if world.get_resource::<crate::config::ServerConfig>().is_some_and(|c| c.determ.lockstep > 0.0) {
        return 0.0;
    }
    let now = crate::determinism::start::time(world);
    let origin = world.get_resource::<crate::gather::pins::SpawnPins>().and_then(|p| p.clocks.frame_origin);
    match origin.and_then(|_| crate::clocks::frames::vanilla_now(world)) {
        Some(v) => (f64::from(now) - v) as f32,
        None => now - 3600.0,
    }
}

/// The fuel tank's item uids at the last look.
#[derive(Component, Debug, Clone, Default)]
pub struct TankUids(Vec<u64>);

/// port: EntityFuelSystem.OnFuelAddedRemoved for an item that came into or left the tank since the
/// last look (a used-up item leaves at `DoRemoves`, after `TryUseFuel`); `true` on a change.
#[crate::probe::hit]
pub(super) fn tank_changes(world: &mut World, e: Entity, tank: Option<Entity>, v: &mut Vehicle) -> bool {
    let uids: Vec<u64> = tank.and_then(|t| world.get::<crate::loot::LootInventory>(t)).map(|c| c.0.items.iter().map(|i| i.uid).collect()).unwrap_or_default();
    let changed = world.get::<TankUids>(e).is_some_and(|old| uids.iter().any(|u| !old.0.contains(u)) || old.0.iter().any(|u| !uids.contains(u)));
    if changed {
        rsf_vehicle::fuel::on_fuel_added_removed(&mut v.fuel);
    }
    world.entity_mut(e).insert(TankUids(uids));
    changed
}

/// The tank's `onItemAddedRemoved` now (an item just added): the model's next `HasFuel` re-checks.
pub fn fuel_added(world: &mut World, e: Entity) {
    with_engine(world, e, |_, _| ());
}

/// A used-up fuel item leaves the tank, firing `OnFuelAddedRemoved`, only at the next
/// `ItemManager.DoRemoves` (the 1 s heartbeat): `item::removes` then calls [`fuel_removed`].
pub(super) fn defer_fuel_removal(world: &mut World, e: Entity, uid: u64) {
    if let Some(mut t) = world.get_mut::<TankUids>(e) {
        t.0.retain(|&u| u != uid);
    }
    crate::item::removes::queue_fuel(world, e);
}

/// port: EntityFuelSystem.OnFuelAddedRemoved for a removal [`defer_fuel_removal`] held back (a
/// DPV's callback also sends `CL_SetFuel`).
#[crate::probe::hit]
pub fn fuel_removed(world: &mut World, e: Entity) {
    let Some(mut en) = world.get_mut::<Engine>(e) else { return };
    rsf_vehicle::fuel::on_fuel_added_removed(&mut en.0.fuel);
    if en.0.kind == Kind::Dpv {
        with_engine(world, e, |env, v| rsf_vehicle::dpv::send_client_fuel_info(env, v));
    }
}
