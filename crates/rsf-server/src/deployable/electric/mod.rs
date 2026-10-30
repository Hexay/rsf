//! IO entities: switches, branches, timers, counters, buttons, lights. No circuit runs: an entity
//! with nothing wired into it has no power, so `currentEnergy` and every passthrough are 0 and
//! `MarkDirty`'s IO queue sends only `SendNetworkUpdate_Flags` (an EntityFlags message).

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
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// `ElectricSwitch.UnBusy`
    SwitchUnBusy,
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::SwitchUnBusy => switch_unbusy(world, e),
    }
}

pub fn server_init(_world: &mut World, _e: Entity) {}

pub fn save(_world: &World, _e: Entity, _info: SaveInfo, _msg: &mut ProtoEntity) {}

/// port: IOEntity.Server_RequestData → SendAdditionalData — `Client_ReceiveAdditionalData(
/// currentEnergy, passthrough, 0, 0)` to the asker; unpowered, both 0.
fn server_request_data(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let _slot = r.i32().or_kick(rpc)?;
    let _input = r.i32().or_kick(rpc)?;
    let args = Args::new().i32(0).i32(0).f32(0.0).f32(0.0);
    ctx::rpc_player(world, rpc.target, rpc.player, "Client_ReceiveAdditionalData", args);
    Ok(())
}

/// port: ElectricSwitch.RPC_Switch
fn rpc_switch(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = rpc.read().bool().or_kick(rpc)?;
    set_switch(world, rpc.target, on);
    Ok(())
}

/// port: ElectricSwitch.SetSwitch — `On` and `Busy` (local), `UnBusy` in 0.5 s, an immediate
/// update.
pub fn set_switch(world: &mut World, e: Entity, on: bool) {
    if on == ctx::has(world, e, ON) {
        return;
    }
    ctx::set_local(world, e, ON, on);
    ctx::set_local(world, e, BUSY, true);
    ctx::invoke(world, e, super::Timer::Electric(Timer::SwitchUnBusy), 0.5);
    ctx::update_now(world, e);
}

/// port: ElectricSwitch.UnBusy
pub fn switch_unbusy(world: &mut World, e: Entity) {
    ctx::set(world, e, BUSY, false);
}
