//! Frankenstein tables (pets are not simulated) and the card tables' editor commands.

use bevy_ecs::prelude::*;

use crate::deployable::ctx::Rpc;
use crate::entity::rpc_server::RpcError;

/// port: BaseCardGameEntity.RPC_Editor_SpawnTestPlayer — editor only.
/// port: BaseCardGameEntity.RPC_Editor_MakeRandomMove
#[crate::probe::hit]
pub fn editor_only(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}

/// port: FrankensteinTable.CreateFrankenstein — empty on the server.
#[crate::probe::hit]
pub fn frank_create(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}

/// port: FrankensteinTable.RequestWakeFrankenstein → WakeFrankenstein — `CanStartCreating` needs a
/// head, torso and legs in the table; with them vanilla spawns a pet (not simulated).
#[crate::probe::hit]
pub fn frank_wake(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let parts = world.get::<crate::loot::LootInventory>(rpc.target).map_or(0, |i| i.0.items.len());
    if parts >= 3 {
        rpc.reject("Frankenstein pets not simulated");
    }
    Ok(())
}

/// port: FrankensteinTable.RequestSleepFrankenstein — needs the player's Frankenstein pet, which
/// never exists in ours.
#[crate::probe::hit]
pub fn frank_sleep(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}
