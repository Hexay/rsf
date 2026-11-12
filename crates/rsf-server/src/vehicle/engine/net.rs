//! What the vehicle models send and read on the wire: group RPCs, the rider's `serverInput`.

use bevy_ecs::prelude::*;

use crate::entity::player::Player;
use crate::truth::StringPool;

/// `ClientRPC(RpcTarget.NetworkGroup(name), args…)` from `e`.
pub fn group_rpc(world: &mut World, e: Entity, name: &str, args: Vec<u8>) {
    let id = world.resource::<StringPool>().get(name);
    crate::entity::rpc::rpc_to_group(world, e, id, args);
}

/// A DPV's `CL_SetFuel(ushort amount, byte ticks)`.
pub fn set_fuel(world: &mut World, e: Entity, amount: u16, ticks: u8) {
    let mut args = amount.to_le_bytes().to_vec();
    args.push(ticks);
    group_rpc(world, e, "CL_SetFuel", args);
}

/// A player's `serverInput` as `PlayerServerInput` reads it.
pub fn input_of(world: &World, player: Entity) -> Option<rsf_vehicle::input::InputState> {
    let p = world.get::<Player>(player)?;
    Some(rsf_vehicle::input::InputState { buttons: p.buttons.0, previous: p.buttons.1, mouse_dx: p.mouse_delta.x, mouse_dy: p.mouse_delta.y })
}
