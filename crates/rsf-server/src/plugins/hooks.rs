//! Oxide's entity hooks at our ports of their vanilla call points (docs/server/PLUGINS.md § Entity
//! hooks). Each returns at its `subscribed` bit when no plugin listens (plugins off: never set);
//! a plugin's effects are queued for the next `plugins::frame`, never applied inside a spawn,
//! kill or hit.

use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use rsf_plugins::{Hit, Hook, subscribed};

use super::{Plugins, view, with_host};
use crate::combat::hit::HitInfo;

/// `hook` on `e` (and `other`, the attacker); true = a plugin returned non-null.
fn call(world: &mut World, hook: Hook, e: Entity, other: Option<Entity>, hit: Option<Hit>) -> bool {
    let Some(ent) = view::info(world, e) else { return false };
    let other = other.and_then(|o| view::info(world, o));
    let Some((handled, fx)) = with_host(world, |h| h.entity_hook(hook, &ent, other.as_ref(), hit)) else {
        return false;
    };
    if let Some(mut p) = world.get_resource_mut::<Plugins>() {
        p.queued.push(fx);
    }
    handled
}

fn simple(world: &mut World, hook: Hook, e: Entity) {
    if subscribed(hook) {
        call(world, hook, e, None, None);
    }
}

/// A `Networkable` was added (`entity::networkable_added`): remembered until its creator has
/// finished it, see [`entity_spawned`].
pub(crate) fn note_spawned(world: &mut DeferredWorld, e: Entity) {
    if !subscribed(Hook::OnEntitySpawned) {
        return;
    }
    if let Some(mut p) = world.get_resource_mut::<Plugins>() {
        p.spawned.push(e);
    }
}

/// OnEntitySpawned — end of BaseNetworkable.Spawn: our creators finish an entity with its
/// `SendNetworkUpdateImmediate`, which calls this; one that never sends fires at its kill or the
/// step's end (`flush_spawned`), whichever comes first.
pub fn entity_spawned(world: &mut World, e: Entity) {
    if !subscribed(Hook::OnEntitySpawned) {
        return;
    }
    let Some(mut p) = world.get_resource_mut::<Plugins>() else { return };
    let Some(i) = p.spawned.iter().position(|&s| s == e) else { return };
    p.spawned.remove(i);
    call(world, Hook::OnEntitySpawned, e, None, None);
}

/// The step's spawns no `SendNetworkUpdateImmediate` reached.
pub(super) fn flush_spawned(world: &mut World) {
    let Some(mut p) = world.get_resource_mut::<Plugins>() else { return };
    let pending = std::mem::take(&mut p.spawned);
    for e in pending {
        simple(world, Hook::OnEntitySpawned, e);
    }
}

/// OnEntityKill — start of BaseNetworkable.Kill; true = a plugin cancelled the kill.
pub fn entity_kill(world: &mut World, e: Entity) -> bool {
    entity_spawned(world, e);
    subscribed(Hook::OnEntityKill) && call(world, Hook::OnEntityKill, e, None, None)
}

/// OnEntityTakeDamage — Oxide's IOnBasePlayerHurt (start of BasePlayer.Hurt) and
/// IOnBaseCombatEntityHurt (start of BaseCombatEntity.Hurt, non-players). Plugins scale
/// `info.damage_types` in place; true = cancelled (Hurt returns at once).
pub fn take_damage(world: &mut World, e: Entity, info: &mut HitInfo) -> bool {
    if !subscribed(Hook::OnEntityTakeDamage) {
        return false;
    }
    let (position, bone, weapon_prefab) = hit_parts(world, info);
    let hit = Hit { damage: &mut info.damage_types.0, position, bone, weapon_prefab };
    call(world, Hook::OnEntityTakeDamage, e, info.initiator, Some(hit))
}

/// OnEntityDeath — BaseCombatEntity.Die of a living entity. Without a `HitInfo` the initiator is
/// its `lastAttacker`. The return is ignored, as are changes to the damage.
pub fn entity_death(world: &mut World, e: Entity, info: Option<&HitInfo>) {
    if !subscribed(Hook::OnEntityDeath) {
        return;
    }
    match info {
        Some(info) => {
            let (position, bone, weapon_prefab) = hit_parts(world, info);
            let mut damage = info.damage_types.0;
            let hit = Hit { damage: &mut damage, position, bone, weapon_prefab };
            call(world, Hook::OnEntityDeath, e, info.initiator, Some(hit));
        }
        None => {
            let (by, _) = crate::combat::hurt::last_hit(world, e);
            call(world, Hook::OnEntityDeath, e, by, None);
        }
    }
}

/// OnPlayerSleep — start of BasePlayer.StartSleeping (once not asleep).
pub fn player_sleep(world: &mut World, e: Entity) {
    simple(world, Hook::OnPlayerSleep, e);
}

/// OnPlayerSleepEnded — end of BasePlayer.EndSleeping.
pub fn player_sleep_ended(world: &mut World, e: Entity) {
    simple(world, Hook::OnPlayerSleepEnded, e);
}

/// OnPlayerRespawned — end of BasePlayer.RespawnAt.
pub fn player_respawned(world: &mut World, e: Entity) {
    simple(world, Hook::OnPlayerRespawned, e);
}

fn hit_parts(world: &World, info: &HitInfo) -> ([f32; 3], u32, u32) {
    let p = info.hit_position_world;
    let weapon = info.weapon.and_then(|w| world.get::<crate::entity::Networkable>(w));
    ([p.x, p.y, p.z], info.hit_bone, weapon.map_or(0, |n| n.prefab_id))
}
