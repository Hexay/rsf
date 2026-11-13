//! CH47AIBrain on BaseAIBrain's state machine: `Think` each fixed step (`AIThinkMode.FixedUpdate`),
//! the current state's `StateThink`, then — when it `CanLeave` — the highest `GetWeight` of the
//! states in `AddStates` order (ties keep the first) is switched to. No `UseAIDesign`, no senses.
//! The airfield call terminal never exists here (`AirfieldCallChinookTerminal.isActive` false).
//! The states' callbacks: `states`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::Ch47;
use super::states;
use crate::events::heli::flight::distance_2d;
use crate::math::mathf::inverse_lerp_exact;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Patrol,
    Orbit,
    Egress,
    DropCrate,
    Land,
}

/// `AddStates` order (the `states` dictionary's).
pub const ORDER: [State; 6] = [State::Idle, State::Patrol, State::Orbit, State::Egress, State::DropCrate, State::Land];

impl State {
    /// `AIState` value.
    pub fn id(self) -> i32 {
        match self {
            Self::Idle => 1,
            Self::Patrol => 8,
            Self::Orbit => 9,
            Self::Egress => 10,
            Self::Land => 11,
            Self::DropCrate => 12,
        }
    }

    pub(super) fn index(self) -> usize {
        ORDER.iter().position(|&s| s == self).unwrap_or(0)
    }
}

/// A `BasicAIState`'s timers.
#[derive(Debug, Clone, Copy, Default)]
pub struct Times {
    pub in_state: f32,
    pub last_exit: f32,
}

#[derive(Debug, Clone)]
pub struct Brain {
    pub current: Option<State>,
    pub mip: PVec3,
    pub age: f32,
    pub times: [Times; 6],
    /// DropCrate's `nextDropTime`.
    pub next_drop: f32,
    /// EgressState's `killing`, `egressAltitueAchieved`.
    pub killing: bool,
    pub egress_alt: bool,
    /// LandState's fields.
    pub landed_for: f32,
    pub last_land: f32,
    pub landing_height: f32,
    pub next_dismount: f32,
    /// CH47PathFinder's `visitedPatrolPoints`.
    pub visited: Vec<PVec3>,
}

impl Default for Brain {
    fn default() -> Self {
        Self {
            current: None,
            mip: PVec3::ZERO,
            age: 0.0,
            times: [Times::default(); 6],
            next_drop: 0.0,
            killing: false,
            egress_alt: false,
            landed_for: 0.0,
            last_land: 0.0,
            landing_height: 20.0,
            next_dismount: 0.0,
            visited: Vec::new(),
        }
    }
}

pub(super) const UP: PVec3 = v3(0.0, 1.0, 0.0);

pub(super) fn time(world: &World) -> f32 {
    crate::determinism::start::time(world)
}

pub(super) fn wide(v: f32) -> f64 {
    f64::from(v)
}

fn in_state(h: &Ch47, s: State) -> bool {
    h.brain.current == Some(s)
}

pub(super) fn time_in(h: &Ch47, s: State) -> f32 {
    h.brain.times[s.index()].in_state
}

/// port: BaseAIBrain.Think (CH47AIBrain.FixedUpdate's, `delta` = fixedDeltaTime).
#[crate::probe::hit]
pub fn think(world: &mut World, e: Entity, h: &mut Ch47, delta: f32) {
    h.brain.age += delta;
    if let Some(s) = h.brain.current {
        states::think(world, e, h, s, delta);
        if !can_interrupt(world, h, s) {
            return;
        }
    }
    let mut best = (0.0f32, None);
    for s in ORDER {
        let w = weight(world, h, s);
        if w > best.0 {
            best = (w, Some(s));
        }
    }
    if let Some(s) = best.1.filter(|&s| Some(s) != h.brain.current) {
        if let Some(cur) = h.brain.current {
            states::leave(world, e, h, cur);
        }
        h.brain.current = Some(s);
        states::enter(world, e, h, s);
    }
}

/// `BasicAIState.StateThink`'s base: `TimeInState += delta`.
pub(super) fn tick(h: &mut Ch47, s: State, delta: f32) {
    h.brain.times[s.index()].in_state += delta;
}

/// `BasicAIState.StateLeave`'s base.
pub(super) fn base_leave(world: &World, h: &mut Ch47, s: State) {
    h.brain.times[s.index()] = Times { in_state: 0.0, last_exit: time(world) };
}

/// port: CH47AIBrain states' CanInterrupt (= CanLeave).
#[crate::probe::hit]
fn can_interrupt(world: &World, h: &Ch47, s: State) -> bool {
    match s {
        State::DropCrate => !can_drop(world, h),
        State::Egress => false,
        State::Patrol => at_patrol_destination(h),
        _ => true,
    }
}

/// port: CH47AIBrain.DropCrate.CanDrop
#[crate::probe::hit]
pub(super) fn can_drop(world: &World, h: &Ch47) -> bool {
    time(world) > h.brain.next_drop && h.num_crates > 0
}

/// port: CH47AIBrain.PatrolState.AtPatrolDestination
#[crate::probe::hit]
fn at_patrol_destination(h: &Ch47) -> bool {
    distance_2d(h.brain.mip, h.pos) < 75.0
}

/// port: CH47AIBrain states' GetWeight
#[crate::probe::hit]
fn weight(world: &World, h: &Ch47, s: State) -> f32 {
    let now = time(world);
    match s {
        State::Idle => 0.1,
        State::Patrol if in_state(h, s) => {
            if at_patrol_destination(h) && time_in(h, s) > 2.0 { 0.0 } else { 3.0 }
        }
        State::Patrol => {
            let since = (wide(now) - wide(h.brain.times[s.index()].last_exit)) as f32;
            let num = (wide(inverse_lerp_exact(70.0, 120.0, since)) * 5.0) as f32;
            1.0 + num
        }
        State::Orbit if in_state(h, s) => (5.0 * wide(1.0 - inverse_lerp_exact(120.0, 180.0, time_in(h, s)))) as f32,
        State::Orbit => if in_state(h, State::Patrol) && at_patrol_destination(h) { 5.0 } else { 0.0 },
        State::Egress => if (h.num_crates <= 0 && !h.should_land) || h.brain.age > 1800.0 { 10000.0 } else { 0.0 },
        State::DropCrate => drop_weight(world, h),
        State::Land => {
            if !h.should_land {
                return 0.0;
            }
            let since = (wide(now) - wide(h.brain.last_land)) as f32;
            if in_state(h, s) && h.brain.landed_for < 12.0 {
                1000.0
            } else if !in_state(h, s) && since > 10.0 {
                9000.0
            } else {
                0.0
            }
        }
    }
}

fn drop_weight(world: &World, h: &Ch47) -> f32 {
    if !can_drop(world, h) {
        return 0.0;
    }
    if in_state(h, State::DropCrate) {
        return 10000.0;
    }
    if !in_state(h, State::Orbit) || time_in(h, State::Orbit) <= 60.0 {
        return 0.0;
    }
    match closest_drop_zone(world, h.brain.mip) {
        Some(z) if distance_2d(z, h.brain.mip) < 200.0 => (1000.0 * wide(inverse_lerp_exact(300.0, 600.0, h.brain.age))) as f32,
        _ => 0.0,
    }
}

/// port: CH47DropZone.GetClosest (2D, first of equals)
#[crate::probe::hit]
pub(super) fn closest_drop_zone(world: &World, pos: PVec3) -> Option<PVec3> {
    let zones = &world.resource::<super::data::Ch47Data>().drop_zones;
    zones.iter().fold((f32::INFINITY, None), |(d, b), &z| {
        let n = distance_2d(pos, z);
        if n < d { (n, Some(z)) } else { (d, b) }
    }).1
}

/// port: CH47LandingZone.GetClosest (2D, first of equals)
#[crate::probe::hit]
pub(super) fn closest_landing_zone(world: &World, pos: PVec3) -> Option<super::data::LandingZone> {
    let zones = &world.resource::<super::data::Ch47Data>().landing_zones;
    zones.iter().fold((f32::INFINITY, None), |(d, b), z| {
        let n = distance_2d(pos, z.position);
        if n < d { (n, Some(*z)) } else { (d, b) }
    }).1
}
