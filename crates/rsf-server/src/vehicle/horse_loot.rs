//! Looting a horse: `RidableHorse.SERVER_OpenLoot` puts its equipment (or, asked for
//! "storage", its storage) in the loot panel; items come out through MoveItem. Moving items in
//! (and the `OnInventoryDirty` → `EquipmentUpdate` it runs) is not ported.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, NetResult};
use rsf_proto::generated::protobuf::ItemContainer as ProtoContainer;

use super::{HorseInventories, equipment_update};
use crate::vehicle::base_vehicle::{any_mounted, player_is_mounted};
use crate::entity::NetworkDirty;
use crate::item::ItemContainer;
use crate::item::save::save_container;
use crate::loot::component_take::{settle_in, take_out};
use crate::loot::panel::{clear, open_panel, send_update, start_looting};
use crate::loot::pickup::can_interact;
use crate::vector::RpcRead;

/// `StringPool.Get("SERVER_OpenLoot")` (RidableHorse.OnRpcMessage).
pub const SERVER_OPEN_LOOT: u32 = 3_442_949_235;
/// `lootPanelName`, `storagePanelName` (the one `RidableHorse` prefab's).
pub(super) const LOOT_PANEL: &str = "animal";
pub(super) const STORAGE_PANEL: &str = "animal-storage";

/// The horse container `AddContainer` put in a looter's panel: storage, else equipment.
#[derive(Component, Debug, Clone, Copy)]
pub struct HorseLoot {
    pub storage: bool,
}

fn held(inv: &HorseInventories, storage: bool) -> &ItemContainer {
    if storage { &inv.0 } else { &inv.1 }
}

fn container(inv: &mut HorseInventories, storage: bool) -> &mut ItemContainer {
    if storage { &mut inv.0 } else { &mut inv.1 }
}

pub fn is_horse(world: &World, e: Entity) -> bool {
    world.get::<HorseInventories>(e).is_some()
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
    world.entity_mut(player).insert(HorseLoot { storage });
    send_update(world, player);
    open_panel(world, player, if storage { STORAGE_PANEL } else { LOOT_PANEL });
    world.entity_mut(horse).insert(NetworkDirty);
    Ok(true)
}

/// The container in `looter`'s panel while it loots `horse`.
pub fn containers(world: &World, looter: Entity, horse: Entity) -> Vec<ProtoContainer> {
    let (Some(inv), Some(l)) = (world.get::<HorseInventories>(horse), world.get::<HorseLoot>(looter)) else {
        return Vec::new();
    };
    vec![save_container(held(inv, l.storage))]
}

/// Item `uid` in the horse container open in `looter`'s panel.
pub fn find_item(world: &World, looter: Entity, horse: Entity, uid: u64) -> Option<crate::item::Item> {
    let storage = world.get::<HorseLoot>(looter)?.storage;
    let inv = world.get::<HorseInventories>(horse)?;
    held(inv, storage).items.iter().find(|i| i.uid == uid).cloned()
}

/// port: PlayerInventory.MoveItem of an item in a looted horse's open container. `false` when
/// `uid` is not in it.
#[crate::probe::hit]
pub fn move_from(world: &mut World, looter: Entity, horse: Entity, uid: u64, to: u64, slot: i32, amount: i32) -> bool {
    let (Some(storage), Some(item)) = (world.get::<HorseLoot>(looter).map(|l| l.storage), find_item(world, looter, horse, uid)) else {
        return false;
    };
    take_out(world, looter, horse, item, to, slot, amount, |world, left| {
        if let Some(mut inv) = world.get_mut::<HorseInventories>(horse) {
            settle_in(container(&mut inv, storage), uid, left);
        }
        on_inventory_dirty(world, horse);
    })
}

/// port: RidableHorse.OnInventoryDirty (either container's `onDirty`) — `EquipmentUpdate`, whose
/// `SendNetworkUpdate` goes out for a spawned horse.
#[crate::probe::hit]
fn on_inventory_dirty(world: &mut World, horse: Entity) {
    equipment_update(world, horse);
    world.entity_mut(horse).insert(NetworkDirty);
}
