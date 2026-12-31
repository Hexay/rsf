//! Buying a horse: `ridablehorse.setforsale` (a stable's `HorseSpawner` calls the same) and
//! `RidableHorse.SERVER_Claim`, paid with a saddle.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;
use rsf_physics::{QueryFilter, Volume};

use super::base_vehicle::any_mounted;
use super::mount;
use crate::base::flags::{self, RESERVED2, RESERVED9, RESERVED10};
use crate::deployable::ctx;
use crate::emit::live::getters::horse_is_for_sale;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex};
use crate::gather::give::{GiveReason, create, give_item};
use crate::truth::ItemDefinitions;
use crate::vector::RpcRead;

/// `StringPool.Get("SERVER_Claim")` (RidableHorse.OnRpcMessage).
pub const SERVER_CLAIM: u32 = 2_663_053_610;
/// `StringPool.Get("SERVER_RequestSaddleSwap")`.
pub const SERVER_REQUEST_SADDLE_SWAP: u32 = 294_213_070;

/// port: RidableHorse.SetForSale(Arg) — every horse on the 5 m line from the caller's eyes.
#[crate::probe::hit]
pub fn set_for_sale_command(world: &mut World, player: Entity) {
    let eyes = crate::entity::bounds::eyes_position(world, player);
    let end = eyes + crate::entity::player_eyes::head_forward(world, player) * 5.0;
    let line = Volume::Capsule { a: eyes, b: end, radius: 0.0 };
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return };
    let ids = phys.world.overlap_owners_ordered(&line, &QueryFilter::mask(-1));
    let index = &world.resource::<NetIndex>().0;
    let found: Vec<Entity> = ids.into_iter().filter_map(|id| index.get(&NetId(id)).copied()).collect();
    for horse in found {
        if ctx::is(world, horse, "RidableHorse") {
            set_for_sale(world, horse);
        }
    }
}

/// port: RidableHorse.SetForSale()
#[crate::probe::hit]
pub fn set_for_sale(world: &mut World, horse: Entity) {
    flags::set_local(world, horse, RESERVED2, true);
    let before = flags::get(world, horse);
    set_seat_count(world, horse, 0);
    if before == flags::get(world, horse) {
        ctx::update(world, horse);
    }
}

/// port: RidableHorse.SetSeatCount
#[crate::probe::hit]
fn set_seat_count(world: &mut World, horse: Entity, count: i32) {
    let old = flags::get(world, horse);
    flags::set_local(world, horse, RESERVED9, count == 1);
    flags::set_local(world, horse, RESERVED10, count == 2);
    let set = flags::get(world, horse);
    mount::vehicle_update_mount_flags(world, horse);
    if set == flags::get(world, horse) && old != set {
        ctx::update(world, horse);
    }
}

/// port: RidableHorse.SERVER_Claim (guard IsVisible(3)) — a saddle in the inventory buys a horse
/// that is for sale: its seats, one saddle used, and the buyer mounted. `false`: no horse.
#[crate::probe::hit]
pub fn server_claim(world: &mut World, player: Entity, horse: Entity, rpc: RpcRead) -> Result<bool, RpcError> {
    if !ctx::is(world, horse, "RidableHorse") {
        return Ok(false);
    }
    if !crate::rpc_surface::guards::test(world, player, horse, SERVER_CLAIM, crate::rpc_surface::Guard::IsVisible(3.0)) {
        return Ok(true);
    }
    if !horse_is_for_sale(world, horse) {
        tracing::debug!(target: "rsf_server::validate", "SERVER_Claim: not for sale");
        return Ok(true);
    }
    let token = NetReader::new(&rpc.0).i32().map_err(|_| RpcError::InHandler("SERVER_Claim"))?;
    let Some((uid, seats)) = saddle_token(world, player, token) else {
        tracing::debug!(target: "rsf_server::validate", "SERVER_Claim: no saddle {token}");
        return Ok(true);
    };
    flags::set(world, horse, RESERVED2, false);
    set_seat_count(world, horse, seats);
    crate::building::pay::use_item(world, player, uid);
    super::horse_mount::attempt_mount(world, player, horse, false)?;
    Ok(true)
}

/// port: RidableHorse.SERVER_RequestSaddleSwap (guard IsVisible(3)) — a saddle in the inventory goes on
/// a claimed horse nobody rides, and the player gets the one it wore. `false`: no horse.
#[crate::probe::hit]
pub fn server_request_saddle_swap(world: &mut World, player: Entity, horse: Entity, rpc: RpcRead) -> Result<bool, RpcError> {
    if !ctx::is(world, horse, "RidableHorse") {
        return Ok(false);
    }
    let guard = crate::rpc_surface::Guard::IsVisible(3.0);
    if !crate::rpc_surface::guards::test(world, player, horse, SERVER_REQUEST_SADDLE_SWAP, guard) {
        return Ok(true);
    }
    let single = flags::has(world, horse, RESERVED9);
    if horse_is_for_sale(world, horse) || !(single || flags::has(world, horse, RESERVED10)) || any_mounted(world, horse) {
        tracing::debug!(target: "rsf_server::validate", "SERVER_RequestSaddleSwap: for sale, bare or ridden");
        return Ok(true);
    }
    let token = NetReader::new(&rpc.0).i32().map_err(|_| RpcError::InHandler("SERVER_RequestSaddleSwap"))?;
    let Some((uid, seats)) = saddle_token(world, player, token) else {
        tracing::debug!(target: "rsf_server::validate", "SERVER_RequestSaddleSwap: no saddle {token}");
        return Ok(true);
    };
    let worn = ctx::prefab(world, horse).and_then(|p| p.fields.base.purchase_tokens.get(usize::from(!single)).cloned());
    set_seat_count(world, horse, seats);
    crate::building::pay::use_item(world, player, uid);
    let worn = worn.and_then(|name| world.resource::<ItemDefinitions>().by_name(&name).map(|d| d.itemid));
    if let Some(saddle) = worn.and_then(|id| create(world, id, 1)) {
        give_item(world, player, saddle, GiveReason::Generic);
    }
    crate::entity::network::send_network_update_immediate(world, horse);
    Ok(true)
}

/// `GetPurchaseToken` that `ItemIsSaddle`: its uid and `GetSaddleItemSeatCount`.
fn saddle_token(world: &World, player: Entity, itemid: i32) -> Option<(u64, i32)> {
    let item = crate::entity::player_inv_find::find_item_by_item_id(world, player, itemid)?;
    let seats = world.resource::<ItemDefinitions>().get(item.itemid)?.animal_equipment.as_ref()?.saddle_seats;
    (seats > 0).then_some((item.uid, seats))
}
