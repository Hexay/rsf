//! The spawn-point populations' points (`world::scene_files`).

use bevy_ecs::prelude::*;

use crate::spawn::SpawnHandler;
use crate::truth::spawn_points::SpawnPointRegistry;

/// port: ConvarControlledSpawnPointPopulation.Initialize — each spawn-point population's
/// `TryGetSpawnPoints` list (none without this world's dump: every override then fails).
#[crate::probe::hit]
pub(super) fn initialize(world: &World, handler: &mut SpawnHandler) {
    if !handler.populations.iter().any(|p| p.def.spawn_point_type.is_some()) {
        return;
    }
    let Some(v) = crate::world::scene_files::read(world, "spawnpoints") else { return tracing::warn!("spawn points: no truth dump — none") };
    let registry = match SpawnPointRegistry::of(&v) {
        Ok(r) => r,
        Err(e) => return tracing::warn!("spawn points: {e} — none"),
    };
    for p in &mut handler.populations {
        if let Some(points) = p.def.spawn_point_type.as_deref().and_then(|t| registry.points(t)) {
            p.spawn_points = points.to_vec();
        }
    }
}
