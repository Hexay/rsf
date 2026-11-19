//! `BoatBuildingStation`: the static stations deep sea islands spawn (truth `IsStatic`). Building
//! boats (edit mode, RPCs, `FinishBuilding`): not ported.

use bevy_ecs::prelude::*;

use super::ctx;
use crate::entity::Transform;

/// `BoatBuildingStation.ServerInit`'s lift: water surface (no waves, no volumes) + 0.57.
const SURFACE_OFFSET: f32 = 0.57;

#[crate::probe::hit]
/// port: BoatBuildingStation.ServerInit — a static station outside a save load moves to the
/// water surface. Its flags and edit mode: TODO.
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::prefab(world, e).is_some_and(|p| p.fields.base.boat_station_static) || world.get_resource::<crate::stability::LoadingSave>().is_some() {
        return;
    }
    let Some(p) = world.get::<Transform>(e).map(|t| t.position) else { return };
    let y = crate::events::cargo::water_surface(world, p.into()) + SURFACE_OFFSET;
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.position.y = y;
    }
    crate::entity::colliders::move_colliders(world, e);
}
