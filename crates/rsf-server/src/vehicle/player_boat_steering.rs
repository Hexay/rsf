//! A `PlayerBoat`'s `steering`: what its wheel's driver turned (SteeringWheel.cs:757-775) and the wheel's
//! `ServerSteeringRotation`, a sync var in its saved `syncVars`.

use std::ops::Range;

use bevy_ecs::prelude::*;

use super::Vehicle;
use crate::deployable::ctx::{ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::sync_vars;
use crate::events::cargo::sub_entities_port::get_parent_player_boat;

/// The wheel's angle at full rudder, degrees.
const FULL_TURN: f32 = 170.0;

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

/// `PlayerBoat.steering`: 1 to -1.
pub fn of(world: &World, boat: Entity) -> f32 {
    world.get::<Vehicle>(boat).map_or(0.0, |v| v.boat_steering)
}

/// `BaseBoat.VehicleFixedUpdate` without `EngineOn`: `steering` 0, the wheel stays as it is.
#[cfg(feature = "physx")]
pub fn centre(world: &mut World, boat: Entity) {
    if let Some(mut v) = world.get_mut::<Vehicle>(boat) {
        v.boat_steering = 0.0;
    }
}

/// port: SteeringWheel.ReceiveClientRotation
#[crate::probe::hit]
pub fn receive_client_rotation(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let wheel = rpc.target;
    if super::mount::mounted_on(world, wheel) != Some(rpc.player) || get_parent_player_boat(world, Some(wheel), false).is_none() {
        return Ok(());
    }
    let turned = rpc.read().f32().or_kick(rpc)?;
    turn(world, wheel, turned, rsf_ai::math::remap_clamped(turned, -FULL_TURN, FULL_TURN, 1.0, -1.0));
    Ok(())
}

/// port: SteeringWheel.ResetSteering
#[crate::probe::hit]
pub fn reset(world: &mut World, wheel: Entity) {
    turn(world, wheel, 0.0, 0.0);
}

fn turn(world: &mut World, wheel: Entity, rotation: f32, steering: f32) {
    set_rotation(world, wheel, rotation);
    if let Some(boat) = get_parent_player_boat(world, Some(wheel), false)
        && let Some(mut v) = world.get_mut::<Vehicle>(boat)
    {
        v.boat_steering = steering;
    }
}

/// `ServerSteeringRotation`'s weaver setter: nothing when equal (`IsSyncVarEqual`), else sent at once.
fn set_rotation(world: &mut World, wheel: Entity, v: f32) {
    let Some(b) = sync_vars::bytes_mut(world, wheel).filter(|b| b.len() >= 4) else { return };
    let old = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    // float.Equals: NaN equals NaN
    if old == v || (old.is_nan() && v.is_nan()) {
        return;
    }
    b[..4].copy_from_slice(&v.to_le_bytes());
    sync_vars::send_now(world, wheel, 0, layout);
}
