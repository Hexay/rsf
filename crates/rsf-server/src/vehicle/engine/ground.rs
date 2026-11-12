//! `VehicleTerrainHandler.DoTerrainCheck`'s ray and `ColliderEx.GetMaterialAt` for its hit.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, layers, v3};

use crate::physics::Physics;
use crate::truth::terrain::TerrainMaterials;
use crate::world::layers::TerrainLayers;

const MASK: i32 = 161_546_241;

/// port: VehicleTerrainHandler.DoTerrainCheck's `Physics.Raycast` (0.5 m up the vehicle's up,
/// 1.5 m down it) + `GetMaterialAt(point).GetNameLower()`. The terrain answers its splat's
/// material; another collider's own PhysicMaterial name is not baked: "" (the default surface),
/// and no collider is tagged `TreatSnowAsIce`.
#[crate::probe::hit]
pub fn ground_material(world: &World, e: Entity) -> Option<(String, bool)> {
    let (pos, q) = crate::entity::bounds::world_frame(world, e);
    let up = q.rotate(v3(0.0, 1.0, 0.0));
    let hit = world.get_resource::<Physics>()?.world.raycast(pos + up * 0.5, -up, 1.5, &QueryFilter::mask(MASK))?;
    let (Some(l), Some(m)) = (world.get_resource::<TerrainLayers>(), world.get_resource::<TerrainMaterials>()) else {
        return Some((String::new(), false));
    };
    if hit.layer != layers::layer::TERRAIN {
        return Some((String::new(), false));
    }
    let i = l.splat.max_index(l.normalize(hit.point.x), l.normalize(hit.point.z), -1);
    Some((m.splat.get(i).cloned().unwrap_or_default(), false))
}
