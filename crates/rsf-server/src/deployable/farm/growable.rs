//! `GrowableEntity` harvesting and `PlanterBox` water. Growables never leave the seed stage
//! (`building::growable`: no growth model), and a seed's stage has no resources, so `CanPick`,
//! `CanClone` and a Dying state never hold: every harvest call ends at its first check.

use bevy_ecs::prelude::*;

use crate::deployable::ctx::{self, Args, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;

/// port: GrowableEntity.RPC_PickFruit / RPC_EatFruit / RPC_PickFruitAll / RPC_TakeClone /
/// RPC_TakeCloneAll — `CanPick` / `CanClone` need `currentStage.resources > 0`, which a seed's
/// stage never has; the `*All` variants run the same check on each sibling in the planter.
#[crate::probe::hit]
pub fn harvest(_world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    rpc.reject("no stage resources (growth not modelled)");
    Ok(())
}

/// port: GrowableEntity.RPC_RemoveDying / RPC_RemoveDyingAll — only a Dying plant gives its
/// `removeDyingItem`; ours never die.
#[crate::probe::hit]
pub fn remove_dying(_world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    rpc.reject("not dying (growth not modelled)");
    Ok(())
}

/// `PlanterBox.soilSaturation`: the saved value (`resource.stage`), else 0. Nothing waters or
/// drains a planter yet (splashes, rain, consumption).
fn soil_saturation(world: &World, e: Entity) -> i32 {
    world
        .get::<Restored>(e)
        .and_then(|r| r.0.resource.as_deref())
        .map_or(0, |r| r.stage)
}

/// port: PlanterBox.RPC_RequestSaturationUpdate — `RPC_ReceiveSaturationUpdate(soilSaturation)`
/// to the asker.
#[crate::probe::hit]
pub fn request_saturation(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let s = soil_saturation(world, rpc.target);
    ctx::rpc_player(world, rpc.target, rpc.player, "RPC_ReceiveSaturationUpdate", Args::new().i32(s));
    Ok(())
}
