//! Door closers (taking one off its door).

use bevy_ecs::prelude::*;

use crate::deployable::ctx::{self, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::gather::give::{GiveReason, give_item};
use crate::truth::ItemDefinitions;

/// port: DoorCloser.RPC_Take — `CanInteract`, `CanBuild`, a door parent whose lock lets the
/// player: the closer's item given, `Kill()`.
#[crate::probe::hit]
pub fn door_closer_take(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (p, e) = (rpc.player, rpc.target);
    if !crate::loot::pickup::can_interact(world, p) || !crate::privilege::lookup::can_build(world, p) {
        return Ok(());
    }
    let Some(door) = crate::children::parent_of(world, e).filter(|&d| ctx::is(world, d, "Door")) else {
        return Ok(());
    };
    if !crate::base::lock::entity_lock_permission(world, door, p) {
        return Ok(());
    }
    let item = world
        .resource::<ItemDefinitions>()
        .by_name("door.closer")
        .map(|d| d.itemid)
        .and_then(|id| crate::item_create::create(world, id, 1));
    if let Some(item) = item {
        give_item(world, p, item, GiveReason::Generic);
    }
    crate::entity::kill::kill(world, e);
    Ok(())
}
