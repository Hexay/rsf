//! Oxide hooks on shots, drinks, NPC corpses and dying containers (docs/server/PLUGINS-HOOKS.md). As `hooks`: each
//! starts with its `subscribed` bit; `true` = a plugin returned non-null (the vanilla method
//! returns). Slots: dotnet/RsfHost/CombatHooks.cs.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, subscribed};

use super::hooks::{call, take_container_sets};

/// OnNpcTarget(npc, target) — Oxide's IOnNpcTarget at the end of Gen2 `SenseComponent.CanTarget`;
/// non-null: it cannot target.
pub fn npc_target(world: &mut World, npc: Entity, target: Entity) -> bool {
    subscribed(Hook::OnNpcTarget) && call(world, Hook::OnNpcTarget, npc, Some(target), Args::default())
}

/// OnWeaponFired(gun, player, ItemModProjectile, ProjectileShoot) — BaseProjectile.CLProject after
/// the projectile loop. `shoot` = the RPC's ProjectileShoot bytes; `ammo` = its item id.
pub fn weapon_fired(world: &mut World, gun: Entity, player: Entity, ammo: i32, shoot: &[u8]) {
    if subscribed(Hook::OnWeaponFired) {
        call(world, Hook::OnWeaponFired, gun, Some(player), Args { ints: [ammo, 0, 0], bytes: shoot, ..Args::default() });
    }
}

pub fn corpse_hooked() -> bool {
    subscribed(Hook::OnCorpsePopulate)
}

/// OnCorpsePopulate(npc, corpse) — NPCPlayer.CreateCorpse after Spawn, before its containers are
/// cleared and ApplyLoot; true = a plugin returned a BaseCorpse (the method returns it). The
/// plugin's edits of the corpse's containers apply at once, so the clear sees them.
pub fn corpse_populate(world: &mut World, npc: Entity, corpse: Entity) -> bool {
    let skip = call(world, Hook::OnCorpsePopulate, npc, Some(corpse), Args::default());
    let id = world.get::<crate::entity::Networkable>(corpse).map_or(0, |n| n.id.0);
    for k in 0..3u64 {
        for set in take_container_sets(world, id | (k + 1) << 56) {
            super::writes::container(world, set);
        }
    }
    skip
}

/// OnContainerDropItems(container) — DropUtil.DropItems after its guards, `e`'s LootInventory still
/// whole; true = nothing drops. The plugin's edits apply at once, so the drop sees them.
pub fn container_drop_items(world: &mut World, e: Entity) -> bool {
    if !subscribed(Hook::OnContainerDropItems) {
        return false;
    }
    let skip = call(world, Hook::OnContainerDropItems, e, None, Args::default());
    let id = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
    for set in take_container_sets(world, id) {
        super::writes::container(world, set);
    }
    skip
}

/// OnHelicopterDropCrate(ch47) — start of CH47HelicopterAIController.DropCrate. Result ignored.
pub fn simple(world: &mut World, hook: Hook, e: Entity) {
    super::hooks::simple(world, hook, e);
}

/// OnCrateSpawned(heli or bradley, crate) — PatrolHelicopter/BradleyAPC.OnDied, each crate once
/// its locking fireball is set. Result ignored.
pub fn crate_spawned(world: &mut World, e: Entity, c: Entity) {
    if subscribed(Hook::OnCrateSpawned) {
        call(world, Hook::OnCrateSpawned, e, Some(c), Args::default());
    }
}

/// OnPatrolHelicopterTakeDamage(heli, info) — start of PatrolHelicopter.Hurt: plugins scale the
/// damage in place; true = non-null (Hurt returns).
pub fn heli_take_damage(world: &mut World, e: Entity, info: &mut crate::combat::hit::HitInfo) -> bool {
    if !subscribed(Hook::OnPatrolHelicopterTakeDamage) {
        return false;
    }
    let (position, bone, weapon_prefab) = super::hooks::hit_parts(world, info);
    let hit = rsf_plugins::Hit { damage: &mut info.damage_types.0, position, bone, weapon_prefab };
    call(world, Hook::OnPatrolHelicopterTakeDamage, e, info.initiator, Args { hit: Some(hit), ..Args::default() })
}

/// OnPlayerDrink(player, container) — LiquidContainer.SVDrink once the player can consume.
pub fn player_drink(world: &mut World, player: Entity, container: Entity) -> bool {
    subscribed(Hook::OnPlayerDrink) && call(world, Hook::OnPlayerDrink, player, Some(container), Args::default())
}
