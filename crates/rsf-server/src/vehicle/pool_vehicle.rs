//! `IPoolVehicle`: the boats, submarines and inflatables a paddling pool takes with it.

use bevy_ecs::prelude::*;
use rsf_net::DestroyMode;

use crate::deployable::ctx;

/// `Vis.Entities` mask of `PaddlingPool.DestroyShared` (Vehicle World).
const VEHICLE_WORLD: i32 = 32768;
/// The declaring classes of the interface.
const POOL_VEHICLES: [&str; 3] = ["BaseSubmarine", "Kayak", "WaterInflatable"];

/// port: PaddlingPool.DestroyShared — every pool vehicle in the pool's bounds, 0.2 m taller each way, is told.
/// TODO(exact): `base.DestroyShared()` runs first (its links freed, its neighbours queued).
#[crate::probe::hit]
pub fn pool_destroy_shared(world: &mut World, pool: Entity) {
    if !ctx::is(world, pool, "PaddlingPool") {
        return;
    }
    let Some(mut obb) = crate::entity::bounds::world_bounds(world, pool) else { return };
    obb.extents.y += 0.2;
    for owner in crate::events::misc_port::vis_buffer_obb(world, &obb, VEHICLE_WORLD) {
        if let Some(e) = crate::building::vis::entity_of(world, owner)
            && POOL_VEHICLES.iter().any(|c| ctx::is(world, e, c))
        {
            on_pool_destroyed(world, e);
        }
    }
}

/// port: BaseSubmarine.OnPoolDestroyed
/// port: BaseBoat.OnPoolDestroyed
/// port: WaterInflatable.OnPoolDestroyed
#[crate::probe::hit]
fn on_pool_destroyed(world: &mut World, vehicle: Entity) {
    crate::entity::kill::kill_mode(world, vehicle, DestroyMode::GIB);
}
