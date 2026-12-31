//! `OvergrazedArea`, a `DepletedArea`: grass a herd grazed bare, a Limbo entity the FSM avoids
//! for `overgrazedAreaCooldownMinutes`. Its spawns come from the FSM's `RegisterGraze` (where
//! the animal stood), so a replay pins them (`rsf.pins` `clock_ticks.overgraze`, tools/tap
//! HerdTap); a loaded area's `KillMe` phase is not in the save, so a replay pins those too
//! (`depleted_kill`). The `overgrazehere` / `growback` commands are not ported.

use bevy_ecs::prelude::*;

use crate::clocks::pins::{Tick, vec3};
use crate::entity::invoke::Invoke;
use crate::entity::net_cached::with_query;
use crate::entity::saved::LimitNetworking;
use crate::entity::{NetId, NetIds, NetIndex, Networkable, Transform};
use crate::math::Vec3;
use crate::sim::SimTime;
use crate::truth::Prefabs;

pub const PREFAB: &str = "assets/prefabs/npc/ranch/overgrazedarea.prefab";

/// `DepletedArea.ServerInit`'s `Invoke(KillMe, 60 · DurationMinutes)`.
fn lifetime(world: &World) -> f32 {
    60.0 * crate::emit::live::getters::overgrazed_duration_minutes(world)
}

/// port: OvergrazedArea.MarkOvergrazed — `CreateEntity` + `Spawn` at `position` (identity
/// rotation), then `DepletedArea.ServerInit`'s `KillMe` invoke.
#[crate::probe::hit]
pub fn mark_overgrazed(world: &mut World, position: Vec3) -> Option<Entity> {
    let prefab = world.resource::<Prefabs>().id_of(PREFAB)?;
    let e = crate::entity::spawn::create_limited(world, prefab, position)?;
    let lifetime = lifetime(world);
    crate::entity::invoke_lockstep::invoke(world, e, Invoke::Kill(crate::entity::invoke_lockstep::kill::DEPLETED_AREA), lifetime);
    Some(e)
}

/// A recorded `MarkOvergrazed` (vanilla's net id `id`) at its position.
pub fn spawn_pinned(world: &mut World, id: u64, tick: &Tick) {
    let Some(p) = tick.pos.map(vec3) else { return };
    let free = world.resource::<NetIds>().free(NetId(id));
    if free {
        world.resource_mut::<NetIds>().rebase(id - 1);
    }
    let area = mark_overgrazed(world, Vec3::new(p.x, p.y, p.z));
    if free {
        world.resource_mut::<NetIds>().restore();
    }
    if area.is_none() {
        tracing::warn!("pins: overgrazed area {id} not spawned (no prefab)");
    }
}

fn is_area(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("DepletedArea"))
}

/// port: DepletedArea.KillMe — a recorded run on net id `id`.
#[crate::probe::hit]
pub fn kill_pinned(world: &mut World, id: u64) {
    match crate::entity::id_pins::pinned_entity(world, id) {
        Some(e) if is_area(world, e) => crate::entity::kill::kill(world, e),
        _ => tracing::debug!("pins: depleted area {id} to kill is not ours"),
    }
}

/// The loaded areas, net id order.
fn loaded_areas(world: &mut World) -> Vec<Entity> {
    let mut out = with_query::<(Entity, &Networkable), With<LimitNetworking>, _>(world, |q, world| {
        q.iter(world).filter(|(_, n)| n.creation_frame == 0).map(|(e, n)| (n.id.0, e)).collect::<Vec<_>>()
    });
    out.retain(|&(_, e)| is_area(world, e));
    out.sort_unstable();
    out.into_iter().map(|(_, e)| e).collect()
}

/// port: DepletedArea.KillMe of the areas a save loaded: `ServerInit` ran at the load (`loaded`),
/// so all fall due together. A replay with recorded clocks pins vanilla's phases instead; lockstep
/// runs them from its start list (`determinism::start_list`).
#[crate::probe::hit]
pub fn expire_loaded(world: &mut World, loaded: f32) {
    if world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>() {
        return;
    }
    let t = *world.resource::<SimTime>();
    let at = loaded + lifetime(world);
    if !(t.seconds() - t.delta < at && at <= t.seconds()) {
        return;
    }
    for e in loaded_areas(world) {
        crate::entity::kill::kill(world, e);
    }
}

/// port: OvergrazedArea.IsOvergrazed — an area within its radius of `position`
/// (`DepletedArea.GetAtPosition`; `overgrazingEnabled` defaults on).
#[crate::probe::hit]
pub fn is_overgrazed(world: &mut World, position: Vec3) -> bool {
    let Some(prefab) = world.resource::<Prefabs>().id_of(PREFAB) else { return false };
    let radius = crate::emit::live::getters::overgrazed_radius(world);
    with_query::<(&Networkable, &Transform), With<LimitNetworking>, _>(world, |q, world| {
        q.iter(world).any(|(n, t)| n.prefab_id == prefab && distance(t.position, position) < radius)
    })
}

/// [`is_overgrazed`] without the cached query (a `&World` reader: the livestock shadow).
pub fn is_overgrazed_read(world: &World, position: Vec3) -> bool {
    let Some(prefab) = world.resource::<Prefabs>().id_of(PREFAB) else { return false };
    let Some(ix) = world.get_resource::<NetIndex>() else { return false };
    let radius = crate::emit::live::getters::overgrazed_radius(world);
    ix.0.values().any(|&e| {
        world.get::<LimitNetworking>(e).is_some()
            && world.get::<Networkable>(e).is_some_and(|n| n.prefab_id == prefab)
            && world.get::<Transform>(e).is_some_and(|t| distance(t.position, position) < radius)
    })
}

fn distance(a: Vec3, b: Vec3) -> f32 {
    crate::math::unity::distance_v(a.into(), b.into())
}
