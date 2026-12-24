//! A car's modules edited on a lift: items in and out of its `ModularVehicleInventory`, each with its module entity.

use bevy_ecs::prelude::*;

use super::ModularInventory;
use crate::entity::player_inv_events::CanMoveFromResponse;
use crate::entity::saved::Restored;
use crate::item::{Item, ItemContainer};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;
use crate::vehicle::attached_modules::attached;
use crate::vehicle::conditionals::{self, data::ModuleData};
use crate::vehicle::modular_preset::{create_module, socket_pose};

const CANT_MOVE_CHASSIS: (&str, &str) = ("error.chassismove", "Cannot move item: Can't move vehicle chassis!");
const STORAGE_CANT_BE_MOVED: (&str, &str) = ("error.itemsinstorage", "Cannot move item: Storage contains items!");
/// `PlayerInventoryErrors.CannotMoveItem`.
const CANNOT_MOVE: (&str, &str) = ("error_cannotmoveitem", "Cannot move item!");

pub fn container(world: &World, car: Entity, chassis: bool) -> Option<&ItemContainer> {
    world.get::<ModularInventory>(car).map(|i| if chassis { &i.chassis } else { &i.modules })
}

/// port: BaseModularVehicle.GetVehicleItem
#[crate::probe::hit(vector = super::vector::vehicle_item)]
pub fn get_vehicle_item(world: &World, car: Entity, uid: u64) -> Option<Item> {
    [true, false].into_iter().find_map(|c| container(world, car, c)?.items.iter().find(|i| i.uid == uid).cloned())
}

pub fn is_chassis(world: &World, item: &Item) -> bool {
    world.resource::<ItemDefinitions>().get(item.itemid).is_some_and(|d| d.chassis_sockets.is_some())
}

/// `ItemModVehicleModule`: its module prefab.
pub fn module_prefab(world: &World, item: &Item) -> Option<u32> {
    world.resource::<ItemDefinitions>().get(item.itemid).and_then(|d| d.vehicle_module)
}

/// port: BaseModularVehicle.GetModuleForItem — ours: the attached module whose socket is the item's.
/// TODO(exact): `conditionals::attached` misses a module made after its car's spawn (never a `BodyChild`), so its
/// conditionals don't refresh.
#[crate::probe::hit(vector = super::vector::module_for_item)]
pub fn get_module_for_item(world: &World, car: Entity, item: &Item) -> Option<Entity> {
    module_prefab(world, item)?;
    let socket = |m: Entity| world.get::<Restored>(m).and_then(|r| r.0.vehicle_module.as_ref()).map(|v| v.socket_index);
    let made = attached(world, car).into_iter().find(|&m| socket(m) == Some(item.position));
    made.or_else(|| conditionals::module_at_socket(world, car, item.position))
}

fn holds_items(world: &World, e: Entity) -> bool {
    world.get::<LootInventory>(e).is_some_and(|c| !c.0.items.is_empty())
}

/// port: BaseVehicleModule.CanBeMovedNow — a storage's, an engine's or a camper's containers must be empty.
#[crate::probe::hit]
fn can_be_moved_now(world: &mut World, module: Entity) -> bool {
    !crate::children::children_of(world, module).into_iter().any(|c| holds_items(world, c))
}

/// port: BaseModularVehicle.CanMoveFrom
#[crate::probe::hit(vector = super::vector::can_move_from)]
pub fn can_move_from(world: &mut World, car: Entity, item: &Item) -> CanMoveFromResponse {
    if is_chassis(world, item) {
        return Err(CANT_MOVE_CHASSIS);
    }
    match get_module_for_item(world, car, item) {
        Some(m) if !can_be_moved_now(world, m) => Err(cannot_be_moved_now_reason(world, m).unwrap_or(CANNOT_MOVE)),
        _ => Ok(()),
    }
}

/// port: BaseVehicleModule.CannotBeMovedNowReason — null but for a storage, an engine and a camper.
#[crate::probe::hit]
pub fn cannot_be_moved_now_reason(world: &World, module: Entity) -> Option<(&'static str, &'static str)> {
    let stores = crate::vehicle::prefab(world, module).is_some_and(|p| p.is("VehicleModuleStorage") || p.is("VehicleModuleCamper"));
    stores.then_some(STORAGE_CANT_BE_MOVED)
}

fn sockets_taken(world: &World, item: &Item) -> Option<i32> {
    let prefab = module_prefab(world, item)?;
    let n = world.get_resource::<ModuleData>().and_then(|d| d.modules.get(&prefab)).map_or(1, |m| m.sockets);
    i32::try_from(n).ok()
}

/// port: ModularVehicleInventory.SocketIsFree
#[crate::probe::hit]
fn socket_is_free(world: &World, modules: &ItemContainer, socket: i32, item: &Item) -> bool {
    let Some(i) = (0..=socket).rev().find_map(|n| modules.slot(n)) else { return true };
    let at = &modules.items[i];
    at.uid == item.uid || at.position + sockets_taken(world, at).unwrap_or(1) - 1 < socket
}

/// port: BaseModularVehicle.ModuleCanBeAdded — `socket` < 0: TryGetFreeSocket's. The socket, when it can.
#[crate::probe::hit(vector = super::vector::module_can_be_added)]
pub fn module_can_be_added(world: &World, car: Entity, item: &Item, socket: i32) -> Option<i32> {
    let modules = container(world, car, false)?;
    if world.resource::<ItemDefinitions>().get(item.itemid).is_none_or(|d| d.category != "Component") {
        return None;
    }
    let n = sockets_taken(world, item)?;
    let free = |first: i32| first >= 0 && first + n <= modules.capacity && (first..first + n).all(|s| socket_is_free(world, modules, s, item));
    if socket >= 0 { Some(socket).filter(|&s| free(s)) } else { (0..=modules.capacity - n).find(|&s| free(s)) }
}

/// port: ModularVehicleInventory.ModuleItemAdded — `item`, already allowed at `socket`, and its module entity.
#[crate::probe::hit]
pub fn module_item_added(world: &mut World, car: Entity, mut item: Item, socket: i32) {
    let (Some(prefab), Some(at)) = (module_prefab(world, &item), socket_pose(world, car, socket)) else { return };
    let condition = item.condition.map_or(0.0, |c| c.0);
    item.position = socket;
    if let Some(mut inv) = world.get_mut::<ModularInventory>(car) {
        let _ = inv.modules.insert(item);
        inv.modules.dirty = true;
    }
    create_module(world, car, prefab, socket, at, condition);
    crate::vehicle::mount::vehicle_update_mount_flags(world, car);
}

/// port: ModularVehicleInventory.ModuleItemRemoved — the item out of the container, its module entity killed.
/// TODO(exact): ModuleEntityRemoved's RefreshModulesExcept runs before the module's own colliders leave the body.
#[crate::probe::hit]
pub fn module_item_removed(world: &mut World, car: Entity, uid: u64) -> Option<Item> {
    let item = container(world, car, false)?.items.iter().find(|i| i.uid == uid).cloned()?;
    let module = get_module_for_item(world, car, &item);
    if let Some(mut inv) = world.get_mut::<ModularInventory>(car) {
        inv.modules.remove(uid);
        inv.modules.dirty = true;
    }
    if let Some(m) = module {
        crate::entity::kill::kill(world, m);
        if let Some(mut inv) = world.get_mut::<ModularInventory>(car) {
            inv.attached.retain(|&a| a != m);
        }
        conditionals::refresh_car(world, car);
        crate::vehicle::mount::vehicle_update_mount_flags(world, car);
    }
    Some(item)
}

/// `Item.condition = value` on a module item → OnModuleItemChanged's `SetHealth`.
pub fn repaired(world: &mut World, car: Entity, uid: u64) {
    let Some(mut inv) = world.get_mut::<ModularInventory>(car) else { return };
    let inv = &mut *inv;
    let Some(item) = inv.chassis.items.iter_mut().chain(inv.modules.items.iter_mut()).find(|i| i.uid == uid) else { return };
    let Some((c, max)) = item.condition.as_mut() else { return };
    *c = *max;
    let (health, item) = (*max, item.clone());
    if let Some(m) = get_module_for_item(world, car, &item) {
        crate::combat::health_port::set_health(world, m, health);
    }
}
