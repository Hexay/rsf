//! A save load's `SaveRestore.ClearMapEntities` for the query world: each map-nested entity the
//! save respawns leaves the map statics (rsf-physics library/map_entities.rs).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::library::NestedEntity;

use super::Physics;
use crate::entity::{Networkable, Transform};

/// Every networked entity's (prefab, position), the save's entities right after its load.
pub fn saved_entities(world: &mut World) -> Vec<(u32, Vec3)> {
    let mut q = world.query::<(&Networkable, &Transform)>();
    q.iter(world).map(|(n, t)| (n.prefab_id, t.position.into())).collect()
}

/// Logs each nested entity no saved entity paired with: kept (`DisableSave`), or a missed pairing.
pub fn log_unpaired(world: &str, unpaired: &[(u32, NestedEntity)]) {
    for (placement, n) in unpaired {
        tracing::info!("map entities ({world}): kept nested entity in placement prefab {placement} at {:?}, {} parts", n.position, n.parts.len());
    }
}

/// port: SaveRestore.ClearMapEntities — the query world's half (physx: `entity_actors`).
#[crate::probe::hit]
pub fn release(world: &mut World) {
    let saved = saved_entities(world);
    let Some(p) = world.get_resource::<Physics>() else { return };
    let unpaired = p.world.release_map_entities(&p.library, &saved);
    log_unpaired("queries", &unpaired);
}
