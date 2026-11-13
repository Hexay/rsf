//! Oxide hooks on a player's actions: death, attacks, looting a player, mounts, ovens, upgrades
//! (docs/server/PLUGINS.md § Entity hooks). As `hooks`: each starts with its `subscribed` bit; a
//! `bool` return = a plugin returned non-null (the vanilla method then returns).

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hit, Hook, subscribed};

use super::hooks::{call, call_out, hit_parts};
use crate::combat::hit::HitInfo;

/// `hook(e, info)` with the hit's damage in/out (plugins scale it in place); `other` = the hit's
/// initiator, `third` = its hit entity.
fn with_hit(world: &mut World, hook: Hook, e: Entity, info: &mut HitInfo) -> bool {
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
