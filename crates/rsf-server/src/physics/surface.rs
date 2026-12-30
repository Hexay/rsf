//! `collider.sharedMaterial.GetNameLower()` of a query's hit (`rsf_physics::library::Surfaces`).

use bevy_ecs::prelude::*;
use rsf_physics::{ColliderRef, Hit};

use super::Physics;
use crate::entity::{NetId, NetIndex, Networkable};

/// `GenerateRoadMeshes.RoadPhysicMaterial`'s lower-case name: "Rock" in every scene of the 26139947 bundles.
const ROAD_MATERIAL: &str = "rock";

/// "" for a collider without a PhysicMaterial.
/// TODO(exact): also "" for an entity whose colliders aren't its prefabs' parts one to one (staged, switched, posed).
pub fn material_name(world: &World, hit: &Hit) -> String {
    let Some(phys) = world.get_resource::<Physics>() else { return String::new() };
    if phys.world.is_road_mesh(hit.collider) {
        return ROAD_MATERIAL.to_owned();
    }
    let index = match hit.collider {
        ColliderRef::Static(i) => phys.world.static_surface(i),
        ColliderRef::Dynamic(_) => entity_surface(world, phys, hit).unwrap_or(0),
        _ => 0,
    };
    phys.library.surfaces().name(index).to_owned()
}

fn entity_surface(world: &World, phys: &Physics, hit: &Hit) -> Option<u32> {
    let e = *world.get_resource::<NetIndex>()?.0.get(&NetId(hit.owner))?;
    let handles = &world.get::<crate::entity::colliders::EntityColliders>(e)?.0;
    let at = handles.iter().position(|&h| ColliderRef::Dynamic(h) == hit.collider)?;
    let prefabs = match crate::building::skin::models(world, e) {
        Some(models) => models.into_iter().map(|m| m.0).collect(),
        None => vec![world.get::<Networkable>(e)?.prefab_id],
    };
    let names: Vec<u32> = prefabs.into_iter().flat_map(|id| phys.library.part_surfaces(id)).collect();
    (names.len() == handles.len()).then(|| names.get(at).copied()).flatten()
}
