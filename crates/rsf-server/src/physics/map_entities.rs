//! A save load's `SaveRestore.ClearMapEntities` for the query world: each map-nested entity the
//! save respawns leaves the map statics (rsf-physics library/map_entities.rs).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::library::PairReport;

use super::Physics;
use crate::entity::{Networkable, Transform};

/// Every networked entity's (prefab, position), the save's entities right after its load.
pub fn saved_entities(world: &mut World) -> Vec<(u32, Vec3)> {
    let mut q = world.query::<(&Networkable, &Transform)>();
    q.iter(world).map(|(n, t)| (n.prefab_id, t.position.into())).collect()
}

/// Logs the pairing: each nested entity paired by position alone, and each kept one (`DisableSave`,
/// or a missed pairing) with the nearest saved entity so a near miss shows.
pub fn log_pairing(world: &str, r: &PairReport, saved: &[(u32, Vec3)]) {
    tracing::info!("map entities ({world}): {} nested entities released ({} by position alone), {} kept", r.released, r.loose.len(), r.kept.len());
    for (placement, n, prefab) in &r.loose {
        tracing::info!("map entities ({world}): released by position alone in placement prefab {placement} at {:?}, {} parts, saved prefab {prefab}", n.position, n.parts.len());
    }
    for (placement, n) in &r.kept {
        let near = saved.iter().map(|(prefab, p)| ((*p - n.position).length(), *prefab)).min_by(|a, b| a.0.total_cmp(&b.0));
        tracing::info!("map entities ({world}): kept nested entity in placement prefab {placement} at {:?}, {} parts; nearest saved {near:?}", n.position, n.parts.len());
    }
}

/// port: SaveRestore.ClearMapEntities — the query world's half (physx: `entity_actors`).
#[crate::probe::hit]
pub fn release(world: &mut World) {
    let saved = saved_entities(world);
    let Some(p) = world.get_resource::<Physics>() else { return };
    let report = p.world.release_map_entities(&p.library, &saved);
    log_pairing("queries", &report, &saved);
}
