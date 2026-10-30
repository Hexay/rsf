//! Calls of single entities outside the other families: held tools (cassette recorder, instant
//! camera, shields, fishing rods, liquid guns) and elevator lifts.

mod fishing;
mod shield;
mod tools;

use bevy_ecs::prelude::*;

use super::Handler;
use super::ctx::{self, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "RecorderTool.OnCassetteRecordingEnded" => tools::cassette_recording_ended,
        "RecorderTool.Server_TogglePlaying" => tools::recorder_toggle_playing,
        "InstantCameraTool.TakePhoto" => tools::take_photo,
        "Shield.ServerToggleBlock" => shield::toggle_block,
        "BaseFishingRod.Server_RequestCast" => fishing::request_cast,
        "BaseFishingRod.Server_Cancel" => fishing::cancel,
        "LiquidWeapon.StopFiring" => stop_firing,
        "ElevatorLift.Server_RaiseLowerFloor" => raise_lower_floor,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// `Shield.ShieldBlockTick` (every frame while blocking or recharging)
    ShieldTick,
}

fn timer(t: Timer) -> super::Timer {
    super::Timer::Misc(t)
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::ShieldTick => shield::block_tick(world, e),
    }
}

/// port: LiquidWeapon.StopFiring — `On` off and an immediate update, firing or not (the fire
/// loop itself, `StartFiring`, needs water in the gun and is not ported).
fn stop_firing(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    ctx::set(world, rpc.target, crate::base::flags::ON, false);
    ctx::update_now(world, rpc.target);
    Ok(())
}

/// port: ElevatorLift.Server_RaiseLowerFloor — up to `owner.Server_RaiseLowerElevator`. Ours
/// spawns no elevator lifts, so a lift here was spawned on its own and has no owning `Elevator`:
/// the null `owner` throws (the kick).
fn raise_lower_floor(_world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    r.i32().or_kick(rpc)?;
    r.bool().or_kick(rpc)?;
    Err(rpc.err())
}
