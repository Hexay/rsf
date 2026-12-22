//! `BaseFishingRod`: a cast without a lure fails at once, a cancel resets the line.
//! TODO(exact): a cast with a lure (`EvaluateFishingPosition`, the bobber, `CatchProcess`).

use bevy_ecs::prelude::*;

use crate::deployable::ctx::{Args, rpc_group};
use crate::entity::held::owner_item_lose_condition;
use crate::entity::held_port::get_item;
use crate::entity::rpc_server::RpcError;

/// `FailReason`.
const USER_REQUESTED: i32 = 0;
const NO_LURE: i32 = 8;
/// fishing_rod.entity's `ConditionLossOnFail`.
const CONDITION_LOSS_ON_FAIL: f32 = 2.0;

/// port: BaseFishingRod.Server_RequestCast — up to the lure check.
#[crate::probe::hit]
pub fn request_cast(world: &mut World, _: Entity, rod: Entity, _: &[u8]) -> Result<(), RpcError> {
    if has_lure(world, rod) {
        tracing::warn!(target: "rsf_server::validate", "Server_RequestCast: casting with a lure is not ported");
    } else {
        failed_cast(world, rod, NO_LURE);
    }
    Ok(())
}

/// port: BaseFishingRod.GetCurrentLure
#[crate::probe::hit]
fn has_lure(world: &World, rod: Entity) -> bool {
    get_item(world, rod).and_then(|i| i.contents.as_ref()).is_some_and(|c| c.items.iter().any(|i| i.position == 0))
}

/// port: BaseFishingRod.FailedCast
#[crate::probe::hit]
fn failed_cast(world: &mut World, rod: Entity, reason: i32) {
    rpc_group(world, rod, "Client_ResetLine", Args::new().i32(reason));
}

/// port: BaseFishingRod.Server_Cancel(RPCMessage) — no line is ever out here, so only the wear and the reset remain.
#[crate::probe::hit]
pub fn cancel(world: &mut World, _: Entity, rod: Entity, _: &[u8]) -> Result<(), RpcError> {
    owner_item_lose_condition(world, rod, CONDITION_LOSS_ON_FAIL);
    rpc_group(world, rod, "Client_ResetLine", Args::new().i32(USER_REQUESTED));
    Ok(())
}
