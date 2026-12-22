//! A recorded fall (`rsf.pins` `bodies`, tools/replay `bodies.rs`): an explosive knocked loose
//! (`UnStick`) falls under our own gravity until its first contact; what PhysX's contact solver
//! made of it after that — the bounce, the tumble, where it settles — is vanilla's, step by step,
//! moved by the difference between its last free-fall position and ours. A thrown body's fall
//! (`thrown_bodies`, one the tap tracked with `Client_BodyVelocity` to its rest) is played the
//! same way from its first contact: W4, PhysX's contact response, is not ported.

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

/// How far (seconds, metres) a recorded fall's last free-fall step may lie from ours at our
/// first contact.
pub const MATCH_WINDOW: f64 = 0.5;
const MATCH_RANGE: f32 = 0.5;
/// A thrown fall matches by place within [`MATCH_WINDOW`]: ours' throw may run a fixed step off
/// vanilla's along the same path (siege-wire-s4's survey charge: one step ahead, 1 cm off).
const THROWN_RANGE: f32 = 0.05;

fn v3(a: [f32; 3]) -> PVec3 {
    rsf_physics::v3(a[0], a[1], a[2])
}

/// The first player's FinishLoading (sim seconds): these pins' clock origin, as the recording's
/// (`populate::pinned::clock` starts a frame later, too late for a fixed-step grid).
#[derive(Resource, Debug, Clone, Copy)]
struct FinishLoaded(f32);

/// `BasePlayer.EnterGame` sent FinishLoading.
pub fn on_enter_game(world: &mut World) {
    if world.get_resource::<FinishLoaded>().is_none() {
        let now = world.resource::<crate::sim::SimTime>().seconds();
        world.insert_resource(FinishLoaded(now));
    }
}

/// A held clock (a marker window, players already in game) starts when the window opens, not at
/// the first FinishLoading.
pub fn clock(world: &World) -> Option<f64> {
    if world.get_resource::<SpawnPins>().is_some_and(|p| p.hold_clock) {
        return crate::populate::pinned::clock(world);
    }
    let start = world.get_resource::<FinishLoaded>()?.0;
    Some(f64::from(world.resource::<crate::sim::SimTime>().seconds() - start))
}

/// `Time.fixedTime`'s phase mod the step in vanilla's `Time.time`, from the tap's marker rows
/// (`clock_ticks.fixed`); None without them or without `frame_origin` (Time.time unknown).
pub fn recorded_phase(world: &World) -> Option<f64> {
    let p = world.get_resource::<SpawnPins>()?;
    p.clocks.frame_origin?;
    let row = p.clocks.fixed.get("0")?.front()?;
    Some(f64::from(f32::from_bits(row.dt?)).rem_euclid(f64::from(super::flight::FIXED_DT)))
}

/// The first fixed step after now (ServerProjectile.FixedUpdate: the next grid point, not now +
/// dt): in a frame-clocked window on `Time.fixedTime`'s recorded grid of vanilla's `Time.time`;
/// else on the recording's `FixedUpdate` grid when pinned (vanilla steps every rigidbody on one
/// global grid; the nearest recorded sample in time places it), on lockstep's grid, else one
/// step from now.
pub fn next_fixed_step(world: &World) -> f32 {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let dt = super::flight::FIXED_DT;
    if let Some(phase) = recorded_phase(world) {
        // SimTime is vanilla's Time.time here (frame_origin); the packets' pins clock
        // (`frames::vanilla_now`) runs the held save gap apart from it (samdip2: ~21 ms)
        let (dt, v) = (f64::from(dt), f64::from(now));
        return now + (((v - phase) / dt).floor() * dt + dt + phase - v) as f32;
    }
    let clock = clock(world);
    let phase = world.get_resource::<SpawnPins>().zip(clock).and_then(|(p, c)| {
        let near = p.fixed_grid.iter().min_by(|a, b| (a[0] - c).abs().total_cmp(&(b[0] - c).abs()))?;
        Some(near[1])
    });
    match (phase, clock) {
        (Some(phase), Some(clock)) => {
            let grid = now - clock as f32 + phase as f32;
            grid + ((now - grid) / dt).floor() * dt + dt
        }
        // lockstep: Time.fixedTime's grid from the start frame; this frame's step already ran
        _ if world.contains_resource::<crate::determinism::start::StartFrame>() => {
            let t = crate::determinism::start::time(world);
            now - t + ((t / dt).floor() + 1.0) * dt
        }
        _ => now + dt,
    }
}

/// The recording's hitches passed on the pins' clock: every body's next fixed step moves later by
/// the game time vanilla lost, as its steps did.
pub fn apply_lag(world: &mut World) {
    let Some(clock) = clock(world) else { return };
    let mut lost = 0.0;
    if let Some(mut p) = world.get_resource_mut::<SpawnPins>() {
        while let Some(&[at, l]) = p.game_lag.front()
            && at <= clock
        {
            lost += l;
            p.game_lag.pop_front();
        }
    }
    if lost > 0.0 {
        for mut b in world.query::<&mut Body>().iter_mut(world) {
            b.next_step += lost as f32;
        }
    }
}

/// The recorded fall of this prefab whose last free-fall step is nearest `pos`, recorded within
/// `window` seconds of sim second `step`: it takes over the body (consumed). An unstuck body takes
/// `bodies`, any other `thrown_bodies`. `false` when unpinned or nothing matches.
fn start(world: &mut World, e: Entity, pos: PVec3, step: f32, (window, range): (f64, f32), unstuck: bool) -> bool {
    let (Some(clock), Some(prefab)) = (clock(world), world.get::<Networkable>(e).map(|n| n.prefab_id)) else {
        return false;
    };
    // `step` on the pins' clock (a held window's runs from its start mark)
    let t = clock - f64::from(world.resource::<crate::sim::SimTime>().seconds() - step);
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else {
        return false;
    };
    let dist = |p: &BodyPin| crate::entity::tick_history::magnitude(v3(p.from) - pos);
    let list = if unstuck { &mut pins.bodies } else { &mut pins.thrown_bodies };
    let Some(i) = list
        .iter()
        .enumerate()
        .filter(|(_, p)| p.prefab == prefab && (p.at - t).abs() <= window && dist(p) <= range)
        .min_by(|a, b| dist(a.1).total_cmp(&dist(b.1)))
        .map(|(i, _)| i)
    else {
        return false;
    };
    let pin = list.swap_remove(i);
    let kind = if unstuck { "unstuck" } else { "thrown" };
    tracing::debug!("body {e:?}: recorded {kind} fall from {:?} ({} steps)", pin.from, pin.track.len());
    world.entity_mut(e).insert(BodyTrack {
        offset: pos - v3(pin.from),
        steps: pin.track.into(),
    });
    true
}

/// A recorded fall takes over `b` at this contact ([`start`]): its first step, and a thrown
/// explosive's bounce effect (an unstuck fall plays none; a thrown non-explosive, e.g. a cassette
/// recorder, keeps its own `OnCollision`, unpinned).
pub fn pinned_contact(world: &mut World, e: Entity, b: Body, pos: PVec3, step: f32, window: f64) -> bool {
    let thrown_other = !b.unstuck && super::explosive::fields(world, e).is_none();
    let fit = if b.unstuck { (window, MATCH_RANGE) } else { (MATCH_WINDOW, THROWN_RANGE) };
    if thrown_other || !start(world, e, pos, step, fit, b.unstuck) {
        return false;
    }
    world.entity_mut(e).insert(b);
    advance(world, e);
    if !b.unstuck {
        let speed = crate::entity::tick_history::magnitude(b.velocity);
        super::explosive::stick::on_pinned_contact(world, e, speed, b.last_bounce);
    }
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
