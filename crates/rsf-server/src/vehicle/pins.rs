//! The `vehicle_collisions` and `mounts` sections of `rsf.pins` (tools/replay `vehicles.rs`), on
//! the pins' clock (`populate::pinned::clock`): the collision effects vanilla's vehicle physics
//! played, and which mounts and dismounts its anchor and dismount-point checks let through, with
//! the positions they put the player at.

use std::collections::{HashMap, VecDeque};

use bevy_ecs::prelude::*;
use serde::Deserialize;

use super::Vehicle;
use crate::entity::{Networkable, Transform};
use crate::gather::pins::SpawnPins;

#[derive(Debug, Clone, Deserialize)]
pub struct CollisionPin {
    pub t: f64,
    pub name: String,
    pub pos: [f32; 3],
    pub normal: [f32; 3],
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct MountPin {
    pub t: f64,
    pub mounted: bool,
    pub pos: [f32; 3],
    #[serde(default)]
    pub seat_prefab: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct VehiclePins {
    #[serde(default)]
    pub vehicle_collisions: VecDeque<CollisionPin>,
    // Gotcha: string keys — the pins file is buffered through `flatten`.
    #[serde(default)]
    pub mounts: HashMap<String, VecDeque<MountPin>>,
}

/// A vehicle of ours near the effect, as one of vanilla's played it (they rest where spawned).
const NEAR_VEHICLE: f32 = 12.0;
/// How far a pinned mount change may sit from the request that caused it.
const BEFORE: f64 = 0.2;
const AFTER: f64 = 1.0;

fn clock(world: &World) -> Option<f64> {
    crate::populate::pinned::clock(world)
}

/// Per frame: the collision effects now due, each played where vanilla played it while a vehicle
/// of ours is there.
pub fn frame(world: &mut World) {
    let Some(t) = clock(world) else { return };
    let mut due = Vec::new();
    if let Some(mut p) = world.get_resource_mut::<SpawnPins>() {
        let q = &mut p.vehicles.vehicle_collisions;
        while q.front().is_some_and(|c| c.t <= t) {
            due.extend(q.pop_front());
        }
    }
    let v = |a: [f32; 3]| rsf_physics::v3(a[0], a[1], a[2]);
    for c in due {
        let at = v(c.pos);
        let near = world.query::<(&Transform, &Networkable, &Vehicle)>().iter(world).any(|(tf, _, _)| {
            let p: rsf_physics::Vec3 = tf.position.into();
            (p - at).length() <= NEAR_VEHICLE
        });
        if !near {
            tracing::debug!("pins: collision {} at {:?} has no vehicle near", c.name, c.pos);
            continue;
        }
        crate::combat::effects::run_at(world, &c.name, at, v(c.normal), 0);
    }
}

/// What the recording decided for a mount (`mounted`) or dismount request of `userid` now.
pub enum Outcome {
    /// No replay: the server decides alone.
    Unpinned,
    /// Vanilla did it; the player ended up at `pos`.
    Accept { pos: [f32; 3], seat_prefab: u32 },
    Reject,
}

pub fn outcome(world: &mut World, userid: u64, mounted: bool) -> Outcome {
    let Some(t) = clock(world) else { return Outcome::Unpinned };
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else { return Outcome::Unpinned };
    let Some(q) = pins.vehicles.mounts.get_mut(&userid.to_string()) else { return Outcome::Reject };
    while q.front().is_some_and(|m| m.t < t - BEFORE) {
        q.pop_front();
    }
    match q.front() {
        Some(m) if m.mounted == mounted && m.t <= t + AFTER => {
            let m = q.pop_front().expect("front");
            Outcome::Accept { pos: m.pos, seat_prefab: m.seat_prefab }
        }
        _ => Outcome::Reject,
    }
}
