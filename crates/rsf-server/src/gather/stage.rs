//! `StagedResourceEntity`: an ore node's damage stage, networked as `resource.stage` with its
//! current health (`Save` writes `Health()`).

use bevy_ecs::prelude::*;

use crate::entity::invoke::Invoke;
use super::ore::{OreState, fields, hotspot_entity, prefab};
use super::resource::{Resource, max_health};
use crate::entity::NetworkDirty;
use crate::entity::colliders::{ColliderStage, move_colliders};
use crate::entity::saved::Restored;

/// port: StagedResourceEntity.OnHealthChanged — `UpdateNetworkStage` in 0.1 s; the network form
/// carries the current health.
#[crate::probe::hit]
pub fn on_health_changed(world: &mut World, e: Entity) {
    let Some(h) = world.get::<Resource>(e).map(|r| r.health) else {
        return;
    };
    let Some(mut r) = world.get_mut::<Restored>(e) else {
        return;
    };
    let Some(res) = r.0.resource.as_mut() else {
        return;
    };
    res.health = h;
    crate::entity::invoke_lockstep::invoke(world, e, Invoke::UpdateNetworkStage, 0.1);
}

/// port: StagedResourceEntity.UpdateNetworkStage (+ OreResourceEntity's hotspot respawn) —
/// `FindBestStage` over the stage health fractions; a change is networked and `UpdateStage`
/// swaps the node's collider meshes (StagedResourceEntity.cs:106-132).
#[crate::probe::hit]
pub fn update_network_stage(world: &mut World, e: Entity) {
    let health = world.get::<Resource>(e).map_or(0.0, |r| r.health);
    let max = max_health(world, e);
    let stages = prefab(world, e)
        .map(|p| p.components.stages)
        .unwrap_or_default();
    if stages.is_empty() {
        return;
    }
    let frac = if max == 0.0 {
        0.0
    } else {
        (health / max).clamp(0.0, 1.0)
    };
    let best = stages
        .iter()
        .position(|&t| frac >= t)
        .unwrap_or(stages.len() - 1) as i32;
    let Some(mut s) = world.get::<OreState>(e).cloned() else {
        return;
    };
    if best == s.stage {
        return;
    }
    let old = std::mem::replace(&mut s.stage, best);
    if let Some(res) = world
        .get_mut::<Restored>(e)
        .and_then(|r| r.into_inner().0.resource.as_mut())
    {
        res.stage = best;
    }
    world
        .entity_mut(e)
        .insert((NetworkDirty, ColliderStage(best as usize)));
    move_colliders(world, e);
    let respawn = hotspot_entity(world, &s).is_some() && fields(world, e).use_hotspot_minigame;
    world.entity_mut(e).insert(s);
    crate::monument_blocker::spawn_gib_stage(world, e, old, best);
    if respawn {
        crate::entity::invoke_lockstep::invoke(world, e, Invoke::RespawnBonus, 0.25);
    }
}
