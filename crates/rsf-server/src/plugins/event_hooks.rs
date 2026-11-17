//! Oxide hooks on world events and attacks: airdrops, the cargo ship, fireballs, melee
//! (docs/server/PLUGINS-HOOKS.md). As `hooks`: each starts with its `subscribed` bit; a `bool`
//! return = a plugin returned non-null. Slots: dotnet/RsfHost/InteractHooks.cs.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, subscribed};

use super::action_hooks::with_hit;
use super::hooks::call;
use crate::combat::hit::HitInfo;

/// `hook(e, other)`: OnCargoPlaneSignaled(plane, signal), OnSupplyDropDropped(drop, plane),
/// OnFireBallSpread(fireball, child) (FireBall.TryToSpread, before the child's speed draw),
/// OnFlameThrowerBurn(flamethrower, fireball) (FlameThrower.FlameTick, the fireball made).
pub fn pair(world: &mut World, hook: Hook, e: Entity, other: Entity) {
    if subscribed(hook) {
        call(world, hook, e, Some(other), Args::default());
    }
}

/// `hook(e)`: OnCargoShipHarborApproach (start of CargoShip.StartHarborApproach; the
/// CargoNotifier passes null; non-null: no approach), OnCargoShipHarborArrived (end of
/// OnArrivedAtHarbor), OnCargoShipHarborLeave (end of LeaveHarbor), OnExplosiveDud
/// (DudTimedExplosive.Explode, the dud roll failed; non-null: it explodes).
pub fn one(world: &mut World, hook: Hook, e: Entity) -> bool {
    subscribed(hook) && call(world, hook, e, None, Args::default())
}

/// OnAirdrop(plane, dropPosition) — end of CargoPlane.UpdateDropPosition.
pub fn airdrop(world: &mut World, plane: Entity, drop: [f32; 3]) {
    if subscribed(Hook::OnAirdrop) {
        call(world, Hook::OnAirdrop, plane, None, Args { position: drop, ..Args::default() });
    }
}

/// OnMeleeAttack(player, info) — BaseMelee.PlayerAttack, the HitInfo loaded, before its NaN
/// check; damage changed in place; non-null: no attack.
pub fn melee_attack(world: &mut World, player: Entity, info: &mut HitInfo) -> bool {
    subscribed(Hook::OnMeleeAttack) && with_hit(world, Hook::OnMeleeAttack, player, info)
}

/// OnFireBallDamage(fireball, entity, info) — FireBall.DoRadialDamage, per target before
/// `OnAttacked`; damage changed in place.
pub fn fireball_damage(world: &mut World, fireball: Entity, target: Entity, info: &mut HitInfo) {
    if !subscribed(Hook::OnFireBallDamage) {
        return;
    }
    let mut hit = HitInfo { hit_entity: Some(target), ..info.clone() };
    with_hit(world, Hook::OnFireBallDamage, fireball, &mut hit);
    info.damage_types = hit.damage_types;
}
