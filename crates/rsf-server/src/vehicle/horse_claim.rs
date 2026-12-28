//! Buying a horse: `ridablehorse.setforsale` (a stable's `HorseSpawner` calls the same) and
//! `RidableHorse.SERVER_Claim`, paid with a saddle.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;
use rsf_physics::{QueryFilter, Volume};

use super::mount;
use crate::base::flags::{self, RESERVED2, RESERVED9, RESERVED10, RESERVED12};
use crate::deployable::ctx;
use crate::emit::live::getters::horse_is_for_sale;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex};
use crate::vector::RpcRead;

/// `StringPool.Get("SERVER_Claim")` (RidableHorse.OnRpcMessage).
pub const SERVER_CLAIM: u32 = 2_663_053_610;
/// `CanPlayerSeeSaddlePoint`'s mask.
const SADDLE_VIEW: i32 = 2_162_688;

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
    attempt_mount(world, player, horse)?;
    Ok(true)
}

/// `GetPurchaseToken` that `ItemIsSaddle`: its uid and `GetSaddleItemSeatCount`.
fn saddle_token(world: &World, player: Entity, itemid: i32) -> Option<(u64, i32)> {
    let item = crate::entity::player_inv_find::find_item_by_item_id(world, player, itemid)?;
    let seats = world.resource::<crate::truth::ItemDefinitions>().get(item.itemid)?.animal_equipment?.saddle_seats;
    (seats > 0).then_some((item.uid, seats))
}

/// port: RidableHorse.AttemptMount with `doMountChecks` false (the claim's).
/// TODO(exact): IsHorseClipping (`clippingMountCheckCollider` is not dumped) and
/// `BasePlayer.IsRestrained`.
#[crate::probe::hit]
fn attempt_mount(world: &mut World, player: Entity, horse: Entity) -> Result<(), RpcError> {
    if horse_is_for_sale(world, horse)
        || !super::base_vehicle::owner::mount_eligable(world, horse, player)
        || flags::has(world, horse, RESERVED12)
        || crate::entity::state_port::weight(world, player) >= 10.0
        || !can_player_see_saddle_point(world, player, horse)
    {
        tracing::debug!(target: "rsf_server::validate", "SERVER_Claim: AttemptMount refused");
        return Ok(());
    }
    match super::engine::horse::saddle(world, horse).flatten() {
        Some(seat) => mount::attempt_mount_with(world, player, seat, false),
        None => Ok(()),
    }
}

/// port: RidableHorse.CanPlayerSeeSaddlePoint
#[crate::probe::hit]
fn can_player_see_saddle_point(world: &World, player: Entity, horse: Entity) -> bool {
    let eyes = crate::entity::bounds::eyes_position(world, player);
    let anchor = super::mount_anchor::anchor_position(world, horse);
    let blocked = |up: f32| {
        let end = rsf_physics::v3(anchor.x, anchor.y + up, anchor.z);
        crate::physics::game_overloads_port::check_capsule_realm(world, eyes, end, 0.25, SADDLE_VIEW)
    };
    !blocked(0.0) && !blocked(0.5)
}
