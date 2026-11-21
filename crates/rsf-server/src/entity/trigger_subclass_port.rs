//! `TriggerBase` subclasses' `InterestedInObject` filters and small overrides (TriggerParent,
//! TriggerHurt*, TriggerRadiation, TriggerLadder, TriggerComfort, TriggerAchievement, …), over
//! `trigger_port`'s `TriggerBase`. Breadth pass: unwired. Server side `isClient` is always false.
// TODO(exact): vanilla returns `baseEntity.gameObject` (the entity's root object); ours keeps the
// collider's `TriggerObject` with its entity.

use bevy_ecs::prelude::*;

use super::player::Player;
use super::trigger_port::{TriggerObject, interested_in_object};
use super::Networkable;
use crate::truth::Prefabs;

pub(crate) fn prefab_is(world: &World, e: Entity, t: &str) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.get_resource::<Prefabs>()?.get(n.prefab_id))
        .is_some_and(|p| p.is(t))
}

fn is_player(world: &World, e: Entity) -> bool {
    world.get::<Player>(e).is_some()
}

fn is_combat_entity(world: &World, e: Entity) -> bool {
    is_player(world, e) || prefab_is(world, e, "BaseCombatEntity")
}

/// `base.InterestedInObject(obj)` then `obj.ToBaseEntity()` non-null: the shared prefix.
fn base_entity(world: &World, t: Entity, obj: TriggerObject) -> Option<(TriggerObject, Entity)> {
    let obj = interested_in_object(world, t, obj)?;
    Some((obj, obj.entity?))
}

/// port: TriggerParent.InterestedInObject
#[crate::probe::hit]
pub fn trigger_parent_interested(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    base_entity(world, t, obj).map(|(o, _)| o)
}

/// port: TriggerHurt.InterestedInObject
#[crate::probe::hit]
pub fn trigger_hurt_interested(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    base_entity(world, t, obj).map(|(o, _)| o)
}

/// port: TriggerTemperature.InterestedInObject
#[crate::probe::hit]
pub fn trigger_temperature_interested(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    base_entity(world, t, obj).map(|(o, _)| o)
}

/// port: TriggerComfort.InterestedInObject
#[crate::probe::hit]
pub fn trigger_comfort_interested(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    base_entity(world, t, obj).map(|(o, _)| o)
}

/// port: TriggerEnsnare.InterestedInObject
#[crate::probe::hit]
pub fn trigger_ensnare_interested(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    base_entity(world, t, obj).map(|(o, _)| o)
}

/// port: TriggerHostileWarningZone.InterestedInObject
#[crate::probe::hit]
pub fn trigger_hostile_warning_zone_interested(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    base_entity(world, t, obj).map(|(o, _)| o)
}

/// port: TriggerHurtEx.InterestedInObject — combat entities, not NPC players.
#[crate::probe::hit]
pub fn trigger_hurt_ex_interested(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    let (o, e) = base_entity(world, t, obj)?;
    if !is_combat_entity(world, e) {
        return None;
    }
    if super::hierarchy_port::is_npc(world, e) && prefab_is(world, e, "NPCPlayer") {
        return None;
    }
    Some(o)
}

/// port: TriggerRadiation.InterestedInObject — combat entities.
#[crate::probe::hit]
pub fn trigger_radiation_interested(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    let (o, e) = base_entity(world, t, obj)?;
    is_combat_entity(world, e).then_some(o)
}

/// port: TriggerLadder.InterestedInObject — players.
#[crate::probe::hit]
pub fn trigger_ladder_interested(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    let (o, e) = base_entity(world, t, obj)?;
    is_player(world, e).then_some(o)
}

/// port: TriggerLadder.InterestedInObjectEnterOnly — not a wounded player.
// TODO(exact): vanilla null-derefs a non-player here (`(baseEntity as BasePlayer).IsWounded()`).
#[crate::probe::hit]
pub fn trigger_ladder_interested_enter_only(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    let (o, e) = base_entity(world, t, obj)?;
    let wounded = super::player_flags::has_player_flag(world, e, WOUNDED);
    (!wounded).then_some(o)
}

/// `BasePlayer.PlayerFlags.Wounded`.
const WOUNDED: i32 = 0x40;

/// port: TriggerNoRespawnZone.InterestedInObject — players.
#[crate::probe::hit]
pub fn trigger_no_respawn_zone_interested(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    trigger_ladder_interested(world, t, obj)
}

/// port: TriggerDanceAchievement.InterestedInObject — players.
#[crate::probe::hit]
pub fn trigger_dance_achievement_interested(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    trigger_ladder_interested(world, t, obj)
}

/// port: TriggerVehiclePush.InterestedInObject — anything but building blocks.
#[crate::probe::hit]
pub fn trigger_vehicle_push_interested(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    let (o, e) = base_entity(world, t, obj)?;
    (!prefab_is(world, e, "BuildingBlock")).then_some(o)
}

/// port: TriggerPlayerTimer.InterestedInObject — an unmounted server player's root object, else
/// the base's result: the same object either way here.
#[crate::probe::hit]
pub fn trigger_player_timer_interested(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    interested_in_object(world, t, obj)
}

/// port: TriggerAchievement.InterestedInObject — server-side triggers take server entities only.
#[crate::probe::hit]
pub fn trigger_achievement_interested(world: &World, t: Entity, obj: TriggerObject, server_side: bool) -> Option<TriggerObject> {
    let (o, _) = base_entity(world, t, obj)?;
    server_side.then_some(o)
}

/// port: TriggerHurtNotChild.InterestedInObject — `ignoreNPC` drops NPCs; layer 30 (trees) needs
/// `physics.treecollision`.
#[crate::probe::hit]
pub fn trigger_hurt_not_child_interested(world: &World, t: Entity, obj: TriggerObject, ignore_npc: bool, tree_collision: bool) -> Option<TriggerObject> {
    let (o, e) = base_entity(world, t, obj)?;
    if ignore_npc && super::hierarchy_port::is_npc(world, e) {
        return None;
    }
    if !tree_collision && obj.layer == 30 {
        return None;
    }
    Some(o)
}

/// port: TriggerQTE.InterestedInObject — awake-or-not real players, unless `ai.ignoreplayers` or
/// on `SimpleAIMemory.PlayerIgnoreList` (`ignored`).
#[crate::probe::hit]
pub fn trigger_qte_interested(world: &World, t: Entity, obj: TriggerObject, ignore_players: bool, ignored: &[Entity]) -> Option<TriggerObject> {
    let (o, e) = base_entity(world, t, obj)?;
    if !is_player(world, e) || super::hierarchy_port::is_npc(world, e) || ignore_players || ignored.contains(&e) {
        return None;
    }
    Some(o)
}

/// `TriggerComfort._entities`.
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct ComfortEntities(pub Vec<Entity>);

fn comfort_counts(world: &World, e: Entity) -> bool {
    is_player(world, e) || prefab_is(world, e, "RidableHorse")
}

/// port: TriggerComfort.OnEntityEnter — players and horses (no `base` call).
#[crate::probe::hit]
pub fn trigger_comfort_on_entity_enter(world: &mut World, t: Entity, e: Entity) {
    if comfort_counts(world, e) {
        world.entity_mut(t).insert_if_new(ComfortEntities::default());
        if let Some(mut l) = world.get_mut::<ComfortEntities>(t) {
            l.0.push(e);
        }
    }
}

/// port: TriggerComfort.OnEntityLeave — the first entry goes.
#[crate::probe::hit]
pub fn trigger_comfort_on_entity_leave(world: &mut World, t: Entity, e: Entity) {
    if comfort_counts(world, e)
        && let Some(mut l) = world.get_mut::<ComfortEntities>(t)
        && let Some(i) = l.0.iter().position(|&x| x == e)
    {
        l.0.remove(i);
    }
}
