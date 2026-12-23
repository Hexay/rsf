//! The RPCs on a car's code lock (`modular_car::lock`): a keycode at its fuel, doors or storage and a broken
//! cockpit's destroy; and a storage module's plain open.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use super::loot;
use super::modular_car::lock;
use crate::deployable::ctx::{Args, rpc_group};
use crate::entity::bounds::{distance, eyes_position};
use crate::entity::rpc_server::RpcError;
use crate::loot::panel::player_open_loot;
use crate::rpc_surface::dispatch::{conditions, decl_for};

// TODO: ModularCarGarage's RPC_RequestAddLock, RPC_RequestRemoveLock and RPC_RequestNewCode, with the lift (`rsf_io::garage`)
const RPCS: [&str; 5] = [
    "VehicleModuleStorage.RPC_Open",
    "ModularCar.RPC_OpenFuelWithKeycode",
    "ModularCar.RPC_TryMountWithKeycode",
    "VehicleModuleStorage.RPC_TryOpenWithKeycode",
    "VehicleModuleSeating.RPC_DestroyLock",
];

/// port: VehicleModuleSeating.RPC_DestroyLock
/// port: VehicleModuleStorage.RPC_Open
#[crate::probe::hit]
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = decl_for(world, target, msg.name_id).filter(|d| RPCS.contains(&d.key)) else {
        return Ok(false);
    };
    if !conditions(world, player, target, decl, msg)? {
        return Ok(true);
    }
    match decl.method {
        "RPC_Open" => open_storage(world, player, target),
        "RPC_DestroyLock" => {
            if let Some(car) = lock::car_of_module(world, target)
                && lock::player_can_destroy_lock(world, target, car, player)
            {
                lock::remove_lock(world, car);
            }
        }
        _ => keycode(world, player, target, decl.key, msg)?,
    }
    Ok(true)
}

/// port: ModularCar.RPC_OpenFuelWithKeycode
/// port: ModularCar.RPC_TryMountWithKeycode
/// port: VehicleModuleStorage.RPC_TryOpenWithKeycode — `IsOnACar` first; the failure goes out on the car.
#[crate::probe::hit]
fn keycode(world: &mut World, player: Entity, target: Entity, key: &str, msg: &RpcMessage) -> Result<(), RpcError> {
    let storage = key.starts_with("VehicleModuleStorage");
    let Some(car) = (if storage { lock::car_of_module(world, target) } else { Some(target) }) else { return Ok(()) };
    let entered = NetReader::new(&msg.args).game_string(256)?;
    if !lock::try_open_with_code(world, car, player, &entered) {
        rpc_group(world, car, "CodeEntryFailed", Args::new());
        return Ok(());
    }
    match key {
        "ModularCar.RPC_OpenFuelWithKeycode" => open_fuel(world, player, car),
        "ModularCar.RPC_TryMountWithKeycode" => super::mount::wants_mount(world, player, car)?,
        _ => open_storage(world, player, target),
    }
    Ok(())
}

/// `CanBeLooted`, then `EntityFuelSystem.LootFuel`.
fn open_fuel(world: &mut World, player: Entity, car: Entity) {
    if loot::car_can_be_looted(world, car, player)
        && let Some(s) = loot::fuel_storage(world, car)
        && distance(world, s, eyes_position(world, player)) <= 3.0
    {
        player_open_loot(world, player, s);
    }
}

/// port: VehicleModuleStorage.TryOpen — the module's own `CanBeLooted` before the container's toasts.
#[crate::probe::hit]
fn open_storage(world: &mut World, player: Entity, module: Entity) {
    if let Some(&s) = super::engine::car::children(world, module, "StorageContainer").first()
        && loot::modules_allow_loot(world, s, player)
    {
        player_open_loot(world, player, s);
    }
}
