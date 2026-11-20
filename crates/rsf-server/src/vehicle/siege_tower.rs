//! A siege tower and its drawbridge doors share one hit: `SiegeTower.Hurt` passes the tower's
//! scaled `HitInfo` on to each door (`ProtectedHurt`), a hit on a door goes to the tower instead.
//! Also `BaseSiegeWeapon.DecayTick` (its runs come from the recording: `clocks::decay`).

use bevy_ecs::prelude::*;

use crate::combat::hit::HitInfo;
use crate::combat::hurt::base_hurt;
use crate::combat::structure::scale_damage;
use crate::entity::Networkable;
use crate::truth::Prefabs;

/// `BaseSiegeWeapon.outsideDecayMinutes`.
const OUTSIDE_DECAY_MINUTES: f32 = 600.0;

fn is(world: &World, e: Entity, t: &str) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is(t))
}

/// port: SiegeTower.GetDoors — its door children, in net id order.
#[crate::probe::hit]
pub fn doors(world: &mut World, tower: Entity) -> Vec<Entity> {
    if !is(world, tower, "SiegeTower") {
        return Vec::new();
    }
    let kids = crate::children::children_of(world, tower);
    kids.into_iter().filter(|&d| is(world, d, "SiegeTowerDoor")).collect()
}

/// port: SiegeTowerDoor.Hurt — the door's tower (`HasParent() && tower != null`).
#[crate::probe::hit]
pub fn tower_of(world: &World, door: Entity) -> Option<Entity> {
    if !is(world, door, "SiegeTowerDoor") {
        return None;
    }
    crate::children::parent_of(world, door).filter(|&t| is(world, t, "SiegeTower"))
}

/// port: SiegeTower.ProtectedHurt — `HitEntity` = it, then
/// `BaseCombatEntity.Hurt`. Whether it died.
/// port: SiegeTowerDoor.ProtectedHurt
#[crate::probe::hit]
pub fn protected_hurt(world: &mut World, e: Entity, info: &mut HitInfo) -> bool {
    info.hit_entity = Some(e);
    base_hurt(world, e, info, |w, i| scale_damage(w, e, i))
}

/// port: BaseSiegeWeapon.DecayTick past its 5 min use gate: `Hurt(MaxHealth × 1/600, Decay)`,
/// a tenth indoors.
#[crate::probe::hit]
pub fn decay_tick(world: &mut World, e: Entity, outside: bool, max_health: f32) {
    let mut num = 1.0 / OUTSIDE_DECAY_MINUTES;
    if !outside {
        num *= 0.1;
    }
    crate::privilege::decay::hurt_decay(world, e, max_health * num, None, true);
}
