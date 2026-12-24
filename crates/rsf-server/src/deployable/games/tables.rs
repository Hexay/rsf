//! Card tables and Frankenstein tables: what their RPCs do for a player who is not seated at them
//! (most of what a bot sends). Card game rounds (`CardGameController`) and Frankenstein pets are
//! not simulated.

use bevy_ecs::prelude::*;

use crate::deployable::ctx::{ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::vehicle::base_vehicle::player_is_mounted;

/// port: BaseCardGameEntity.RPC_Play — a seated player joins the table's game.
#[crate::probe::hit]
pub fn card_play(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if player_is_mounted(world, rpc.target, rpc.player) {
        rpc.reject("CardGameController.JoinTable not simulated");
    }
    Ok(())
}

/// port: BaseCardGameEntity.RPC_OpenLoot — a seated player's own card storage.
#[crate::probe::hit]
pub fn card_open_loot(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if player_is_mounted(world, rpc.target, rpc.player) {
        rpc.reject("card player storage not simulated");
    }
    Ok(())
}

/// port: BaseCardGameEntity.RPC_LeaveTable — no player is ever at a table in ours.
#[crate::probe::hit]
pub fn card_leave_table(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}

/// port: BaseCardGameEntity.RPC_PlayerInput — the controller (always there) reads the input; no
/// round runs, so it is ignored.
#[crate::probe::hit]
pub fn card_player_input(_world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    r.i32().or_kick(rpc)?;
    r.i32().or_kick(rpc)?;
    Ok(())
}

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
