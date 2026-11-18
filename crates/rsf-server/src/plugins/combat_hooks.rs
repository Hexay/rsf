//! Oxide hooks on shots, drinks and NPC corpses (docs/server/PLUGINS-HOOKS.md). As `hooks`: each
//! starts with its `subscribed` bit; `true` = a plugin returned non-null (the vanilla method
//! returns). Slots: dotnet/RsfHost/CombatHooks.cs.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, subscribed};

use super::hooks::{call, take_container_sets};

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

/// OnPlayerDrink(player, container) — LiquidContainer.SVDrink once the player can consume.
pub fn player_drink(world: &mut World, player: Entity, container: Entity) -> bool {
    subscribed(Hook::OnPlayerDrink) && call(world, Hook::OnPlayerDrink, player, Some(container), Args::default())
}
