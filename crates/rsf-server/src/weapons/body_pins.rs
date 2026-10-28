//! A recorded fall (`rsf.pins` `bodies`, tools/replay `bodies.rs`): an explosive knocked loose
//! (`UnStick`) falls under our own gravity until its first contact; what PhysX's contact solver
//! made of it after that — the bounce, the tumble, where it settles — is vanilla's, step by step,
//! moved by the difference between its last free-fall position and ours.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use serde::Deserialize;

use super::flight::Body;
use crate::entity::{Networkable, Transform};
use crate::gather::pins::SpawnPins;

/// One fixed step of the recording: the networked pose and `Client_BodyVelocity`'s velocities.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct TrackStep {
    pub pos: [f32; 3],
    /// Euler degrees, as networked.
    pub rot: [f32; 3],
    pub vel: [f32; 3],
    pub ang: [f32; 3],
}

#[derive(Debug, Clone, Deserialize)]
pub struct BodyPin {
    pub prefab: u32,
    /// The last free-fall step, seconds on the pins' clock, and its position.
    pub at: f64,
    pub from: [f32; 3],
    /// From the first contact on, to its rest.
    pub track: Vec<TrackStep>,
}

/// A fall being played: the steps left and the offset from vanilla's positions to ours.
#[derive(Component, Debug, Clone)]
pub struct BodyTrack {
    offset: PVec3,
    steps: VecDeque<TrackStep>,
}

/// How far (seconds, metres) a recorded fall's last free-fall step may lie from ours.
const MATCH_WINDOW: f64 = 0.5;
const MATCH_RANGE: f32 = 0.5;

fn v3(a: [f32; 3]) -> PVec3 {
    rsf_physics::v3(a[0], a[1], a[2])
}

/// The recorded fall of this prefab whose last free-fall step is nearest `pos`, now: it takes
/// over the body (consumed). `false` when unpinned or nothing matches.
pub fn start(world: &mut World, e: Entity, pos: PVec3) -> bool {
    let (Some(t), Some(prefab)) = (
        crate::populate::pinned::clock(world),
        world.get::<Networkable>(e).map(|n| n.prefab_id),
    ) else {
        return false;
    };
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else {
        return false;
    };
    let dist = |p: &BodyPin| crate::entity::tick_history::magnitude(v3(p.from) - pos);
    let Some(i) = pins
        .bodies
        .iter()
        .enumerate()
        .filter(|(_, p)| p.prefab == prefab && (p.at - t).abs() <= MATCH_WINDOW && dist(p) <= MATCH_RANGE)
        .min_by(|a, b| dist(a.1).total_cmp(&dist(b.1)))
        .map(|(i, _)| i)
    else {
        return false;
    };
    let pin = pins.bodies.swap_remove(i);
    tracing::debug!("body {e:?}: recorded fall from {:?} ({} steps)", pin.from, pin.track.len());
    world.entity_mut(e).insert(BodyTrack {
        offset: pos - v3(pin.from),
        steps: pin.track.into(),
    });
    true
}

/// The next recorded step: pose and velocities; the last one leaves the body at rest.
pub fn advance(world: &mut World, e: Entity) {
    let Some(mut track) = world.get_mut::<BodyTrack>(e) else { return };
    let Some(s) = track.steps.pop_front() else { return };
    let (offset, done) = (track.offset, track.steps.is_empty());
    if done {
        world.entity_mut(e).remove::<BodyTrack>();
    }
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.position = (v3(s.pos) + offset).into();
        t.rotation = v3(s.rot).into();
    }
    if let Some(mut b) = world.get_mut::<Body>(e) {
        if done {
            b.stop();
        }
        b.velocity = v3(s.vel);
        b.angular = v3(s.ang);
    }
}
