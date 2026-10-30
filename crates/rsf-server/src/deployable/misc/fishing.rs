//! `BaseFishingRod` casts and cancels up to the bobber: a cast without a lure fails, a cancel
//! resets the line. Casting with a lure (`EvaluateFishingPosition`, the bobber, fish lookup and
//! the catch loop) is not ported: no catch ever starts, so the rod is never `Caught`.

use bevy_ecs::prelude::*;

use super::tools::owner_item;
use crate::base::flags::{BUSY, RESERVED1};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;

/// `BaseFishingRod.FailReason`.
const USER_REQUESTED: i32 = 0;
const NO_LURE: i32 = 8;

fn reset_line(world: &mut World, rod: Entity, reason: i32) {
    ctx::rpc_group(world, rod, "Client_ResetLine", Args::new().i32(reason));
}

/// port: BaseFishingRod.Server_RequestCast — up to the lure: none in the rod's slot is
/// `FailedCast(NoLure)`. `InputValidation` drops a non-finite point.
pub fn request_cast(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let p = rpc.read().vector3().or_kick(rpc)?;
    if ![p.x, p.y, p.z].iter().all(|v| v.is_finite()) {
        rpc.reject("InputValidation");
        return Ok(());
    }
    let lure = owner_item(world, rpc.target).and_then(|i| i.contents.as_deref()).is_some_and(|c| !c.items.is_empty());
    if !lure {
        reset_line(world, rpc.target, NO_LURE);
        return Ok(());
    }
    rpc.reject("cast with a lure: not ported");
    Ok(())
}

/// port: BaseFishingRod.Server_Cancel(RPCMessage) → Server_Cancel(UserRequested) — the rod
/// loses `ConditionLossOnFail`, `Busy` and `Reserved1` clear, `Client_ResetLine` to the group.
pub fn cancel(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let rod = rpc.target;
    if let Some((on_fail, _)) = ctx::prefab(world, rod).and_then(|p| p.fields.fishing_condition_loss) {
        crate::entity::held::owner_item_lose_condition(world, rod, on_fail);
    }
    let changed = ctx::set_local(world, rod, BUSY, false) | ctx::set_local(world, rod, RESERVED1, false);
    if changed {
        ctx::update(world, rod);
    }
    reset_line(world, rod, USER_REQUESTED);
    Ok(())
}
