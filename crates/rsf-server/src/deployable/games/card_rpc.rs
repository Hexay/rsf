//! What reaches a card table from outside its rules: the players' commands, timers, the seats and the seat storages.

use bevy_ecs::prelude::*;

use super::Timer;
use super::card_host::{CardTable, link, with};
use super::card_payout_port::to_player;
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::vehicle::base_vehicle::player_is_mounted;
use crate::vehicle::mount::Mounted;

fn table_of(world: &World, child: Entity) -> Option<Entity> {
    crate::children::parent_of(world, child).filter(|&t| world.get::<CardTable>(t).is_some())
}

/// port: BaseCardGameEntity.GetMountPointIndex
#[crate::probe::hit]
fn get_mount_point_index(world: &World, table: Entity, player: Entity) -> Option<usize> {
    let seat = world.get::<Mounted>(player)?.seat;
    world.get::<CardTable>(table)?.seats.iter().position(|&s| s == seat)
}

fn refuse_blackjack(world: &World, rpc: &Rpc) {
    if ctx::is(world, rpc.target, "BlackjackMachine") {
        rpc.reject("BlackjackController not simulated");
    }
}

/// port: BaseCardGameEntity.RPC_Play — a seated player joins the table's game.
#[crate::probe::hit]
pub fn card_play(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if player_is_mounted(world, rpc.target, rpc.player) {
        refuse_blackjack(world, rpc);
        link(world, rpc.target);
        let (user, seat) = (ctx::userid(world, rpc.player), get_mount_point_index(world, rpc.target, rpc.player));
        if let Some(seat) = seat {
            with(world, rpc.target, |t| t.join_table(user, seat));
        }
    }
    Ok(())
}

/// port: BaseCardGameEntity.RPC_OpenLoot — a seated player's own card storage.
#[crate::probe::hit]
pub fn card_open_loot(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if player_is_mounted(world, rpc.target, rpc.player) {
        link(world, rpc.target);
        if let Some(s) = player_storage(world, rpc.target, rpc.player) {
            crate::loot::panel::player_open_loot(world, rpc.player, s);
        }
    }
    Ok(())
}

fn player_storage(world: &World, table: Entity, player: Entity) -> Option<Entity> {
    let i = get_mount_point_index(world, table, player)?;
    world.get::<CardTable>(table)?.storages.get(i).copied()
}

/// port: BaseCardGameEntity.RPC_LeaveTable
#[crate::probe::hit]
pub fn card_leave_table(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let user = ctx::userid(world, rpc.player);
    with(world, rpc.target, |t| t.leave_table(user));
    Ok(())
}

/// port: BaseCardGameEntity.RPC_PlayerInput
/// port: Facepunch.CardGames.CardGameController.ReceivedInputFromPlayer(BasePlayer,System.Int32,System.Boolean,System.Int32)
/// TODO(exact): `ResetInputIdleTime`.
#[crate::probe::hit]
pub fn card_player_input(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let input = r.i32().or_kick(rpc)?;
    let value = r.i32().or_kick(rpc)?;
    refuse_blackjack(world, rpc);
    let user = ctx::userid(world, rpc.player);
    with(world, rpc.target, |t| {
        if let Some(seat) = t.c.game.base.try_get_card_player_data_for(user) {
            t.received_input(seat, input, true, value, true);
        }
    });
    Ok(())
}

/// port: BaseCardGameEntity.PrePlayerDismount — the seat's chips back to the player.
#[crate::probe::hit]
pub fn pre_player_dismount(world: &mut World, seat: Entity, player: Entity) {
    let Some(t) = table_of(world, seat) else { return };
    if let Some(s) = player_storage(world, t, player)
        && to_player(world, s, player)
    {
        player_storage_changed(world, s);
    }
}

/// port: BaseCardGameEntity.PlayerDismounted
#[crate::probe::hit]
pub fn player_dismounted(world: &mut World, seat: Entity, player: Entity) {
    let Some(t) = table_of(world, seat) else { return };
    let user = ctx::userid(world, player);
    with(world, t, |t| t.leave_table(user));
}

/// port: CardGamePlayerStorage.OnInventoryDirty
/// port: BaseCardGameEntity.PlayerStorageChanged
/// port: Facepunch.CardGames.CardGameController.PlayerStorageChanged
#[crate::probe::hit]
pub fn player_storage_changed(world: &mut World, storage: Entity) {
    let Some(t) = table_of(world, storage) else { return };
    with(world, t, |t| {
        if !t.c.game.base.has_game_in_progress() {
            t.try_start_new_round();
        }
    });
}

pub fn run_timer(world: &mut World, e: Entity, timer: Timer) {
    with(world, e, |t| match timer {
        Timer::CardTurn(seat) => t.on_turn_timeout(usize::from(seat)),
        Timer::CardEndRound => t.end_round(),
        Timer::CardNewRound => {
            t.try_start_new_round();
        }
        Timer::CardNextCycle => t.start_next_cycle(),
        _ => {}
    });
}
