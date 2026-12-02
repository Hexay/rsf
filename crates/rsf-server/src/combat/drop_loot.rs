//! Looting a `DroppedItemContainer`: `RPC_OpenLoot` opens its one container in the loot panel
//! (items come out through MoveItem on the loot source), `PlayerStoppedLooting` kills it once
//! empty or restarts its removal timer, and `RemoveMe` waits while it is open.
//! Not yet: `InVerifiedSafeCombatZone` (no safe combat zones are ported: always false),
//! `BuryLeftoverItems` (no `BuriedItems`).

use bevy_ecs::prelude::*;

use super::drop_container::{is_drop, reset_removal_time};
use crate::base::flags::{self, RESERVED1, RESERVED2};
use crate::entity::player::Player;
use crate::entity::Networkable;
use crate::loot::LootInventory;
use crate::loot::panel::{RPC_OPEN_LOOT, clear, open_panel, send_update, set_open, start_looting};
use crate::loot::pickup::can_interact;
use crate::truth::Prefabs;

/// `BaseEntity.Flags.Open`.
const OPEN: i32 = 8;
/// `PlayerCorpse.CantLootSafeZoneError`.
const CANT_LOOT_SAFE_ZONE: crate::building::errors::Phrase = ("error_cantlootsafezone", "Cannot loot other players in safe zones");
/// `player.adminsafezonelooting` (default).
const ADMIN_SAFE_ZONE_LOOTING: bool = false;
/// `ItemOwnershipPhrases.LootedPhrase`.
const LOOTED: &str = "ownership.looted";

/// `DroppedItemContainer.firstLooted`.
#[derive(Component, Debug, Clone, Copy)]
struct FirstLooted;

fn fields(world: &World, e: Entity) -> Option<crate::truth::base_fields::DroppedFields> {
    let n = world.get::<Networkable>(e)?;
    world.resource::<Prefabs>().get(n.prefab_id)?.fields.base.dropped.clone()
}

/// port: BasePlayer.IsBlockedFromLootingByMountable — the seat's `blockLooting`.
#[crate::probe::hit]
fn blocked_by_mountable(world: &World, player: Entity) -> bool {
    let Some(seat) = world.get::<crate::vehicle::mount::Mounted>(player).map(|m| m.seat) else { return false };
    let prefabs = world.resource::<Prefabs>();
    world.get::<Networkable>(seat).and_then(|n| prefabs.get(n.prefab_id)).is_some_and(|p| p.fields.base.block_looting)
}

/// port: DroppedItemContainer.RPC_OpenLoot (guard IsVisible(3)) — an inventory and `CanLoot`
/// (not blocked by the looter's mount), then `PlayerOpenLoot`. `false`: not a drop.
#[crate::probe::hit]
pub fn rpc_open_loot(world: &mut World, player: Entity, target: Entity) -> bool {
    if !is_drop(world, target) {
        return false;
    }
    if world.get::<LootInventory>(target).is_none()
        || !crate::rpc_surface::guards::test(world, player, target, RPC_OPEN_LOOT, crate::rpc_surface::Guard::IsVisible(3.0))
        || blocked_by_mountable(world, player)
    {
        return true;
    }
    player_open_loot(world, player, target);
    true
}

/// port: DroppedItemContainer.PlayerOpenLoot — `CanInteract`, `StartLootingEntity` (Clear, then
/// `OnStartBeingLooted`), Open (local), the container, `SendImmediate`,
/// `RPC_OpenLootPanel(lootPanelName)`, `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn player_open_loot(world: &mut World, player: Entity, target: Entity) {
    if !can_interact(world, player) || crate::plugins::hooks::can_loot_entity(world, player, target) {
        return;
    }
    clear(world, player);
    if !on_start_being_looted(world, target, player) {
        return;
    }
    start_looting(world, player, target);
    set_open(world, target, true);
    crate::loot::player_loot::add_container(world, player, crate::loot::player_loot::LootRef::Inventory(target));
    send_update(world, player);
    let panel = fields(world, target).map(|f| f.loot_panel_name).unwrap_or_default();
    open_panel(world, player, &panel);
}

/// port: DroppedItemContainer.OnStartBeingLooted — another player's drop is refused in a safe
/// zone (a toast) and an `onlyOwnerLoot` one to anyone else; the first looter owns an NPC's
/// items (`playerSteamID` ≤ 10000000); Reserved2 on; `EvaluateBagConditions`.
#[crate::probe::hit]
fn on_start_being_looted(world: &mut World, drop: Entity, player: Entity) -> bool {
    let owner = world.get::<super::drop_container::DroppedItemContainer>(drop).map_or(0, |d| d.player_steam_id);
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    let admin = ADMIN_SAFE_ZONE_LOOTING && crate::deployable::signs::access::is_admin(world, player);
    let in_zone = crate::world::safe_zone_trigger::in_safe_zone(world, player) || crate::world::safe_zone_trigger::entity_in_safe_zone(world, drop);
    if owner != 0 && !admin && in_zone && userid != owner {
        crate::building::errors::show_toast(world, player, CANT_LOOT_SAFE_ZONE, &[]);
        return false;
    }
    if !admin && fields(world, drop).is_some_and(|f| f.only_owner_loot) && userid != owner {
        return false;
    }
    if world.get::<FirstLooted>(drop).is_none() {
        if owner != 0 && owner <= 10_000_000 {
            take_ownership(world, drop, player);
        }
        world.entity_mut(drop).insert(FirstLooted);
    }
    flags::set(world, drop, RESERVED2, true);
    evaluate_bag_conditions(world, drop);
    true
}

fn take_ownership(world: &mut World, drop: Entity, player: Entity) {
    let Some(mut inv) = world.get_mut::<LootInventory>(drop).map(|mut l| std::mem::take(&mut l.0.items)) else { return };
    for item in &mut inv {
        crate::item_create::set_ownership_by(world, item, player, LOOTED);
    }
    if let Some(mut l) = world.get_mut::<LootInventory>(drop) {
        l.0.items = inv;
    }
}

/// port: DroppedItemContainer.EvaluateBagConditions — Reserved1 while it holds more than 3 items
/// and its rigidbody sleeps.
#[crate::probe::hit]
fn evaluate_bag_conditions(world: &mut World, drop: Entity) {
    let count = world.get::<LootInventory>(drop).map_or(0, |l| l.0.items.len());
    let on = count > 3 && sleeping(world, drop);
    flags::set(world, drop, RESERVED1, on);
}

/// `Rigidbody.IsSleeping`: no moving body left (`item_physics` drops it once asleep).
fn sleeping(world: &World, e: Entity) -> bool {
    #[cfg(feature = "physx")]
    if let Some(b) = world.get::<crate::item_physics::physx::PhysxBody>(e) {
        return matches!(b, crate::item_physics::physx::PhysxBody::Live { asleep: true, .. });
    }
    world.get::<crate::item_physics::ItemBody>(e).is_none()
}

/// port: DroppedItemContainer.PlayerStoppedLooting — emptied: Kill; else `ResetRemovalTime`,
/// Open off, `SendNetworkUpdate`; then `EvaluateBagConditions`. `false`: not a drop.
#[crate::probe::hit]
pub fn stopped_looting(world: &mut World, drop: Entity) -> bool {
    if !is_drop(world, drop) {
        return false;
    }
    if world.get::<LootInventory>(drop).is_none_or(|l| l.0.items.is_empty()) {
        crate::entity::kill::kill(world, drop);
        return true;
    }
    reset_removal_time(world, drop);
    set_open(world, drop, false);
    evaluate_bag_conditions(world, drop);
    true
}

/// port: DroppedItemContainer.RemoveMe — open: `ResetRemovalTime`; else Kill.
#[crate::probe::hit]
pub fn remove_me(world: &mut World, drop: Entity) {
    if flags::get(world, drop) & OPEN != 0 {
        return reset_removal_time(world, drop);
    }
    crate::entity::kill::kill(world, drop);
}
