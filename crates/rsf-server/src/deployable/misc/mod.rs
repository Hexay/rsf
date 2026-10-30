//! Calls of single entities outside the other families: held tools (cassette recorder, instant
//! camera) and elevator lifts.

mod tools;

use bevy_ecs::prelude::*;

use super::Handler;
use super::ctx::{ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "RecorderTool.OnCassetteRecordingEnded" => tools::cassette_recording_ended,
        "RecorderTool.Server_TogglePlaying" => tools::recorder_toggle_playing,
        "InstantCameraTool.TakePhoto" => tools::take_photo,
        "ElevatorLift.Server_RaiseLowerFloor" => raise_lower_floor,
        _ => return None,
    })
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
