//! Card tables, arcade machines and Frankenstein tables: what their RPCs do for a player who is
//! not seated at them (most of what a bot sends). Card game rounds (`CardGameController`), arcade
//! network triggers and Frankenstein pets are not simulated.

use bevy_ecs::prelude::*;

use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::vehicle::Mounted;

/// port: BaseVehicle.PlayerIsMounted — the player's mounted vehicle is this one.
#[crate::probe::hit]
fn player_is_mounted(world: &World, target: Entity, player: Entity) -> bool {
    world.get::<Mounted>(player).is_some_and(|m| m.root == target)
}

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

/// `BaseArcadeMachine.scores` (best first, at most 5): (userid, score).
#[derive(Component, Debug, Clone, Default)]
pub struct ArcadeScores(pub Vec<(u64, i32)>);

/// port: BaseArcadeMachine.RequestAddScore → AddScore
#[crate::probe::hit]
pub fn arcade_add_score(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !player_is_mounted(world, rpc.target, rpc.player) {
        return Ok(());
    }
    let score = rpc.read().i32().or_kick(rpc)?;
    let mut s = world.get::<ArcadeScores>(rpc.target).cloned().unwrap_or_default();
    if s.0.len() >= 5 && s.0.last().is_some_and(|l| score <= l.1) {
        return Ok(());
    }
    s.0.push((ctx::userid(world, rpc.player), score));
    // List.Sort is unstable; equal scores' order is unspecified in vanilla too.
    s.0.sort_by_key(|a| std::cmp::Reverse(a.1));
    s.0.truncate(5);
    world.entity_mut(rpc.target).insert(s);
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: BaseArcadeMachine.BroadcastEntityMessage
/// — the driver's message relayed to every player in the machine's network trigger. The trigger
/// is not modelled: it goes to the driver alone.
/// port: BaseArcadeMachine.DestroyMessageFromHost
/// port: BaseArcadeMachine.GetSnapshotFromClient
#[crate::probe::hit]
pub fn arcade_relay(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !player_is_mounted(world, rpc.target, rpc.player) {
        return Ok(());
    }
    let method = rpc.key.rsplit('.').next().unwrap_or("");
    let (reply, args) = match method {
        "BroadcastEntityMessage" => {
            let mut r = rpc.read();
            let id = r.u32().or_kick(rpc)?;
            let text = r.game_string(256).or_kick(rpc)?;
            ("GetEntityMessage", ctx::Args::new().u32(id).string(&text))
        }
        "DestroyMessageFromHost" => ("DestroyEntity", ctx::Args::new().u32(rpc.read().u32().or_kick(rpc)?)),
        _ => ("GetSnapshotFromServer", ctx::Args(rpc.args.to_vec())),
    };
    ctx::rpc_player(world, rpc.target, rpc.player, reply, args);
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
