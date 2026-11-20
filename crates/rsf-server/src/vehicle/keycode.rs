//! The car code lock's keycode RPCs (`ModularCarCodeLock.TryOpenWithCode`). Car code locks are
//! not modelled (TODO a saved car's lock): with none, `CodeEntryBlocked` refuses every code, so
//! each call reads its code and answers CodeEntryFailed to the car's network group.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use crate::deployable::ctx::{Args, rpc_group};
use crate::entity::rpc_server::RpcError;
use crate::rpc_surface::dispatch::{conditions, decl_for};

const RPCS: [&str; 3] = [
    "ModularCar.RPC_OpenFuelWithKeycode",
    "ModularCar.RPC_TryMountWithKeycode",
    "VehicleModuleStorage.RPC_TryOpenWithKeycode",
];

/// port: ModularCar.RPC_OpenFuelWithKeycode,
/// VehicleModuleStorage.RPC_TryOpenWithKeycode (`IsOnACar` first; the failure goes out on the car).
/// port: ModularCar.RPC_TryMountWithKeycode
#[crate::probe::hit]
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = decl_for(world, target, msg.name_id).filter(|d| RPCS.contains(&d.key)) else {
        return Ok(false);
    };
    if !conditions(world, player, target, decl, msg)? {
        return Ok(true);
    }
    let car = if decl.class == "VehicleModuleStorage" {
        let parent = crate::children::parent_of(world, target);
        match parent.filter(|&p| super::prefab(world, p).is_some_and(|i| i.is("ModularCar"))) {
            Some(car) => car,
            None => return Ok(true),
        }
    } else {
        target
    };
    NetReader::new(&msg.args).game_string(256)?;
    rpc_group(world, car, "CodeEntryFailed", Args::new());
    Ok(true)
}
