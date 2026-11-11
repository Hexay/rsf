//! IO entities: switches, branches, timers, counters, buttons, lights, RF devices. No circuit
//! runs: an entity with nothing wired into it has no power, so `currentEnergy` and every
//! passthrough are 0 and `MarkDirty`'s IO queue sends only `SendNetworkUpdate_Flags` (an
//! EntityFlags message) — except where a class overrides `SendIONetworkUpdate` (PowerCounter).

mod controls;
mod lights;
mod rf;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::Handler;
use super::ctx::{self, Args, ReadOr, Rpc};
use crate::base::flags::{BUSY, ON};
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "IOEntity.Server_RequestData" => server_request_data,
        "ElectricSwitch.RPC_Switch" => rpc_switch,
        "SmartSwitch.ToggleSwitch" => controls::smart_toggle,
        "ElectricalBranch.RPC_SetBranchOffPower" => controls::set_branch_off_power,
        "CustomTimerSwitch.SERVER_SetTime" => controls::set_timer_time,
        "TimerSwitch.SVSwitch" => controls::timer_sv_switch,
        "PowerCounter.SERVER_SetTarget" => controls::counter_set_target,
        "PowerCounter.ToggleDisplayMode" => controls::counter_toggle_display,
        "PressButton.RPC_Press" => controls::rpc_press,
        "SeismicSensor.RPC_SetRange" => controls::set_range,
        "IndustrialConveyor.SvSwitch" => controls::conveyor_switch,
        "IndustrialConveyor.Server_RequestUpToDateFilters" => controls::conveyor_filters,
        "SmartAlarm.StartSetupNotification" => controls::alarm_start_setup,
        "SmartAlarm.SetNotificationTextImpl" => controls::alarm_set_text,
        "AppIOEntity.PairWithApp" => controls::pair_with_app,
        "AudioVisualisationEntity.ServerUpdateSettings" => controls::av_update_settings,
        "Candle.SetWantsOn" => lights::candle_set_wants_on,
        "SearchLight.RPC_UseLight" => lights::use_light,
        "Chandelier.SERVER_AdjustChandelierLength" => lights::adjust_chandelier,
        "FogMachine.SetFogOn" => lights::fog_on,
        "FogMachine.SetFogOff" => lights::fog_off,
        "FogMachine.SetMotionDetection" => lights::fog_motion,
        "Detonator.SetPressed" => rf::detonator_set_pressed,
        "Detonator.ServerSetFrequency" => rf::detonator_set_frequency,
        "RFBroadcaster.ServerSetFrequency" => rf::broadcaster_set_frequency,
        "RFBroadcaster.SERVER_RequestOpenPanel" => rf::broadcaster_open_panel,
        "RFReceiver.ServerSetFrequency" => rf::receiver_set_frequency,
        "RFReceiver.SERVER_RequestOpenPanel" => rf::receiver_open_panel,
        "PagerEntity.ServerSetFrequency" => rf::pager_set_frequency,
        "TinCanAlarm.SERVER_StartArming" => rf::start_arming,
        "TinCanAlarm.SERVER_StopArming" => rf::stop_arming,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// `ElectricSwitch.UnBusy` / `IndustrialConveyor.Unbusy`
    SwitchUnBusy,
    /// `PressButton.UnpowerTime`
    ButtonUnpowerTime,
    /// `PressButton.Unpress`
    ButtonUnpress,
    /// `SearchLight.Update` while mounted (every frame)
    SearchLightTick,
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::SwitchUnBusy => switch_unbusy(world, e),
        Timer::ButtonUnpowerTime => controls::button_unpower_time(world, e),
        Timer::ButtonUnpress => controls::button_unpress(world, e),
        Timer::SearchLightTick => lights::search_light_tick(world, e),
    }
}

pub fn server_init(_world: &mut World, _e: Entity) {}

pub fn save(_world: &World, _e: Entity, _info: SaveInfo, _msg: &mut ProtoEntity) {}

/// `player.CanBuild()`.
fn can_build(world: &World, player: Entity) -> bool {
    crate::privilege::lookup::can_build(world, player)
}

fn timer(t: Timer) -> super::Timer {
    super::Timer::Electric(t)
}

/// port: IOEntity.Server_RequestData → SendAdditionalData (ElectricBattery's too: no charge) —
/// `Client_ReceiveAdditionalData(currentEnergy, passthrough, 0, 0)` to the asker; unpowered,
/// both 0.
#[crate::probe::hit]
fn server_request_data(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let _slot = r.i32().or_kick(rpc)?;
    let _input = r.i32().or_kick(rpc)?;
    let args = Args::new().i32(0).i32(0).f32(0.0).f32(0.0);
    ctx::rpc_player(world, rpc.target, rpc.player, "Client_ReceiveAdditionalData", args);
    Ok(())
}

/// port: ElectricSwitch.RPC_Switch
#[crate::probe::hit]
fn rpc_switch(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = rpc.read().bool().or_kick(rpc)?;
    set_switch(world, rpc.target, on, &[]);
    Ok(())
}

/// port: ElectricSwitch.SetSwitch — `On` and `Busy` (local, plus `clear`), `UnBusy` in 0.5 s, an
/// immediate update.
#[crate::probe::hit]
pub fn set_switch(world: &mut World, e: Entity, on: bool, clear: &[i32]) {
    if on == ctx::has(world, e, ON) {
        return;
    }
    ctx::set_local(world, e, ON, on);
    ctx::set_local(world, e, BUSY, true);
    for &f in clear {
        ctx::set_local(world, e, f, false);
    }
    ctx::invoke(world, e, timer(Timer::SwitchUnBusy), 0.5);
    ctx::update_now(world, e);
}

/// port: ElectricSwitch.UnBusy
#[crate::probe::hit]
pub fn switch_unbusy(world: &mut World, e: Entity) {
    ctx::set(world, e, BUSY, false);
}
