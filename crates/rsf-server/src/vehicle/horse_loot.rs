//! Looting a horse: `RidableHorse.SERVER_OpenLoot` puts its equipment (or, asked for
//! "storage", its storage) in the loot panel; items go in and out through MoveItem as with a box
//! (`loot::source` finds the open one of the two).

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, NetResult};

use super::{HorseInventories, equipment_update};
use crate::base::flags;
use crate::vehicle::base_vehicle::{any_mounted, player_is_mounted};
use crate::entity::NetworkDirty;
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::loot::panel::{Looting, clear, open_panel, send_update, start_looting};
use crate::loot::player_loot::{LootRef, add_container};
use crate::loot::pickup::can_interact;
use crate::vector::RpcRead;

/// `StringPool.Get("SERVER_OpenLoot")` (RidableHorse.OnRpcMessage).
pub const SERVER_OPEN_LOOT: u32 = 3_442_949_235;
/// `lootPanelName`, `storagePanelName` (the one `RidableHorse` prefab's).
pub(super) const LOOT_PANEL: &str = "animal";
pub(super) const STORAGE_PANEL: &str = "animal-storage";

pub fn held(inv: &HorseInventories, storage: bool) -> &ItemContainer {
    if storage { &inv.0 } else { &inv.1 }
}

pub fn held_mut(inv: &mut HorseInventories, storage: bool) -> &mut ItemContainer {
    if storage { &mut inv.0 } else { &mut inv.1 }
}

/// Which of `horse`'s containers `looter` has open: its storage, else its equipment.
pub fn opened(world: &World, looter: Entity, horse: Entity) -> Option<bool> {
    let l = world.get::<Looting>(looter)?;
    l.containers.iter().find_map(|c| if let LootRef::Horse(e, storage) = *c { (e == horse).then_some(storage) } else { None })
}

pub fn is_horse(world: &World, e: Entity) -> bool {
    world.get::<HorseInventories>(e).is_some()
}

/// What `EquipmentItemFilter` reads of a horse's flags (`IsForSale`, `HasSaddle`), before a move.
pub fn refresh_filter(world: &mut World, horse: Entity) {
    if !is_horse(world, horse) {
        return;
    }
    let taken = [flags::RESERVED2, flags::RESERVED9, flags::RESERVED10].iter().any(|&f| flags::has(world, horse, f));
    if let Some(mut inv) = world.get_mut::<HorseInventories>(horse) {
        inv.bypass_change_detection().1.accept = Accept::AnimalEquipment { saddle: !taken };
    }
}

/// port: RidableHorse.CanOpenStorage — nobody rides it, or the looter does.
#[crate::probe::hit]
fn can_open_storage(world: &World, horse: Entity, player: Entity) -> bool {
    !any_mounted(world, horse) || player_is_mounted(world, horse, player)
}

/// port: RidableHorse.SERVER_OpenLoot (guard IsVisible(3)) — interactable looter,
/// `CanOpenStorage` (`needsBuildingPrivilegeToUse` is off), `StartLootingEntity`, the chosen
/// container, `SendImmediate`, `RPC_OpenLootPanel`, `SendNetworkUpdate`. `false`: no horse.
#[crate::probe::hit]
pub fn server_open_loot(world: &mut World, player: Entity, horse: Entity, rpc: RpcRead) -> NetResult<bool> {
    if !is_horse(world, horse) {
        return Ok(false);
    }
    if !crate::rpc_surface::guards::test(world, player, horse, SERVER_OPEN_LOOT, crate::rpc_surface::Guard::IsVisible(3.0)) {
        return Ok(true);
    }
    let storage = NetReader::new(&rpc.0).string()? == "storage";
    if !can_interact(world, player) || !can_open_storage(world, horse, player) || crate::plugins::hooks::can_loot_entity(world, player, horse) {
        return Ok(true);
    }
    clear(world, player);
    start_looting(world, player, horse);
    add_container(world, player, LootRef::Horse(horse, storage));
    send_update(world, player);
    open_panel(world, player, if storage { STORAGE_PANEL } else { LOOT_PANEL });
    world.entity_mut(horse).insert(NetworkDirty);
    Ok(true)
}

/// port: RidableHorse.OnInventoryDirty (either container's `onDirty`) — `EquipmentUpdate`, whose
/// `SendNetworkUpdate` goes out for a spawned horse.
#[crate::probe::hit]
pub fn on_inventory_dirty(world: &mut World, horse: Entity) {
    equipment_update(world, horse);
    world.entity_mut(horse).insert(NetworkDirty);
}
