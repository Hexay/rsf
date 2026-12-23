//! The RPCs on a car's code lock (`modular_car::lock`): a keycode at its fuel, doors or storage, the lift's add,
//! remove and new code, and a broken cockpit's destroy; and a storage module's plain open.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};
use rsf_physics::QueryFilter;

use super::modular_car::lock;
use crate::deployable::ctx::{Args, rpc_group};
use crate::entity::player::Player;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex};
use crate::rpc_surface::dispatch::{conditions, decl_for};

const RPCS: [&str; 8] = [
    "VehicleModuleStorage.RPC_Open",
    "ModularCar.RPC_OpenFuelWithKeycode",
    "ModularCar.RPC_TryMountWithKeycode",
    "VehicleModuleStorage.RPC_TryOpenWithKeycode",
    "VehicleModuleSeating.RPC_DestroyLock",
    "ModularCarGarage.RPC_RequestAddLock",
    "ModularCarGarage.RPC_RequestRemoveLock",
    "ModularCarGarage.RPC_RequestNewCode",
];

const ADD_REMOVE_EFFECT: &str = "assets/prefabs/deployable/modular car lift/effects/modular-car-lift-addremovelock.prefab";
const CHANGE_CODE_EFFECT: &str = "assets/prefabs/deployable/modular car lift/effects/modular-car-lift-changelockcode.prefab";
/// `lockResourceCost` of both lift prefabs.
const LOCK_COST: (&str, i32) = ("metal.fragments", 75);

/// `Effect.server.Run(path, lift, 0, zero, zero)`.
fn effect(world: &mut World, lift: Entity, path: &str) {
    crate::combat::effects::run_on(world, path, lift, 0, rsf_physics::Vec3::ZERO, rsf_physics::Vec3::ZERO, 0, 0);
}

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
    match &*decl.class {
        "ModularCarGarage" => on_lift(world, player, target, decl.method, msg)?,
        _ if decl.method == "RPC_Open" => super::loot::open_module_storage(world, player, target),
        "VehicleModuleSeating" => {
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
        "ModularCar.RPC_OpenFuelWithKeycode" => super::loot::open_fuel(world, player, car),
        "ModularCar.RPC_TryMountWithKeycode" => super::mount::wants_mount(world, player, car)?,
        _ => super::loot::open_module_storage(world, player, target),
    }
    Ok(())
}

/// `carOccupant`: the car in the lift's `OccupantZone`. TODO(exact): the trigger keeps the first to enter and
/// `lockedOccupant` outlives it; the lift's state machine (`rsf_io::garage`) is not wired.
fn occupant(world: &World, lift: Entity) -> Option<Entity> {
    let (volume, mask) = crate::entity::trigger_frame::prefab_trigger(world, lift, "VehicleLiftOccupantTrigger")?;
    let index = world.resource::<NetIndex>();
    let owners = world.resource::<crate::physics::Physics>().world.overlap_owners(&volume, &QueryFilter::mask(mask));
    owners
        .into_iter()
        .filter(|&o| index.0.get(&NetId(o)).is_some_and(|&e| super::prefab(world, e).is_some_and(|i| i.is("ModularCar"))))
        .min()
        .and_then(|o| index.0.get(&NetId(o)).copied())
}

/// port: ModularCarGarage.RPC_RequestAddLock
/// port: ModularCarGarage.RPC_RequestRemoveLock
/// port: ModularCarGarage.RPC_RequestNewCode
#[crate::probe::hit]
fn on_lift(world: &mut World, player: Entity, lift: Entity, method: &str, msg: &RpcMessage) -> Result<(), RpcError> {
    let Some(car) = occupant(world, lift) else { return Ok(()) };
    if lock::has_a_lock(world, car) == (method == "RPC_RequestAddLock") {
        return Ok(());
    }
    if method == "RPC_RequestRemoveLock" {
        lock::remove_lock(world, car);
        effect(world, lift, ADD_REMOVE_EFFECT);
        return Ok(());
    }
    let code = NetReader::new(&msg.args).game_string(256)?;
    let Some(userid) = world.get::<Player>(player).map(|p| p.userid) else { return Ok(()) };
    if method == "RPC_RequestNewCode" {
        if lock::try_set_new_code(world, car, &code, userid) {
            effect(world, lift, CHANGE_CODE_EFFECT);
        }
        return Ok(());
    }
    let Some(item) = world.resource::<crate::truth::ItemDefinitions>().by_name(LOCK_COST.0).map(|d| d.itemid) else { return Ok(()) };
    if crate::building::pay::get_amount(world, player, item) >= LOCK_COST.1 && lock::try_add_a_lock(world, car, &code, userid) {
        crate::building::pay::take(world, player, item, LOCK_COST.1);
        effect(world, lift, ADD_REMOVE_EFFECT);
    }
    Ok(())
}
