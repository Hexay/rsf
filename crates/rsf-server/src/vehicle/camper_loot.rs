//! A car module's `CanBeLooted`, and `VehicleModuleCamper`'s locker, barbecue and storage box: who opens them,
//! which one a car lift shows, and what a destroyed camper drops.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::CamperModule;

use super::mount::Mounted;
use super::{parent_of, prefab};
use crate::entity::bounds::{center_point, world_bounds};
use crate::loot::LootInventory;
use crate::loot::panel::player_open_loot;
use crate::rpc_surface::{Guard, guards::test};
use crate::truth::StringPool;

fn is(world: &World, e: Entity, t: &str) -> bool {
    prefab(world, e).is_some_and(|i| i.is(t))
}

pub fn is_camper(world: &World, e: Entity) -> bool {
    is(world, e, "VehicleModuleCamper")
}

/// port: BaseVehicleModule.CanBeLooted — off a vehicle refuses, a `ModularCar` answers for its modules.
#[crate::probe::hit]
fn vehicle_allows(world: &World, module: Entity, player: Entity) -> bool {
    let Some(car) = parent_of(world, module).filter(|&v| is(world, v, "BaseModularVehicle")) else { return false };
    !is(world, car, "ModularCar") || super::loot::car_can_be_looted(world, car, player)
}

/// The virtual `BaseVehicleModule.CanBeLooted`: only the camper's asks more than its vehicle.
pub fn module_can_be_looted(world: &World, module: Entity, player: Entity) -> bool {
    if is_camper(world, module) { can_be_looted(world, module, player) } else { vehicle_allows(world, module, player) }
}

/// port: VehicleModuleCamper.CanBeLooted — on a live vehicle the player must also be on this module.
#[crate::probe::port(this = module)]
pub fn can_be_looted(world: &World, module: Entity, player: Entity) -> bool {
    let car = parent_of(world, module).filter(|&v| is(world, v, "BaseModularVehicle"));
    if car.is_some_and(|c| crate::combat::state::is_dead(world, c)) {
        return vehicle_allows(world, module, player);
    }
    vehicle_allows(world, module, player) && is_on_this_module(world, module, player)
}

/// port: VehicleModuleSeating.IsOnThisModule — seated on a mountable of the module's own.
#[crate::probe::hit]
fn seated_on_module(world: &World, module: Entity, player: Entity) -> bool {
    let seat = world.get::<Mounted>(player).map(|m| m.seat);
    seat.and_then(|s| parent_of(world, s)) == Some(module)
}

/// port: VehicleModuleCamper.IsOnThisModule — or seated anywhere with the player's centre in the module's bounds.
#[crate::probe::port(this = module)]
pub fn is_on_this_module(world: &World, module: Entity, player: Entity) -> bool {
    seated_on_module(world, module, player)
        || world.get::<Mounted>(player).is_some()
            && world_bounds(world, module).is_some_and(|b| b.contains(center_point(world, player)))
}

/// `activeLocker` / `activeBbq` / `activeStorage`, as the module's save carries them.
fn active(world: &World, module: Entity, field: fn(&CamperModule) -> NetworkableId) -> Option<Entity> {
    let id = field(world.get::<crate::entity::saved::Restored>(module)?.0.camper_module.as_deref()?).0;
    (id != 0).then(|| crate::farming::entity_of(world, id)).flatten()
}

/// The camper's two loot RPCs (guard `MaxDistance(3)`); `false` when `name` or `target` is none of them.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, name: u32) -> bool {
    if !is_camper(world, target) {
        return false;
    }
    let pool = world.resource::<StringPool>();
    let open = match name {
        n if n == pool.get("RPC_OpenLocker") => rpc_open_locker,
        n if n == pool.get("RPC_OpenStorage") => rpc_open_storage,
        _ => return false,
    };
    if test(world, player, target, name, Guard::distance(3.0)) {
        open(world, player, target);
    }
    true
}

/// port: VehicleModuleCamper.RPC_OpenLocker
#[crate::probe::port(this = module)]
pub fn rpc_open_locker(world: &mut World, player: Entity, module: Entity) {
    open_active(world, player, module, |c| c.locker_id);
}

/// port: VehicleModuleCamper.RPC_OpenStorage
#[crate::probe::port(this = module)]
pub fn rpc_open_storage(world: &mut World, player: Entity, module: Entity) {
    open_active(world, player, module, |c| c.storage_id);
}

fn open_active(world: &mut World, player: Entity, module: Entity, field: fn(&CamperModule) -> NetworkableId) {
    if !can_be_looted(world, module, player) {
        tracing::debug!(target: "rsf_server::validate", "camper loot RPC: CanBeLooted");
        return;
    }
    if let Some(e) = active(world, module, field) {
        player_open_loot(world, player, e);
    }
}

/// port: VehicleModuleCamper.GetContainer — the first of locker, barbecue and storage that holds something.
#[crate::probe::port(this = module)]
pub fn get_container(world: &World, module: Entity) -> Option<Entity> {
    let fields: [fn(&CamperModule) -> NetworkableId; 3] = [|c| c.locker_id, |c| c.bbq_id, |c| c.storage_id];
    let holds = |e: &Entity| world.get::<LootInventory>(*e).is_some_and(|c| !c.0.items.is_empty());
    fields.into_iter().filter_map(|f| active(world, module, f)).find(holds)
}

/// port: VehicleModuleCamper.DoServerDestroy — `vehicle.vehiclesdroploot` (on): storage, barbecue, then locker
/// drop their items.
#[crate::probe::port(this = module)]
pub fn do_server_destroy(world: &mut World, module: Entity) {
    let fields: [fn(&CamperModule) -> NetworkableId; 3] = [|c| c.storage_id, |c| c.bbq_id, |c| c.locker_id];
    for f in fields {
        if let Some(e) = active(world, module, f) {
            crate::loot::drop_items(world, e);
        }
    }
}
