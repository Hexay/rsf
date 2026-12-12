//! `BaseEntity` small virtuals and combat-zone trigger checks (BaseEntity.cs:2968-2976,
//! 3918-3950, 4034-4048, 4278-4286, 4630). Breadth pass: unwired. Trigger lists are passed in
//! (`triggers` order).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::bounds::{closest_point, world_frame};

/// `BaseEntity.creatorEntity`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreatorEntity(pub Option<Entity>);

/// port: BaseEntity.Distance(BaseEntity) — to `other`'s `transform.position`.
#[crate::probe::hit]
pub fn distance_to(world: &World, e: Entity, other: Entity) -> f32 {
    super::bounds::distance(world, e, world_frame(world, other).0)
}

/// port: BaseEntity.SqrDistance(BaseEntity) — TODO(exact): Mono's wide `sqrMagnitude` (rsf-farm hooks).
#[crate::probe::hit]
pub fn sqr_distance_to(world: &World, e: Entity, other: Entity) -> f32 {
    let p = world_frame(world, other).0;
    crate::math::unity::sqr_magnitude(closest_point(world, e, p) - p)
}

/// port: BaseEntity.Health — 0 on BaseEntity (BaseCombatEntity overrides).
#[crate::probe::hit]
pub fn health() -> f32 {
    0.0
}

/// port: BaseEntity.GetLocalVelocityServer — zero on BaseEntity.
#[crate::probe::hit]
pub fn get_local_velocity_server() -> PVec3 {
    PVec3::ZERO
}

/// port: BaseEntity.SetCreatorEntity
#[crate::probe::hit]
pub fn set_creator_entity(world: &mut World, e: Entity, creator: Option<Entity>) {
    if world.get_entity(e).is_err() {
        return;
    }
    if is_vehicle(world, e) {
        crate::vehicle::base_vehicle::owner::set_creator(world, e, creator);
    } else {
        world.entity_mut(e).insert(CreatorEntity(creator));
    }
}

/// `creatorEntity`: one home per entity, a BaseVehicle's owner entry (its owner code reads it) or [`CreatorEntity`].
pub fn creator_entity(world: &World, e: Entity) -> Option<Entity> {
    if is_vehicle(world, e) {
        crate::vehicle::base_vehicle::owner::creator(world, e)
    } else {
        world.get::<CreatorEntity>(e).and_then(|c| c.0)
    }
}

fn is_vehicle(world: &World, e: Entity) -> bool {
    crate::deployable::ctx::is(world, e, "BaseVehicle")
}

/// A trigger in `BaseEntity.triggers`, as the combat-zone checks read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneTrigger {
    /// `TriggerSafeZoneOverride` and `IsCombatActive`.
    SafeZoneOverride { combat_active: bool },
    /// `TriggerHostileWarningZone` and its `WarningEnabled(this)`.
    HostileWarning { enabled: bool },
    Other,
}

/// port: BaseEntity.FindActiveCombatTrigger — the first combat-active override's index.
#[crate::probe::hit]
pub fn find_active_combat_trigger(triggers: &[ZoneTrigger]) -> Option<usize> {
    triggers.iter().position(|t| matches!(t, ZoneTrigger::SafeZoneOverride { combat_active: true }))
}

/// port: BaseEntity.InSafeCombatZone — an active game mode without `safeZone` says no.
#[crate::probe::hit]
pub fn in_safe_combat_zone(game_mode_safe_zone: Option<bool>, triggers: &[ZoneTrigger]) -> bool {
    game_mode_safe_zone != Some(false) && find_active_combat_trigger(triggers).is_some()
}

/// port: BaseEntity.InVerifiedSafeCombatZone — and `TriggerSafeZone.IsBoundsInsideCombatZone(WorldSpaceBounds())`.
#[crate::probe::hit]
pub fn in_verified_safe_combat_zone(game_mode_safe_zone: Option<bool>, triggers: &[ZoneTrigger], bounds_inside_combat_zone: impl FnOnce() -> bool) -> bool {
    in_safe_combat_zone(game_mode_safe_zone, triggers) && bounds_inside_combat_zone()
}

/// port: BaseEntity.InHostileWarningZone
#[crate::probe::hit]
pub fn in_hostile_warning_zone(triggers: &[ZoneTrigger]) -> bool {
    triggers.iter().any(|t| matches!(t, ZoneTrigger::HostileWarning { enabled: true }))
}
