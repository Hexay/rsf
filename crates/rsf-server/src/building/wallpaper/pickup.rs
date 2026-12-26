//! `BuildingBlock.RPC_PickupWallpaperStart`: paper taken off with a hammer, its price given back.

use bevy_ecs::prelude::*;

use super::{has, has_side, remove, sight};
use crate::building::BuildingDefs;
use crate::deployable::Handler;
use crate::deployable::ctx::{ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::gather::give::{GiveReason, give_item};

pub fn handler(key: &str) -> Option<Handler> {
    (key == "BuildingBlock.RPC_PickupWallpaperStart").then_some(pickup_start as Handler)
}

/// port: BuildingBlock.ShouldDisplayPickupOption — either side's paper in sight is enough.
#[crate::probe::hit]
fn should_display(world: &World, block: Entity, player: Entity) -> bool {
    has(world, block)
        && crate::base::pickup::holding(world, player, "Hammer")
        && crate::privilege::lookup::can_build(world, player)
        && (0..2).any(|side| has_side(world, block, side) && sight::can_see_socket(world, block, player, side))
}

/// port: BuildingBlock.RPC_PickupWallpaperStart — true picks side 0. Gotcha: the side picked need not be the
/// one in sight.
#[crate::probe::hit]
fn pickup_start(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (player, block) = (rpc.player, rpc.target);
    if !crate::loot::pickup::can_interact(world, player) || !should_display(world, block, player) {
        rpc.reject("CanInteract or ShouldDisplayPickupOption");
        return Ok(());
    }
    let side = usize::from(!rpc.read().bool().or_kick(rpc)?);
    if !has_side(world, block, side) {
        return Ok(());
    }
    let Some(price) = world.resource::<BuildingDefs>().wallpaper.price.clone() else { return Ok(()) };
    if let Some(item) = crate::item_create::create(world, price.itemid, crate::math::cast::f32_i32(price.amount)) {
        give_item(world, player, item, GiveReason::PickedUp);
    }
    remove(world, block, side);
    Ok(())
}
