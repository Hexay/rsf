//! The F15 flyby (`event_f15e`, docs/server/EVENTS.md § F15): a kinematic jet. Each fixed step it
//! lerps its altitude toward the terrain ahead, turns toward its patrol point (a CH47PathFinder
//! monument) or holds its heading while turning is blocked, and moves 150 m/s along its forward.
//! `RetireToSunset` after 600 s sends it to (10000, 10000); beyond 4900 m of the origin it dies.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::heli::flight::{distance, distance_2d, lerp_v};
use crate::base::flags::{RESERVED1, RESERVED2};
use crate::entity::bounds::StoredRotation;
use crate::entity::invoke_handler::{self, InvokeHandler};
use crate::entity::net_cached::with_query;
use crate::entity::{Networkable, Transform};
use crate::item_physics::FIXED_DT;
use crate::item_physics::net_position::PositionTick;
use crate::math::mathf::lerp_exact;
use crate::math::unity::{FORWARD, dot_v, look_rotation, normalized_v, rotate, transform::store};
use crate::weapons::explosive::{has_flag, set_flag};

const UP: PVec3 = v3(0.0, 1.0, 0.0);
const RIGHT: PVec3 = v3(1.0, 0.0, 0.0);
// f15e.prefab's fields (truth entities.json)
const SPEED: f32 = 150.0;
const DEFAULT_ALTITUDE: f32 = 150.0;
const START_ALTITUDE: f32 = 150.0;
const TURN_RATE: f32 = 1.0;
/// `F15.PositionTickRate` (fixed time).
const POSITION_TICK: f32 = 0.05;
const RETIRE_AFTER: f32 = 600.0;

#[derive(Component, Debug, Clone)]
pub struct F15 {
    pos: PVec3,
    rot: Quat,
    pub move_position: PVec3,
    pub altitude: f32,
    pub block_turning_for: f32,
    pub turn_seconds: f32,
    pub is_retiring: bool,
    /// `IsInvoking(DelayedDestroy)`: nothing cancels it, so it holds until the kill.
    destroying: bool,
    /// The jet's own `CH47PathFinder.visited`.
    visited: Vec<PVec3>,
}

/// The F15's delayed calls, one-shot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    RetireToSunset,
    DelayedDestroy,
}

const ALL: [Timer; 2] = [Timer::RetireToSunset, Timer::DelayedDestroy];

impl Timer {
    fn method(self) -> &'static str {
        match self {
            Self::RetireToSunset => "F15.RetireToSunset",
            Self::DelayedDestroy => "F15.DelayedDestroy",
        }
    }
}

/// `Invoke(t, delay)`: on lockstep's `InvokeHandler` when there is one, else `entity::invoke`.
fn timer(world: &mut World, e: Entity, t: Timer, delay: f32) {
    if world.contains_resource::<InvokeHandler>() {
        return invoke_handler::invoke_randomized(world, e, t.method(), delay, -1.0, 0.0);
    }
    crate::entity::invoke::schedule(world, e, crate::entity::invoke::Invoke::Event(super::Timer::F15(t)), delay);
}

/// port: F15.ServerInit — `RetireToSunset` in 600 s; the move target and the jet at the default
/// altitude above where it spawned.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !super::is(world, e, "F15") || world.get::<F15>(e).is_some() {
        return;
    }
    timer(world, e, Timer::RetireToSunset, RETIRE_AFTER);
    let mut pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    pos.y = DEFAULT_ALTITUDE;
    let rot = crate::entity::bounds::rotation_of(world, e);
    let jet = F15 { pos, rot, move_position: pos, altitude: START_ALTITUDE, block_turning_for: 0.0, turn_seconds: 0.0, is_retiring: false, destroying: false, visited: Vec::new() };
    write_pose(world, e, &jet);
    world.entity_mut(e).insert(jet);
    crate::entity::groups::set_global_broadcast(world, e);
    crate::item_physics::net_position::start_with(world, e, POSITION_TICK, true);
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::RetireToSunset => retire_to_sunset(world, e),
        Timer::DelayedDestroy => crate::entity::kill::kill(world, e),
    }
}

/// The lockstep handler's run of an `F15.*` invoke; false for other methods.
pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    ALL.into_iter().find(|t| t.method() == method).is_some_and(|t| {
        run_timer(world, e, t);
        true
    })
}

/// port: F15.RetireToSunset
#[crate::probe::hit]
fn retire_to_sunset(world: &mut World, e: Entity) {
    if let Some(mut j) = world.get_mut::<F15>(e) {
        j.is_retiring = true;
        j.move_position = v3(10000.0, DEFAULT_ALTITUDE, 10000.0);
    }
}

/// `rsf.call` on an F15: `RetireToSunset`.
pub fn scenario_call(world: &mut World, e: Entity, method: &str) -> bool {
    if method != "RetireToSunset" || world.get::<F15>(e).is_none() {
        return false;
    }
    retire_to_sunset(world, e);
    true
}

fn height(world: &World, p: PVec3) -> f32 {
    world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(p.x, p.z))
}

/// port: F15.GetDesiredAltitude — the mean of six heights (here, 200 m ahead and 50 m around
/// that) plus the default altitude; Mono sums them wide.
#[crate::probe::hit]
fn desired_altitude(world: &World, j: &F15) -> f32 {
    let ahead = j.pos + rotate(j.rot, FORWARD) * 200.0;
    let fwd50 = v3(0.0, 0.0, 50.0);
    let right50 = RIGHT * 50.0;
    let pts = [j.pos, ahead, ahead + right50, ahead - right50, ahead + fwd50, ahead - fwd50];
    let sum: f64 = pts.iter().map(|&p| f64::from(height(world, p))).sum();
    (sum / 6.0 + f64::from(DEFAULT_ALTITUDE)) as f32
}

/// port: F15.PickNewPatrolPoint
#[crate::probe::hit]
fn pick_new_patrol_point(world: &mut World, j: &mut F15) {
    let mut p = super::ch47::path::random_patrol_point(world, &mut j.visited);
    p.y = height(world, p) + DEFAULT_ALTITUDE;
    j.move_position = p;
}

/// Each frame before `Update`, per fixed step due: every F15 in net id order.
pub fn fixed_update(world: &mut World) {
    crate::clocks::fixed::each_step(world, |world, _| {
        let mut all: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &F15), (), _>(world, |q, w| q.iter(w).map(|(e, n, _)| (n.id.0, e)).collect());
        all.sort_unstable();
        for (_, e) in all {
            let Some(mut j) = world.get::<F15>(e).cloned() else { continue };
            step(world, e, &mut j);
            write_pose(world, e, &j);
            world.entity_mut(e).insert(j);
        }
    });
}

/// port: F15.FixedUpdate
#[crate::probe::hit]
fn step(world: &mut World, e: Entity, j: &mut F15) {
    if j.is_retiring && !j.destroying && distance(j.pos, PVec3::ZERO) > 4900.0 {
        j.destroying = true;
        timer(world, e, Timer::DelayedDestroy, 0.0);
    }
    if j.destroying {
        return;
    }
    j.altitude = lerp_exact(j.altitude, desired_altitude(world, j), FIXED_DT * 0.25);
    if distance_2d(j.move_position, j.pos) < 10.0 {
        pick_new_patrol_point(world, j);
        j.block_turning_for = 6.0;
    }
    j.block_turning_for -= FIXED_DT;
    let blocked = j.block_turning_for > 0.0;
    j.move_position.y = j.altitude;
    let forward = rotate(j.rot, FORWARD);
    let mut dir = normalized_v(j.move_position - j.pos);
    if blocked {
        let mut p = j.pos;
        p.y = j.altitude;
        let level = rotate(crate::math::rot::look_rotation_forced_up(forward, UP), FORWARD);
        dir = normalized_v(p + level * 2000.0 - j.pos);
    }
    let turned = lerp_v(forward, dir, FIXED_DT * TURN_RATE);
    j.rot = store(look_rotation(turned, UP));
    let right = rotate(j.rot, RIGHT);
    let (r, l) = (dot_v(right, dir) > 0.55, dot_v(-right, dir) > 0.55);
    for (f, on) in [(RESERVED1, r), (RESERVED2, l)] {
        if has_flag(world, e, f) != on {
            set_flag(world, e, f, on);
        }
    }
    j.turn_seconds = if r || l { j.turn_seconds + FIXED_DT } else { 0.0 };
    if j.turn_seconds > 10.0 {
        j.turn_seconds = 0.0;
        j.block_turning_for = 8.0;
    }
    j.pos = j.pos + rotate(j.rot, FORWARD) * SPEED * FIXED_DT;
}

/// The jet's pose into its transform, marked for the position tick. `rot` is already stored
/// (re-storing isn't idempotent).
fn write_pose(world: &mut World, e: Entity, j: &F15) {
    let stored = StoredRotation { q: j.rot, euler: crate::math::unity::euler_angles(j.rot).into() };
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = j.pos.into();
        tf.rotation = stored.euler;
    }
    if let Some(mut t) = world.get_mut::<PositionTick>(e) {
        t.changed = true;
    }
    world.entity_mut(e).insert(stored);
}

/// `rsf.dumpev`'s extra tokens: `movePosition altitude blockTurningFor turnSeconds isRetiring`.
pub fn dump_tokens(j: &F15) -> String {
    let b = |v: f32| format!("0x{:08x}", v.to_bits());
    let m = j.move_position;
    format!("{} {} {} {} {} {} {}", b(m.x), b(m.y), b(m.z), b(j.altitude), b(j.block_turning_for), b(j.turn_seconds), if j.is_retiring { "True" } else { "False" })
}
