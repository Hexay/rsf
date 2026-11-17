//! Sites only plugins call (docs/server/PLUGINS.md § Plugin calls): the stand-in body
//! (dotnet/Standin/Impl/Calls.cs) queues the call, and our port runs here after the managed call.
//! Slots: SetParent `other` = parent (0 = none), `i` = (bone, worldPositionStays | sendImmediate << 1);
//! Hurt `f[0]` = amount, `i` = (DamageType, useProtection), `other` = attacker; DismountPlayer
//! `other` = player, `i[0]` = lite.

use bevy_ecs::prelude::*;
use rsf_plugins::{Route, Site};

use crate::entity::player::Player;

pub(super) fn original(world: &mut World, site: Site, e: Option<Entity>, call: &Route) {
    let Some(e) = e else { return };
    let other = super::route::entity(world, call.other);
    if call.other != 0 && other.is_none() {
        return;
    }
    let player = world.get::<Player>(e).is_some();
    match site {
        // A player keeps its world pose (`parent::set_parent`: TriggerParent's path).
        Site::BaseEntitySetParent if player => crate::parent::set_parent(world, e, other),
        Site::BaseEntitySetParent => {
            let flags = call.i[1];
            crate::children::parenting::set_parent(world, e, other, call.i[0] as u32, flags & 1 != 0, flags & 2 != 0);
        }
        Site::BaseCombatEntityHurt => {
            let ty = call.i[0] as usize;
            if ty < crate::truth::fields::DAMAGE_TYPES {
                crate::combat::hurt_call::hurt_amount(world, e, call.f[0], ty, other, call.i[1] != 0);
            }
        }
        // BasePlayer.EndLooting: `inventory.loot.Clear()`.
        Site::BasePlayerEndLooting | Site::PlayerLootClear if player => crate::loot::panel::clear(world, e),
        Site::BasePlayerEnsureDismounted if player => crate::vehicle::mount::ensure_dismounted(world, e),
        // The HitInfo is not passed: the death's initiator is `lastAttacker`'s.
        Site::BasePlayerDie if player => crate::combat::wounded::die(world, e, None),
        // BaseMountable.DismountPlayer returns unless `_mounted == player`.
        Site::BaseMountableDismountPlayer => {
            match other.filter(|&p| crate::vehicle::mount::mounted_on(world, e) == Some(p)) {
                Some(p) if call.i[0] != 0 => crate::vehicle::dismount::dismount_player_lite(world, p, e),
                Some(p) => crate::vehicle::dismount::dismount_player(world, p, e, None),
                None => {}
            }
        }
        Site::BaseOvenStartCooking => crate::base::oven::start_cooking(world, e),
        Site::BaseOvenStopCooking => crate::base::oven::stop_cooking(world, e),
        Site::BaseNetworkableLimitNetworking => crate::entity::held::set_limit_networking(world, e, call.i[0] != 0),
        Site::BaseNetworkableKill =>crate::entity::kill::kill_mode(world, e, rsf_net::DestroyMode(call.i[0] as u8)),
        Site::LootContainerSpawnLoot | Site::LootContainerPopulateLoot => {
            // The plugin's edits so far first (RsfHost flushed them into this call's effects).
            let id = call.ent;
            for set in rsf_plugins::take_container_sets(id) {
                super::writes::container(world, set);
            }
            match site {
                Site::LootContainerSpawnLoot => crate::loot::refresh::spawn_loot(world, e),
                _ => crate::loot::fill::populate_loot(world, e),
            }
        }
        _ => {}
    }
}
