//! Arcade machines, card tables, darts boards, spinner wheels, Rustige eggs, Frankenstein tables.
//! Pool tables are not ported: their RPCs need the ball physics, the table spline and its
//! spawned mountable.

pub mod card_controller_port;
pub mod card_data_port;
pub mod card_deck_port;
pub mod card_table_port;
pub mod card_texas_port;
mod darts;
pub mod darts_port;
pub mod pool_data_port;
pub mod pool_game_port;
pub mod pool_game_state_port;
pub mod pool_layout_port;
pub mod pool_physics_port;
pub mod pool_rules_port;
pub mod pool_shot_port;
pub mod pool_table_port;
pub mod pool_table_rpc_port;
pub mod pool_tick_port;
mod spinner;
pub mod spinner_port;
mod tables;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::Handler;
use crate::entity::save::SaveInfo;

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "SpinnerWheel.RPC_Spin" => spinner::rpc_spin,
        "SpinnerWheel.RPC_AnyoneSpin" => spinner::rpc_anyone_spin,
        "RustigeEgg.RPC_Spin" => spinner::egg_spin,
        "RustigeEgg.RPC_Open" => spinner::egg_open,
        "DartsGameBoard.RPC_StartSinglePlayerGame" => darts::start_single,
        "DartsGameBoard.RPC_StartMultiplayerGame" => darts::start_multi,
        "DartsGameBoard.RPC_EndGame" => darts::end_game_rpc,
        "DartsGameBoard.RPC_ReceiveDartThrow" => darts::receive_throw,
        "DartsGameBoard.RPC_ReceiveDartHit" => darts::receive_hit,
        "DartsGameBoard.RPC_UpdateThrowTimer" => darts::update_throw_timer,
        "BaseCardGameEntity.RPC_Play" => tables::card_play,
        "BaseCardGameEntity.RPC_OpenLoot" => tables::card_open_loot,
        "BaseCardGameEntity.RPC_LeaveTable" => tables::card_leave_table,
        "BaseCardGameEntity.RPC_PlayerInput" => tables::card_player_input,
        "BaseCardGameEntity.RPC_Editor_SpawnTestPlayer" => tables::editor_only,
        "BaseCardGameEntity.RPC_Editor_MakeRandomMove" => tables::editor_only,
        "BaseArcadeMachine.RequestAddScore" => tables::arcade_add_score,
        "BaseArcadeMachine.BroadcastEntityMessage" => tables::arcade_relay,
        "BaseArcadeMachine.DestroyMessageFromHost" => tables::arcade_relay,
        "BaseArcadeMachine.GetSnapshotFromClient" => tables::arcade_relay,
        "FrankensteinTable.CreateFrankenstein" => tables::frank_create,
        "FrankensteinTable.RequestWakeFrankenstein" => tables::frank_wake,
        "FrankensteinTable.RequestSleepFrankenstein" => tables::frank_sleep,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// `SpinnerWheel.Update` while it turns (every frame)
    SpinTick,
    /// `RustigeEgg.CloseEgg`
    CloseEgg,
}

fn timer(t: Timer) -> super::Timer {
    super::Timer::Games(t)
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::SpinTick => spinner::spin_tick(world, e),
        Timer::CloseEgg => spinner::close_egg(world, e),
    }
}

pub fn server_init(_world: &mut World, _e: Entity) {}

pub fn save(_world: &World, _e: Entity, _info: SaveInfo, _msg: &mut ProtoEntity) {}
