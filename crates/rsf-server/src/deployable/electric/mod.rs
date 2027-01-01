//! IO entities' RPCs: switches, branches, timers, counters, buttons, lights, RF devices, the wire
//! tool. A class rsf-io ports drives its node (`crate::io`); the others keep flags only, as if
//! unwired.

pub mod alarm;
mod biofuel;
pub mod candle;
pub mod card_reader;
pub mod chandelier;
pub mod clock;
mod cctv;
pub mod cctv_aim;
mod cctv_rpc;
pub mod cctv_tick;
pub mod igniter;
pub mod cctv_scenario;
pub mod cctv_view;
mod devices;
pub mod computer;
mod computer_rpc;
pub(crate) mod controls;
mod drone_rc;
pub mod kinetic;
mod lights;
pub mod orientable_aim;
pub(crate) mod rf;
pub(crate) mod rf_menu;
pub mod search_light_aim;
pub mod string_lights;
pub mod target_colliders;
pub mod target_hit;
pub mod tin_can;
pub mod tin_can_trigger;
pub mod torch_holder;
mod turret;
pub(crate) mod turret_rc;

pub use cctv::{Camera, loaded_zoom, update_rc_access};
pub use chandelier::length as chandelier_length;
pub use rf::{detonator_load, detonator_set_held};
pub use turret::add_self_authorize;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::Handler;
use super::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "IOEntity.Server_RequestData" => server_request_data,
        "WheelSwitch.BeginRotate" => kinetic::begin_rotate,
        "BiofuelGenerator.RPC_Stir" => biofuel::rpc_stir,
        "WheelSwitch.CancelRotate" => kinetic::cancel_rotate,
        "ItemRestrictedWheelSwitch.BeginRotate" => kinetic::gear_begin_rotate,
        "ItemRestrictedWheelSwitch.CancelRotate" => kinetic::gear_cancel_rotate,
        "ElectricSwitch.RPC_Switch" => rpc_switch,
        "SmartSwitch.ToggleSwitch" => controls::smart_toggle,
        "ElectricalBranch.RPC_SetBranchOffPower" => controls::set_branch_off_power,
        "CustomTimerSwitch.SERVER_SetTime" => controls::set_timer_time,
        "TimerSwitch.SVSwitch" => controls::timer_sv_switch,
        "PowerCounter.SERVER_SetTarget" => controls::counter_set_target,
        "PowerCounter.ToggleDisplayMode" => controls::counter_toggle_display,
        "PressButton.RPC_Press" => controls::rpc_press,
        "CardReader.ServerCardSwiped" => card_reader::server_card_swiped,
        "SeismicSensor.RPC_SetRange" => controls::set_range,
        "HBHFSensor.SetConfig" => controls::hbhf_set_config,
        "WaterWell.RPC_Pump" => crate::io::well::rpc_pump,
        "FuelGenerator.RPC_EngineSwitch" => devices::engine_switch,
        "ReactiveTarget.RPC_Reset" => devices::reactive_reset,
        "ReactiveTarget.RPC_Lower" => devices::reactive_lower,
        "SamSite.ToggleDefenderMode" => devices::sam_toggle_defender_mode,
        "IndustrialConveyor.SvSwitch" => controls::conveyor_switch,
        "IndustrialConveyor.Server_RequestUpToDateFilters" => crate::io::industrial::conveyor_rpc::request_up_to_date_filters,
        "IndustrialConveyor.RPC_ChangeFilters" => crate::io::industrial::conveyor_rpc::rpc_change_filters,
        "IndustrialCrafter.SvSwitch" => crate::io::industrial::crafter_rpc::sv_switch,
        "IndustrialStorageAdaptor.UpdatedStorageSettings" => crate::io::industrial::adaptor::updated_storage_settings,
        "SmartAlarm.StartSetupNotification" => alarm::start_setup,
        "SmartAlarm.SetNotificationTextImpl" => alarm::set_text,
        "AppIOEntity.PairWithApp" => controls::pair_with_app,
        "AudioVisualisationEntity.ServerUpdateSettings" => controls::av_update_settings,
        "Candle.SetWantsOn" => lights::candle_set_wants_on,
        "TorchDeployableLightSource.RequestTurnOnOff" => torch_holder::request_turn_on_off,
        "DigitalClock.RPC_SetAlarms" => clock::rpc_set_alarms,
        "SpookySpeaker.SetWantsOn" => lights::spooky_set_wants_on,
        "StrobeLight.SetStrobe" => lights::strobe_set,
        "StrobeLight.SetStrobeSpeed" => lights::strobe_set_speed,
        "SearchLight.RPC_UseLight" => lights::use_light,
        "Chandelier.SERVER_AdjustChandelierLength" => chandelier::adjust_length,
        "FogMachine.SetFogOn" => lights::fog_on,
        "FogMachine.SetFogOff" => lights::fog_off,
        "FogMachine.SetMotionDetection" => lights::fog_motion,
        "AutoTurret.AddSelfAuthorize" => turret::rpc_add_self_authorize,
        "AutoTurret.RemoveSelfAuthorize" => turret::remove_self_authorize,
        "AutoTurret.ClearList" => turret::clear_list,
        "AutoTurret.AssignToFriend" => turret::assign_to_friend,
        "AutoTurret.FlipAim" => turret::flip_aim,
        "AutoTurret.SERVER_Peacekeeper" => turret::peacekeeper,
        "AutoTurret.SERVER_AttackAll" => turret::attack_all,
        "AutoTurret.Server_SetID" => turret_rc::server_set_id,
        "AutoTurret.Server_AdminUpdateIdentifier" => turret_rc::admin_update_identifier,
        "AutoTurret.SERVER_RequestOpenRCPanel" => turret_rc::request_open_rc_panel,
        "Detonator.SetPressed" => rf::detonator_set_pressed,
        "Detonator.ServerSetFrequency" => rf::detonator_set_frequency,
        "RFBroadcaster.ServerSetFrequency" => rf::broadcaster_set_frequency,
        "RFBroadcaster.SERVER_RequestOpenPanel" => rf::broadcaster_open_panel,
        "RFReceiver.ServerSetFrequency" => rf::receiver_set_frequency,
        "RFReceiver.SERVER_RequestOpenPanel" => rf::receiver_open_panel,
        "CommandBlock.RPC_SetCommand" => crate::io::command_block::rpc_set_command,
        "CommandBlock.SERVER_RequestOpenPanel" => crate::io::command_block::rpc_request_open_panel,
        "PagerEntity.ServerSetFrequency" => rf::pager_set_frequency,
        "TinCanAlarm.SERVER_StartArming" => rf::start_arming,
        "TinCanAlarm.SERVER_StopArming" => rf::stop_arming,
        "TinCanAlarm.RPC_SetEndPoint" => tin_can::set_end_point,
        "StringLights.SERVER_StartDeploying" => string_lights::start_deploying,
        "StringLights.SERVER_StopDeploying" => string_lights::stop_deploying,
        "StringLights.SERVER_AddPoint" => string_lights::add_point,
        "StringLights.SERVER_RemovePoint" => string_lights::remove_point,
        "ChristmasLights.SERVER_SetAnimationStyle" => string_lights::set_animation_style,
        "PoweredRemoteControlEntity.Server_SetID" => cctv_rpc::server_set_id,
        "PoweredRemoteControlEntity.Server_AdminUpdateIdentifier" => cctv_rpc::admin_update_identifier,
        "PoweredRemoteControlEntity.SERVER_RequestOpenRCPanel" => cctv_rpc::request_open_rc_panel,
        "RemoteControlEntity.SERVER_RequestOpenRCPanel" => drone_rc::request_open_rc_panel,
        "CCTV_RC.Server_SetDir" => cctv_aim::server_set_dir,
        "OrientableLight.SERVER_SetDir" => orientable_aim::server_set_dir,
        "ComputerStation.BeginControllingBookmark" => computer_rpc::begin_controlling_bookmark,
        "ComputerStation.Server_DisconnectControl" => computer_rpc::disconnect_control,
        "ComputerStation.AddBookmark" => computer_rpc::add_bookmark,
        "ComputerStation.DeleteBookmark" => computer_rpc::delete_bookmark,
        "ComputerStation.AdminForceAddBookmark" => computer_rpc::admin_add_bookmark,
        "ComputerStation.AdminForceDeleteBookmark" => computer_rpc::admin_delete_bookmark,
        "ComputerStation.AdminForceClearBookmarks" => computer_rpc::admin_clear_bookmarks,
        "WireTool.RPC_WireStarted" => crate::io::wire::rpc_wire_started,
        "WireTool.RPC_MakeConnection" => crate::io::wire::rpc_make_connection,
        "WireTool.RPC_RequestClear" => crate::io::wire::rpc_request_clear,
        "WireTool.RPC_CancelPendingWire" => crate::io::wire::rpc_cancel_pending_wire,
        "WireTool.RPC_RequestChangeColor" => crate::io::wire::rpc_request_change_color,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// `SearchLight.Update` while mounted (every frame; not an invoke)
    SearchLightTick,
    GatherStaticCameras,
    /// repeating 0 (every frame) while viewing
    ControlCheck,
    /// `Candle.Burn` off lockstep (`candle::BURN` on it)
    CandleBurn,
    /// `TorchDeployableLightSource.TickTorchDurability` (repeating 1 s)
    TorchDurability,
    /// `Chandelier.ServerTick` (repeating 0) for 2.5 s after a new length
    ChandelierTick,
    ChandelierStop,
    /// `StringLights.ServerWireDeployingTick` (repeating 0) while a player deploys
    WireDeploying,
}

impl Timer {
    pub const ALL: [Self; 6] =
        [Self::GatherStaticCameras, Self::ControlCheck, Self::TorchDurability, Self::ChandelierTick, Self::ChandelierStop, Self::WireDeploying];

    pub fn method(self) -> Option<&'static str> {
        Some(match self {
            Self::ChandelierTick => "Chandelier.ServerTick",
            Self::ChandelierStop => "Chandelier.<StartServerTick>b__28_0",
            Self::WireDeploying => "StringLights.ServerWireDeployingTick",
            Self::GatherStaticCameras => "ComputerStation.GatherStaticCameras",
            Self::ControlCheck => "ComputerStation.ControlCheck",
            Self::TorchDurability => "TorchDeployableLightSource.TickTorchDurability",
            Self::SearchLightTick | Self::CandleBurn => return None,
        })
    }
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::SearchLightTick => lights::search_light_tick(world, e),
        Timer::GatherStaticCameras => computer::gather_static_cameras(world, e),
        Timer::ControlCheck => computer::control_check(world, e),
        Timer::CandleBurn => candle::burn_timer(world, e),
        Timer::TorchDurability => torch_holder::durability_timer(world, e),
        Timer::WireDeploying => string_lights::server_wire_deploying_tick(world, e),
        Timer::ChandelierTick => chandelier::server_tick(world, e),
        Timer::ChandelierStop => ctx::cancel(world, e, timer(Timer::ChandelierTick)),
    }
}

pub fn server_init(world: &mut World, e: Entity) {
    cctv::server_init(world, e);
    computer::server_init(world, e);
    rf::pager_server_init(world, e);
    chandelier::server_init(world, e);
}

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    crate::io::turret::save(world, e, info, msg);
    search_light_aim::save(world, e, msg);
    orientable_aim::save(world, e, msg);
    cctv::save(world, e, info, msg);
    computer::save(world, e, info, msg);
    rf::pager_save(world, e, msg);
    rf::detonator_save(world, e, msg);
    tin_can::save(world, e, msg);
    string_lights::save(world, e, msg);
    super::sam::save(world, e, msg);
}

/// `player.CanBuild()`.
fn can_build(world: &World, player: Entity) -> bool {
    crate::privilege::lookup::can_build(world, player)
}

fn timer(t: Timer) -> super::Timer {
    super::Timer::Electric(t)
}

/// port: IOEntity.Server_RequestData → SendAdditionalData (ElectricBattery's adds its charge and
/// drain) — `Client_ReceiveAdditionalData(currentEnergy, passthrough, …)` to the asker; an
/// entity without a node is unpowered: zeros.
#[crate::probe::hit]
fn server_request_data(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let slot = r.i32().or_kick(rpc)?;
    let input = r.i32().or_kick(rpc)? == 1;
    let (energy, through, charge, drain) = match crate::io::node_id(world, rpc.target) {
        Some(id) => crate::io::with_io(world, |io| crate::io::additional_data(io, id, slot, input)),
        None => (0, 0, 0.0, 0.0),
    };
    let args = Args::new().i32(energy).i32(through).f32(charge).f32(drain);
    ctx::rpc_player(world, rpc.target, rpc.player, "Client_ReceiveAdditionalData", args);
    Ok(())
}

/// port: ElectricSwitch.RPC_Switch
#[crate::probe::hit]
fn rpc_switch(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if crate::plugins::world_hooks::switch_toggle(world, rpc.target, rpc.player, false) {
        return Ok(());
    }
    let on = rpc.read().bool().or_kick(rpc)?;
    set_switch(world, rpc.target, on);
    crate::plugins::world_hooks::switch_toggle(world, rpc.target, rpc.player, true);
    Ok(())
}

/// port: ElectricSwitch.SetSwitch — through the IO graph (every switch class has a node).
#[crate::probe::hit]
pub fn set_switch(world: &mut World, e: Entity, on: bool) {
    if let Some(id) = crate::io::node_id(world, e) {
        crate::io::with_io(world, |io| rsf_io::virt::set_switch(io, id, on));
    }
}
