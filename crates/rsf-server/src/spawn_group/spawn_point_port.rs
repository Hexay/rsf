//! `GenericSpawnPoint` / `RadialSpawnPoint` / `BaseSpawnPoint` members (GenericSpawnPoint.cs,
//! RadialSpawnPoint.cs, BaseSpawnPoint.cs). Breadth pass: unwired; `spawn_group::spawn` holds
//! the live `GetLocation`.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, v3};

use crate::math::Vec3;

use crate::math::mathf::floor_to_int;
use crate::math::unity::euler;
use crate::rand::Draw;

/// port: GenericSpawnPoint.GetRandomRotation — a yaw on the snap grid; identity without `randomRot`.
#[crate::probe::hit]
pub fn generic_random_rotation(random_rot: bool, snap_degrees: f32, rng: &mut impl Draw) -> Quat {
    if !random_rot {
        return Quat::IDENTITY;
    }
    let max_exclusive = floor_to_int((360.0f64 / f64::from(snap_degrees)) as f32);
    let num = rng.range_int(0, max_exclusive);
    euler(v3(0.0, (f64::from(num as f32) * f64::from(snap_degrees)) as f32, 0.0))
}

/// What a spawn point's `ObjectSpawned` / `ObjectRetired` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointEvent {
    /// `spawnEffect` runs on the spawned entity.
    pub spawn_effect: bool,
    /// `SetSpawningActive(state)` (`None` = unchanged).
    pub spawning_active: Option<bool>,
}

/// port: GenericSpawnPoint.ObjectSpawned — the effect, `OnObjectSpawnedEvent`, spawning off.
#[crate::probe::hit]
pub fn generic_object_spawned(has_spawn_effect: bool) -> PointEvent {
    PointEvent { spawn_effect: has_spawn_effect, spawning_active: Some(false) }
}

/// port: GenericSpawnPoint.ObjectRetired — `OnObjectRetiredEvent`, spawning on again.
#[crate::probe::hit]
pub fn generic_object_retired() -> PointEvent {
    PointEvent { spawn_effect: false, spawning_active: Some(true) }
}

/// One `RadialSpawnPoint` axis: `(enabled, min, max)`.
pub type RotAxis = (bool, f32, f32);

/// port: RadialSpawnPoint.GetRandomRotation — x, y, z drawn in order, each only when enabled.
#[crate::probe::hit]
pub fn radial_random_rotation(axes: [RotAxis; 3], rng: &mut impl Draw) -> Quat {
    let mut draw = |(on, lo, hi): RotAxis| if on { rng.range(lo, hi) } else { 0.0 };
    let x = draw(axes[0]);
    let y = draw(axes[1]);
    let z = draw(axes[2]);
    euler(v3(x, y, z))
}

/// port: RadialSpawnPoint.HasPlayersIntersecting — any close connection within the radius plus margin.
#[crate::probe::hit]
pub fn radial_has_players_intersecting(world: &World, position: Vec3, radius: f32, player_check_margin: f32) -> bool {
    let r = (f64::from(radius) + f64::from(player_check_margin)) as f32;
    crate::entity::close_connections::has_close_connections(world, position, r)
}

/// port: RadialSpawnPoint.ObjectSpawned — nothing.
#[crate::probe::hit]
pub fn radial_object_spawned() {}

/// port: RadialSpawnPoint.ObjectRetired — nothing.
#[crate::probe::hit]
pub fn radial_object_retired() {}

/// `BaseSpawnPoint` activity (`SetSpawningActive`'s GameObject state).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SpawningActive(pub bool);

/// port: BaseSpawnPoint.SetSpawningActive — also `gameObject.SetActive(newState)` (the caller's).
#[crate::probe::hit]
pub fn set_spawning_active(s: &mut SpawningActive, new_state: bool) {
    s.0 = new_state;
}

/// `BaseSpawnPoint.spawnPoints`: points by `spawnPointType` (0 = untyped, never listed).
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct SpawnPointsByType(pub std::collections::HashMap<i32, Vec<Entity>>);

/// port: BaseSpawnPoint.OnEnable — active; a typed point joins its type's list.
#[crate::probe::hit]
pub fn on_enable(points: &mut SpawnPointsByType, s: &mut SpawningActive, e: Entity, spawn_point_type: i32) {
    s.0 = true;
    if spawn_point_type != 0 {
        points.0.entry(spawn_point_type).or_default().push(e);
    }
}

/// port: BaseSpawnPoint.OnDisable — inactive; out of its type's list (first occurrence).
#[crate::probe::hit]
pub fn on_disable(points: &mut SpawnPointsByType, s: &mut SpawningActive, e: Entity, spawn_point_type: i32) {
    s.0 = false;
    if spawn_point_type != 0
        && let Some(v) = points.0.get_mut(&spawn_point_type)
        && let Some(i) = v.iter().position(|&x| x == e)
    {
        v.remove(i);
    }
}
