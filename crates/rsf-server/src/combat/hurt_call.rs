//! `BaseCombatEntity.Hurt(float, DamageType, BaseEntity, bool)` called on any combat entity (a
//! plugin's call, a scenario's `Hurt`), through the type's `Hurt(HitInfo)`.

use bevy_ecs::prelude::*;

use super::hit::HitInfo;
use crate::entity::bounds::{position, world_frame};
use crate::entity::player::Player;

/// port: BaseCombatEntity.Hurt(float,DamageType,BaseEntity,bool) — `HitInfo.Init` at
/// `transform.position` (world: a car module's is its car's TransformPoint), `UseProtection`, then the type's `Hurt(HitInfo)`.
#[crate::probe::hit]
pub fn hurt_amount(world: &mut World, e: Entity, amount: f32, ty: usize, attacker: Option<Entity>, use_protection: bool) {
    let at = world_frame(world, e).0;
    let start = attacker.map(|a| world_frame(world, a).0).unwrap_or_default();
    let mut info = HitInfo::new_damage(attacker, e, ty, amount, at, start);
    info.use_protection = use_protection;
    hurt_info(world, e, &mut info);
}

/// A plugin's own `BaseCombatEntity.Die(info)` (the initiator is all its HitInfo keeps): a
/// player's base Die, else the death and `OnDied` as a hit's (`hurt_info`).
pub fn die_call(world: &mut World, e: Entity, initiator: Option<Entity>) {
    let at = position(world, e).unwrap_or_default();
    let info = HitInfo::new_damage(initiator, e, 0, 0.0, at, at);
    if world.get::<Player>(e).is_some() {
        return super::wounded::base_die_unrouted(world, e, Some(&info));
    }
    if crate::deployable::sam::heal::die(world, e) {
        return;
    }
    if super::hurt::die_unrouted(world, e) {
        crate::melee::on_died(world, e, &info);
    }
}

/// `Hurt(HitInfo)` by type, as `melee::on_attacked` picks it: players, NPCs, then the patrol heli
/// and Bradley through their OnAttacked (a player attacker also gets the hit notify), a vehicle
/// module (`BaseVehicleModule.Hurt`), else the base Hurt (`combat::structure`) and `OnDied` on a death.
pub fn hurt_info(world: &mut World, e: Entity, info: &mut HitInfo) {
    if world.get::<Player>(e).is_some() {
        return super::player::hurt(world, e, info);
    }
    if crate::vehicle::car_damage::hurt_module(world, e, info) {
        return;
    }
    if world.get::<super::hurt::Combat>(e).is_none() {
        return;
    }
    if crate::npc::is(world, e) {
        return crate::npc::damage::hurt(world, e, info);
    }
    if world.get::<crate::events::heli::PatrolHeli>(e).is_some() {
        return crate::events::heli::on_attacked(world, e, info);
    }
    if world.get::<crate::events::bradley::Bradley>(e).is_some() {
        return crate::events::bradley::on_attacked(world, e, info);
    }
    if let Some(dead) = super::structure::hurt(world, e, info).killed(e) {
        crate::melee::on_died(world, dead, info);
    }
}
