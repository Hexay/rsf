//! Oxide hooks on a player's actions: death, attacks, looting a player, mounts, ovens, upgrades
//! (docs/server/PLUGINS.md § Entity hooks). As `hooks`: each starts with its `subscribed` bit; a
//! `bool` return = a plugin returned non-null (the vanilla method then returns).

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hit, Hook, subscribed};

use super::hooks::{call, call_full, call_out, hit_parts};
use crate::combat::hit::HitInfo;

/// `hook(e, info)` with the hit's damage in/out (plugins scale it in place); `other` = the hit's
/// initiator, `third` = its hit entity.
pub(super) fn with_hit(world: &mut World, hook: Hook, e: Entity, info: &mut HitInfo) -> bool {
    let (position, bone, weapon_prefab) = hit_parts(world, info);
    let (by, third) = (info.initiator, info.hit_entity.and_then(|t| super::view::info(world, t)));
    let hit = Hit { damage: &mut info.damage_types.0, position, bone, weapon_prefab };
    call(world, hook, e, by, Args { hit: Some(hit), third, ..Args::default() })
}

/// OnPlayerDeath(player, info) — BasePlayer.Die after the active item drops, when not wounded
/// instead: non-null skips `base.Die`.
pub fn player_death(world: &mut World, player: Entity, info: Option<&HitInfo>) -> bool {
    if !subscribed(Hook::OnPlayerDeath) {
        return false;
    }
    match info {
        Some(info) => with_hit(world, Hook::OnPlayerDeath, player, &mut info.clone()),
        None => call(world, Hook::OnPlayerDeath, player, None, Args::default()),
    }
}

/// OnPlayerAttack(owner, info) — start of BaseMelee.DoAttackShared (not Hammer/Handcuffs, which
/// override it).
pub fn player_attack(world: &mut World, owner: Entity, info: &mut HitInfo) -> bool {
    subscribed(Hook::OnPlayerAttack) && with_hit(world, Hook::OnPlayerAttack, owner, info)
}

/// OnHammerHit(player, info) — Hammer.DoAttackShared, a combat entity hit, before the repair.
pub fn hammer_hit(world: &mut World, player: Entity, info: &mut HitInfo) -> bool {
    subscribed(Hook::OnHammerHit) && with_hit(world, Hook::OnHammerHit, player, info)
}

/// CanLootPlayer(target, looter) — start of BasePlayer.CanBeLooted: a plugin's `bool` is the answer.
pub fn can_loot_player(world: &mut World, target: Entity, looter: Entity) -> Option<bool> {
    if !subscribed(Hook::CanLootPlayer) {
        return None;
    }
    call_out(world, Hook::CanLootPlayer, target, Some(looter), Args::default()).1
}

/// CanPickupEntity(player, entity) — start of BaseCombatEntity.CanCompletePickup, which the
/// subclass checks reach last: a plugin's `bool` is the answer.
pub fn can_pickup_entity(world: &mut World, player: Entity, e: Entity) -> Option<bool> {
    if !subscribed(Hook::CanPickupEntity) {
        return None;
    }
    call_out(world, Hook::CanPickupEntity, player, Some(e), Args::default()).1
}

/// CanMountEntity(player, mountable) — start of BaseMountable.MountPlayer.
pub fn can_mount(world: &mut World, player: Entity, seat: Entity) -> bool {
    subscribed(Hook::CanMountEntity) && call(world, Hook::CanMountEntity, player, Some(seat), Args::default())
}

/// OnEntityMounted(mountable, player) — BaseMountable.MountPlayer after `OnPlayerMounted`.
pub fn mounted(world: &mut World, seat: Entity, player: Entity) {
    if subscribed(Hook::OnEntityMounted) {
        call(world, Hook::OnEntityMounted, seat, Some(player), Args::default());
    }
}

/// CanDismountEntity(player, mountable) — start of BaseMountable.DismountPlayer.
pub fn can_dismount(world: &mut World, player: Entity, seat: Entity) -> bool {
    subscribed(Hook::CanDismountEntity) && call(world, Hook::CanDismountEntity, player, Some(seat), Args::default())
}

/// OnEntityDismounted(mountable, player) — end of both BaseMountable.DismountPlayer branches.
pub fn dismounted(world: &mut World, seat: Entity, player: Entity) {
    if subscribed(Hook::OnEntityDismounted) {
        call(world, Hook::OnEntityDismounted, seat, Some(player), Args::default());
    }
}

/// OnOvenToggle(oven, player) — start of BaseOven.SVSwitch, before the already-on check.
pub fn oven_toggle(world: &mut World, oven: Entity, player: Entity) -> bool {
    subscribed(Hook::OnOvenToggle) && call(world, Hook::OnOvenToggle, oven, Some(player), Args::default())
}

/// OnStructureUpgrade(block, player, grade, skin) — BuildingBlock.DoUpgradeToGrade before
/// `CanAffordUpgrade`.
pub fn structure_upgrade(world: &mut World, block: Entity, player: Entity, grade: i32, skin: u64) -> bool {
    subscribed(Hook::OnStructureUpgrade)
        && call(world, Hook::OnStructureUpgrade, block, Some(player), Args { prefab: grade as u32, value: skin, ..Args::default() })
}

/// OnStructureRepair(entity, player) — BaseCombatEntity.DoRepair past `repair.enabled`, before
/// the cooldown check: non-null skips the repair.
pub fn structure_repair(world: &mut World, entity: Entity, player: Entity) -> bool {
    subscribed(Hook::OnStructureRepair) && call(world, Hook::OnStructureRepair, entity, Some(player), Args::default())
}

/// OnPlayerViolation(player, type, amount, gameObject) — start of AntiHack.AddViolation: non-null
/// skips it. The gameObject is not passed (null).
pub fn player_violation(world: &mut World, player: Entity, kind: i32, amount: f32) -> bool {
    subscribed(Hook::OnPlayerViolation)
        && call(world, Hook::OnPlayerViolation, player, None, Args { ints: [kind, 0, 0], position: [amount, 0.0, 0.0], ..Args::default() })
}

/// OnFuelConsume(oven, fuel, burnable) — start of BaseOven.ConsumeFuel: non-null skips it. The
/// host finds the fuel by `uid` in the oven's inventory mirror, else builds it from `item`.
pub fn fuel_consume(world: &mut World, oven: Entity, uid: u64, mut item: rsf_plugins::HookItem) -> bool {
    subscribed(Hook::OnFuelConsume)
        && call(world, Hook::OnFuelConsume, oven, None, Args { value: uid, item: Some(&mut item), ..Args::default() })
}

/// OnFindBurnable(oven) — start of BaseOven.FindBurnable: a returned Item's uid (0 = not one of
/// the oven's), else None.
pub fn find_burnable(world: &mut World, oven: Entity) -> Option<u64> {
    if !subscribed(Hook::OnFindBurnable) {
        return None;
    }
    call_full(world, Hook::OnFindBurnable, oven, None, Args::default()).filter(|o| o.handled).map(|o| o.id)
}

/// OnExplosiveThrown / OnExplosiveDropped(player, entity, weapon) — ThrownWeapon.DoThrow after
/// `DoThrowImpl` (the entity may be none), DoDrop after `SpawnThrownEntity`. Result ignored.
pub fn explosive(world: &mut World, hook: Hook, player: Entity, thrown: Option<Entity>, weapon: Entity) {
    if subscribed(hook) {
        let third = super::view::info(world, weapon);
        call(world, hook, player, thrown, Args { third, ..Args::default() });
    }
}

/// OnTurretTarget(turret, target) — start of AutoTurret.SetTarget (target may be none).
pub fn turret_target(world: &mut World, turret: Entity, target: Option<Entity>) -> bool {
    subscribed(Hook::OnTurretTarget) && call(world, Hook::OnTurretTarget, turret, target, Args::default())
}

/// PlayerInventory.MoveItem's arguments as read.
pub struct MoveArgs {
    pub uid: u64,
    pub container: u64,
    pub slot: i32,
    pub amount: i32,
    pub modifier: i32,
}

/// CanMoveItem(item, inventory, container, slot, amount, modifier) — PlayerInventory.MoveItem once
/// the item is found: non-null refuses the move. `loot` = an item of the open loot source (the
/// host builds it from a `HookItem`); none = the player's own (its proxy's).
pub fn can_move_item(world: &mut World, player: Entity, m: &MoveArgs, loot: Option<&crate::item::Item>) -> bool {
    if !subscribed(Hook::CanMoveItem) {
        return false;
    }
    let mut item = loot.map(|i| rsf_plugins::HookItem { item_id: i.itemid, amount: i.amount, skin: i.skin });
    let args = Args { value: m.uid, value2: m.container, ints: [m.slot, m.amount, m.modifier], item: item.as_mut(), ..Args::default() };
    call(world, Hook::CanMoveItem, player, None, args)
}
