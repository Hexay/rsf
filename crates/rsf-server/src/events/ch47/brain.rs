//! CH47AIBrain on BaseAIBrain's state machine: `Think` each fixed step (`AIThinkMode.FixedUpdate`),
//! the current state's `StateThink`, then — when it `CanLeave` — the highest `GetWeight` of the
//! states in `AddStates` order (ties keep the first) is switched to. No `UseAIDesign`, no senses.
//! The states' callbacks: `states`; their weights and CanInterrupt: `weights`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::Ch47;
use super::states;
use super::weights;
use crate::events::heli::flight::distance_2d;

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

/// port: CH47AIBrain.AddStates — base's empty `states`, then the six, in [`ORDER`].
#[crate::probe::hit]
pub fn add_states() -> [State; 6] {
    ORDER
}

/// port: CH47AIBrain.InitializeAI — BaseAIBrain's (no `UseAIDesign`; `HasBrain` and the brain
/// query are implicit), `ThinkMode.FixedUpdate` (`flight::brain_fixed_update`), a fresh
/// `CH47PathFinder` (`visited`), and the states' timers.
#[crate::probe::hit]
pub fn initialize_ai() -> Brain {
    Brain { times: add_states().map(|_| Times::default()), visited: Vec::new(), ..Brain::default() }
}

pub(super) const UP: PVec3 = v3(0.0, 1.0, 0.0);

pub(super) fn time(world: &World) -> f32 {
    crate::determinism::start::time(world)
}

pub(super) fn wide(v: f32) -> f64 {
    f64::from(v)
}

pub(super) fn time_in(h: &Ch47, s: State) -> f32 {
    h.brain.times[s.index()].in_state
}

/// port: BaseAIBrain.Think (CH47AIBrain.FixedUpdate's, `delta` = fixedDeltaTime).
#[crate::probe::hit]
pub fn think(world: &mut World, e: Entity, h: &mut Ch47, delta: f32) {
    let _host = crate::probe::host_scope(crate::probe::ent(world, e));
    if !crate::npc::ai_think(world) {
        return;
    }
    h.brain.age += delta;
    if let Some(s) = h.brain.current {
        states::think(world, e, h, s, delta);
        if !weights::can_interrupt(world, e, h, s) {
            return;
        }
    }
    let mut best = (0.0f32, None);
    for s in ORDER {
        let w = weights::weight(world, e, h, s);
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
