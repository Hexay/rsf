//! `VehicleTerrainHandler.DoTerrainCheck`'s ray and `ColliderEx.GetMaterialAt` for its hit.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, layers, v3};

use crate::physics::Physics;
use crate::truth::terrain::TerrainMaterials;
use crate::world::layers::TerrainLayers;

const MASK: i32 = 161_546_241;
/// `GenerateRoadMeshes.RoadPhysicMaterial`'s lower-case name: "Rock" in every scene of the 26139947 bundles.
const ROAD_MATERIAL: &str = "rock";

/// port: VehicleTerrainHandler.DoTerrainCheck's `Physics.Raycast` (0.5 m up the vehicle's up,
/// 1.5 m down it) + `GetMaterialAt(point).GetNameLower()`. The terrain answers its splat's
/// material, a generated road mesh [`ROAD_MATERIAL`]; another collider's own PhysicMaterial name
/// is not baked (TODO(exact)): "" (the default surface), and no collider is tagged `TreatSnowAsIce`.
#[crate::probe::hit]
pub fn ground_material(world: &World, e: Entity) -> Option<(String, bool)> {
    let (pos, q) = crate::entity::bounds::world_frame(world, e);
    let up = q.rotate(v3(0.0, 1.0, 0.0));
    let hit = world.get_resource::<Physics>()?.world.raycast(pos + up * 0.5, -up, 1.5, &QueryFilter::mask(MASK))?;
    let (Some(l), Some(m)) = (world.get_resource::<TerrainLayers>(), world.get_resource::<TerrainMaterials>()) else {
        return Some((String::new(), false));
    };
    use rsf_vehicle::world::{Collider, Material, material_at, terrain_material};
    let collider = if hit.layer == layers::layer::TERRAIN { Collider::Terrain } else { Collider::Other(()) };
    if material_at(collider) != Material::Terrain {
        let road = world.get_resource::<Physics>()?.world.is_road_mesh(hit.collider);
        return Some((if road { ROAD_MATERIAL } else { "" }.to_owned(), false));
    }
    let splat = || l.splat.max_index(l.normalize(hit.point.x), l.normalize(hit.point.z), -1);
    let name = terrain_material(m.splat.len(), Some(splat)).and_then(|i| m.splat.get(i).cloned());
    Some((name.unwrap_or_default(), false))
}

/// The engine's `IsGrounded()` answer: a wheel-less PlayerHelicopter's ray, else grounded.
pub fn heli_grounded(world: &World, e: Entity) -> bool {
    let Some(i) = crate::vehicle::prefab(world, e) else { return true };
    if !i.is("PlayerHelicopter") || i.fields.vehicle.as_ref().is_some_and(|v| !v.wheel_flags.is_empty()) {
        return true;
    }
    heli_ray_grounded(world, e)
}

/// port: PlayerHelicopter.IsGrounded's wheel-less branch — `Physics.Raycast(position + up × 0.1,
/// down, 0.5)` on the default layers. Unity skips a collider holding the origin: the heli's own.
#[crate::probe::hit]
pub fn heli_ray_grounded(world: &World, e: Entity) -> bool {
    let (pos, _) = crate::entity::bounds::world_frame(world, e);
    let mut filter = QueryFilter::default();
    if let Some(n) = world.get::<crate::entity::Networkable>(e) {
        filter = filter.ignoring(crate::entity::colliders::owner(n.id));
    }
    let down = v3(0.0, -1.0, 0.0);
    world.get_resource::<Physics>().is_some_and(|p| p.world.raycast(pos + v3(0.0, 0.1, 0.0), down, 0.5, &filter).is_some())
}
