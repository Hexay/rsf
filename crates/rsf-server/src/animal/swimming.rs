//! `SwimmingNPC` (jellyfish, sea turtles): ocean critters off the navmesh.

use bevy_ecs::prelude::*;

use crate::entity::{Networkable, Transform, colliders};
use crate::truth::Prefabs;

/// `minFloorDist` and `minSurfaceDist`: private, unserialized.
const MIN_FLOOR_DIST: f32 = 0.2;
const MIN_SURFACE_DIST: f32 = 0.2;

/// port: SwimmingNPC.ServerInit — `transform.position = WaterClamp(position)`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(n) = world.get::<Networkable>(e) else { return };
    if !world.resource::<Prefabs>().get(n.prefab_id).is_some_and(|p| p.is("SwimmingNPC")) {
        return;
    }
    let Some(p) = world.get::<Transform>(e).map(|t| t.position) else { return };
    let y = water_clamp(world, p);
    if y == p.y {
        return;
    }
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.position.y = y;
    }
    colliders::move_colliders(world, e);
}

/// port: SwimmingNPC.WaterClamp — the clamped y. `WaterLevel.GetWaterAndTerrainSurface(waves:
/// false, volumes: false)`; TODO: `WaterSystem.Collision` ignore volumes, SeaTurtle's
/// `forceSurfaceAmount` convar (0).
#[crate::probe::hit]
fn water_clamp(world: &World, p: crate::math::Vec3) -> f32 {
    let surface = world.get_resource::<crate::world::layers::TerrainLayers>().map_or(0.0, |l| l.water_level(p.x, p.z));
    let terrain = world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(p.x, p.z));
    let top = surface - MIN_SURFACE_DIST;
    let floor = (terrain + MIN_FLOOR_DIST).min(top);
    // Mathf.Clamp: min first, then max
    if p.y < floor {
        floor
    } else if p.y > top {
        top
    } else {
        p.y
    }
}
