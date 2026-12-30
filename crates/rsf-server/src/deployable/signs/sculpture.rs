//! Sculptures (`BaseSculpture`): the lock, and what a sent sculpt is refused for. The block itself is `sculpture_data`'s.

use bevy_ecs::prelude::*;

use super::access::{self, can_interact};
use super::sculpture_data;
use crate::base::flags::LOCKED;
use crate::deployable::ctx::{self, Rpc};
use crate::entity::rpc_server::RpcError;

const MAX_MESSAGE: usize = 2_000_000;
/// The type byte, entity and name id before an RPC's arguments: `NetRead.Length` counts them.
const RPC_HEAD: usize = 13;

/// `CanUpdateSculpture`: never while locked unless unlocking; admins; else `CanBuild`.
/// port: BaseSculpture.CanUpdateSculpture
#[crate::probe::hit]
fn can_update_sculpture(world: &World, e: Entity, player: Entity, ignore_lock: bool) -> bool {
    if !ignore_lock && ctx::has(world, e, LOCKED) {
        return false;
    }
    access::is_admin(world, player) || access::can_build(world, player)
}

fn set_sculpture_lock(world: &mut World, rpc: &Rpc, lock: bool) {
    if !can_interact(world, rpc.player) || !can_update_sculpture(world, rpc.target, rpc.player, !lock) {
        rpc.reject("CanUpdateSculpture");
        return;
    }
    if ctx::set_local(world, rpc.target, LOCKED, lock) {
        let flags = ctx::flags(world, rpc.target);
        crate::guns::broadcast::send_flags(world, rpc.target, flags);
    }
}

/// port: BaseSculpture.SV_LockSculpture — `SendNetworkUpdate_Flags`.
#[crate::probe::hit]
pub fn lock_sculpture(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    set_sculpture_lock(world, rpc, true);
    Ok(())
}

/// port: BaseSculpture.SV_UnlockSculpture
#[crate::probe::hit]
pub fn unlock_sculpture(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    set_sculpture_lock(world, rpc, false);
    Ok(())
}

/// port: BaseSculpture.SV_SendSculptureUpdate — a block vanilla's LZ4 or protobuf decoder throws on kicks.
#[crate::probe::hit]
pub fn send_sculpture_update(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if rpc.args.len() + RPC_HEAD > MAX_MESSAGE || !can_update_sculpture(world, rpc.target, rpc.player, false) {
        return Ok(());
    }
    let Some((size, rest)) = rpc.args.split_first_chunk::<4>() else { return Err(rpc.err()) };
    let size = u32::from_le_bytes(*size) as usize;
    if size == 0 {
        return Ok(());
    }
    let Some(block) = rest.get(..size) else { return Ok(()) };
    let sculpt = sculpture_data::load_from_storage(block).ok_or_else(|| rpc.err())?;
    if let Some(cells) = sculpt.data.filter(|c| !c.is_empty()) {
        sculpture_data::carve(world, rpc.target, cells);
    }
    Ok(())
}
