//! The spawn-point populations' points, from truth `spawnpoints.<size>.<seed>.json`.

use bevy_ecs::prelude::*;

use crate::spawn::SpawnHandler;
use crate::truth::spawn_points::{SpawnPointRegistry, spawn_points_file};

/// port: ConvarControlledSpawnPointPopulation.Initialize — each spawn-point population's
/// `TryGetSpawnPoints` list (none without this world's dump: every override then fails).
#[crate::probe::hit]
pub(super) fn initialize(world: &World, handler: &mut SpawnHandler) {
    if !handler.populations.iter().any(|p| p.def.spawn_point_type.is_some()) {
        return;
    }
    let w = world.resource::<crate::world::WorldInfo>();
    let path = world.resource::<crate::config::ServerConfig>().truth.join(spawn_points_file(w.size, w.seed));
    let registry = match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| SpawnPointRegistry::from_json(&t).map_err(|e| e.to_string())) {
        Ok(r) => r,
        Err(e) => return tracing::warn!("spawn points: {}: {e} — none", path.display()),
    };
    for p in &mut handler.populations {
        if let Some(points) = p.def.spawn_point_type.as_deref().and_then(|t| registry.points(t)) {
            p.spawn_points = points.to_vec();
        }
    }
}
