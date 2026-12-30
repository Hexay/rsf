//! Arcade machines, card tables, darts boards, spinner wheels, Rustige eggs, Frankenstein tables.
//! Pool tables: `pool`.

pub mod arcade;
mod card_bets_port;
mod card_chips;
mod card_blackjack_deal_port;
pub mod card_blackjack_input_port;
pub mod card_blackjack_port;
pub mod card_controller_port;
pub mod card_data_port;
pub mod card_deck_port;
pub mod card_hand_port;
pub mod card_host;
pub mod card_payout_port;
mod card_round_port;
pub mod card_rpc;
pub mod card_table_port;
pub mod card_texas_port;
mod darts;
pub mod darts_port;
mod darts_sync;
mod pool;
pub mod pool_data_port;
pub mod pool_game_port;
pub mod pool_game_state_port;
mod pool_host;
pub mod pool_layout_port;
pub mod pool_physics_port;
pub mod pool_rules_port;
pub mod pool_shot_port;
pub mod pool_params;
pub mod pool_spline_port;
pub mod pool_table_port;
pub mod pool_table_rpc_port;
pub mod pool_tick_port;
pub mod slot_machine;
mod slot_payout;
mod slot_vector;
mod card_vector;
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
        "SlotMachine.RPC_Spin" => slot_machine::rpc_spin,
        "SlotMachine.RPC_Deposit" => slot_machine::rpc_deposit,
        "SlotMachine.Server_RequestMultiplierChange" => slot_machine::request_multiplier_change,
        "RustigeEgg.RPC_Spin" => spinner::egg_spin,
        "RustigeEgg.RPC_Open" => spinner::egg_open,
        "DartsGameBoard.RPC_StartSinglePlayerGame" => darts::start_single,
        "DartsGameBoard.RPC_StartMultiplayerGame" => darts::start_multi,
        "DartsGameBoard.RPC_EndGame" => darts::end_game_rpc,
        "DartsGameBoard.RPC_ReceiveDartThrow" => darts::receive_throw,
        "DartsGameBoard.RPC_ReceiveDartHit" => darts::receive_hit,
        "DartsGameBoard.RPC_UpdateThrowTimer" => darts::update_throw_timer,
        "BaseCardGameEntity.RPC_Play" => card_rpc::card_play,
        "BaseCardGameEntity.RPC_OpenLoot" => card_rpc::card_open_loot,
        "BaseCardGameEntity.RPC_LeaveTable" => card_rpc::card_leave_table,
        "BaseCardGameEntity.RPC_PlayerInput" => card_rpc::card_player_input,
        "BaseCardGameEntity.RPC_Editor_SpawnTestPlayer" => tables::editor_only,
        "BaseCardGameEntity.RPC_Editor_MakeRandomMove" => tables::editor_only,
        "BaseArcadeMachine.RequestAddScore" => arcade::add_score,
        "BaseArcadeMachine.BroadcastEntityMessage" => arcade::broadcast_entity_message,
        "BaseArcadeMachine.DestroyMessageFromHost" => arcade::destroy_message_from_host,
        "BaseArcadeMachine.GetSnapshotFromClient" => arcade::get_snapshot_from_client,
        "FrankensteinTable.CreateFrankenstein" => tables::frank_create,
        "FrankensteinTable.RequestWakeFrankenstein" => tables::frank_wake,
        "FrankensteinTable.RequestSleepFrankenstein" => tables::frank_sleep,
        "Pooltable.RPC_StartSinglePlayerGame" => pool::start_single,
        "Pooltable.RPC_StartMultiplayerGame" => pool::start_multi,
        "Pooltable.RPC_JoinGame" => pool::join_game,
        "Pooltable.RPC_RequestMount" => pool::request_mount,
        "Pooltable.RPC_RequestShoot" => pool::request_shoot,
        "Pooltable.RPC_RequestResetGame" => pool::request_reset,
        "Pooltable.RPC_RequestCancelGame" => pool::request_cancel,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// `SpinnerWheel.Update` while it turns (every frame)
    SpinTick,
    /// `RustigeEgg.CloseEgg`
    CloseEgg,
    /// `Pooltable.UpdateIdleResettable`
    PoolIdle,
    /// `Pooltable.PhysicsTick`
    PoolPhysics,
    /// `Pooltable.DismountAllSeatedPlayers`
    PoolDismountAll,
    /// `Pooltable.SendNetworkUpdateImmediate`
    PoolUpdateNow,
    /// `SlotMachine.CheckPayout`
    SlotCheckPayout,
    /// `SlotMachine.DelayedSpinningReset`
    SlotSpinningReset,
    /// `CardPlayerData.TimeoutTurn` of this seat
    CardTurn(u8),
    /// `CardGameController.EndRound`
    CardEndRound,
    /// `CardGameController.InvokeStartNewRound`
    CardNewRound,
    /// `CardGameController.StartNextCycle`
    CardNextCycle,
    /// `BlackjackController.DealerPlayInvoke`
    CardDealerPlay,
}

impl Timer {
    pub const LOCKSTEP: [Self; 2] = [Self::SlotCheckPayout, Self::SlotSpinningReset];

    pub fn method(self) -> Option<&'static str> {
        match self {
            Self::SlotCheckPayout => Some("SlotMachine.CheckPayout"),
            Self::SlotSpinningReset => Some("SlotMachine.DelayedSpinningReset"),
            _ => None,
        }
    }
}

/// Classes whose raw fields these modules read (`PrefabInfo::io`).
pub const RAW_FIELD_TYPES: [&str; 1] = ["SlotMachine"];

fn timer(t: Timer) -> super::Timer {
    super::Timer::Games(t)
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::SpinTick => spinner::spin_tick(world, e),
        Timer::CloseEgg => spinner::close_egg(world, e),
        Timer::PoolIdle => pool::update_idle_resettable(world, e),
        Timer::PoolPhysics => pool::physics_tick(world, e),
        Timer::PoolDismountAll => pool::dismount_all_timer(world, e),
        Timer::PoolUpdateNow => pool::update_now_timer(world, e),
        Timer::SlotCheckPayout => slot_machine::check_payout(world, e),
        Timer::SlotSpinningReset => slot_machine::delayed_spinning_reset(world, e),
        Timer::CardTurn(_) | Timer::CardEndRound | Timer::CardNewRound | Timer::CardNextCycle | Timer::CardDealerPlay => card_rpc::run_timer(world, e, t),
    }
}

pub fn server_init(world: &mut World, e: Entity) {
    card_host::server_init(world, e);
    slot_machine::server_init(world, e);
    pool::server_init(world, e);
}

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    pool::save(world, e, info, msg);
    arcade::save(world, e, msg);
    slot_machine::save(world, e, msg);
    darts_sync::save(world, e, info, msg);
    card_host::save(world, e, info, msg);
}

pub fn on_player_dismounted(world: &mut World, seat: Entity, player: Entity) {
    card_rpc::player_dismounted(world, seat, player);
    pool::on_player_dismounted(world, seat, player);
    slot_machine::on_player_dismounted(world, seat, player);
}