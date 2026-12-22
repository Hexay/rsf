//! `IndividualSpawner` members (IndividualSpawner.cs:37, 73-82, 117-124). `spawn_group::tick` holds the live
//! spawn and calls only `has_space_to_spawn`; the state members are a breadth pass, unwired.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use crate::rand::Draw;
use crate::spawn::checks_port::{check_bounds, check_bounds_mask};

/// `IndividualSpawner.spawnInstance` / `nextSpawnTime`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct IndividualSpawnerState {
    pub spawn_instance: Option<Entity>,
    pub next_spawn_time: f32,
}

/// port: IndividualSpawner.get_IsSpawned
#[crate::probe::hit]
pub fn is_spawned(s: &IndividualSpawnerState) -> bool {
    s.spawn_instance.is_some()
}

/// port: IndividualSpawner.ObjectSpawned
#[crate::probe::hit]
pub fn object_spawned(s: &mut IndividualSpawnerState, instance: Entity) {
    s.spawn_instance = Some(instance);
}

/// port: IndividualSpawner.ObjectRetired — next spawn after `Random.Range(min, max)`.
#[crate::probe::hit]
pub fn object_retired(s: &mut IndividualSpawnerState, now: f32, respawn_delay: (f32, f32), rng: &mut impl Draw) {
    s.spawn_instance = None;
    s.next_spawn_time = (f64::from(now) + f64::from(rng.range(respawn_delay.0, respawn_delay.1))) as f32;
}

/// port: IndividualSpawner.HasSpaceToSpawn — the custom mask when set, else the handler's.
#[crate::probe::hit]
pub fn has_space_to_spawn(world: &World, prefab: Option<u32>, pos: PVec3, rot: Quat, custom_mask: Option<i32>) -> bool {
    let one = v3(1.0, 1.0, 1.0);
    match custom_mask {
        Some(mask) => check_bounds_mask(world, prefab, pos, rot, one, mask),
        None => check_bounds(world, prefab, pos, rot, one),
    }
}
