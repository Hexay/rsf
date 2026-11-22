//! `ResourceEntity` / `StagedResourceEntity` / `OreResourceEntity` members not covered by
//! `gather::{resource, stage, ore}` (ResourceEntity.cs, StagedResourceEntity.cs,
//! OreResourceEntity.cs). Breadth pass: unwired.

use bevy_ecs::prelude::*;

use super::resource::{Resource, max_health};
use crate::entity::Networkable;
use crate::math::mathf::inverse_lerp;
use crate::truth::Prefabs;

/// port: ResourceEntity.Health
#[crate::probe::hit]
pub fn health(world: &World, e: Entity) -> f32 {
    world.get::<Resource>(e).map_or(0.0, |r| r.health)
}

/// port: ResourceEntity.MaxHealth — `startHealth`.
#[crate::probe::hit]
pub fn resource_max_health(world: &World, e: Entity) -> f32 {
    max_health(world, e)
}

/// port: ResourceEntity.OnHealthChanged — nothing on the base class.
#[crate::probe::hit]
pub fn base_on_health_changed(_world: &mut World, _e: Entity) {}

/// port: ResourceEntity.Load — `health` from `msg.resource` when present.
#[crate::probe::hit]
pub fn load(r: &mut Resource, saved_health: Option<f32>) {
    if let Some(h) = saved_health {
        r.health = h;
    }
}

/// port: StagedResourceEntity.GetInfo — the prefab's `StagedDestructionEntityInfo.Stages[].Health`.
#[crate::probe::hit]
pub fn stage_info(world: &World, e: Entity) -> Vec<f32> {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return Vec::new() };
    world.resource::<Prefabs>().get(id).map(|p| p.components.stages.clone()).unwrap_or_default()
}

/// port: StagedResourceEntity.FindBestStage — the first stage whose health fraction the node is at
/// or above, else the last (-1 with no stages, as `stages.Length - 1`).
#[crate::probe::hit]
pub fn find_best_stage(stages: &[f32], health: f32, max_health: f32) -> i32 {
    let num = inverse_lerp(0.0, max_health, health);
    for (i, &s) in stages.iter().enumerate() {
        if num >= s {
            return i as i32;
        }
    }
    stages.len() as i32 - 1
}

/// What `StagedResourceEntity.Load` changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StagedLoad {
    pub health: Option<f32>,
    pub stage: i32,
    /// `UpdateStage` runs (the stage changed).
    pub update_stage: bool,
}

/// port: StagedResourceEntity.Load — a server load from disk restarts at full health, stage 0.
#[crate::probe::hit]
pub fn staged_load(stage: i32, saved_stage: Option<i32>, from_disk: bool, start_health: f32) -> StagedLoad {
    let mut out = StagedLoad { health: None, stage, update_stage: false };
    if let Some(mut num) = saved_stage {
        if from_disk {
            out.health = Some(start_health);
            num = 0;
        }
        if num != stage {
            out.stage = num;
            out.update_stage = true;
        }
    }
    out
}

/// port: StagedResourceEntity.UpdateStage — the collider meshes of `stage` (none past the stage's
/// list); `None` = no stages, nothing changes. `GroundWatch.PhysicsChanged` follows a change.
/// TODO(exact): collider mesh swap is engine-side (`entity::colliders::move_colliders` is ours).
#[crate::probe::hit]
pub fn update_stage(stage_count: usize, stage: i32) -> Option<usize> {
    if stage_count == 0 {
        return None;
    }
    Some(stage.max(0) as usize)
}

/// port: OreResourceEntity.ServerInit — the navmesh tiles under its bounds rebuild unless Unity's
/// navmesh is used; returns whether a rebuild is due.
#[crate::probe::hit]
pub fn ore_server_init_rebuilds_nav(use_unity_navmesh: bool) -> bool {
    !use_unity_navmesh
}
