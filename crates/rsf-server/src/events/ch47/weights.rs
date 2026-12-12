//! CH47AIBrain's states' GetWeight / CanInterrupt and the airfield-call checks they read.

use bevy_ecs::prelude::*;

use super::Ch47;
use super::brain::{State, closest_drop_zone, time, time_in, wide};
use super::data::Ch47Data;
use crate::events::heli::flight::distance_2d;
use crate::math::mathf::inverse_lerp_exact;

/// `AirfieldCallChinookTerminal`'s statics. No terminal is spawned here, so `active` stays false.
#[derive(Debug, Clone, Copy, Default)]
pub struct AirfieldCall {
    pub active: bool,
    pub selected: Option<Entity>,
    /// `selectedChinookDropZone`: an index into `Ch47Data::drop_zones`.
    pub drop_zone: Option<usize>,
}

fn airfield(world: &World) -> AirfieldCall {
    world.get_resource::<Ch47Data>().map(|d| d.airfield).unwrap_or_default()
}

fn in_state(h: &Ch47, s: State) -> bool {
    h.brain.current == Some(s)
}

fn airfield_call_open(world: &World) -> bool {
    let a = airfield(world);
    a.active && a.selected.is_none() && a.drop_zone.is_some()
}

/// port: CH47AIBrain.DropCrate.ActiveAirfieldCall
#[crate::probe::hit(host = true)]
pub fn active_airfield_call(world: &World) -> bool {
    airfield_call_open(world)
}

/// port: CH47AIBrain.PatrolState.ActiveAirfieldCall
#[crate::probe::hit(host = true)]
fn patrol_active_airfield_call(world: &World) -> bool {
    airfield_call_open(world)
}

/// port: CH47AIBrain.DropCrate.IsRespondingToAirfieldCall
#[crate::probe::hit(host = true)]
pub fn is_responding_to_airfield_call(world: &World, heli: Entity) -> bool {
    let a = airfield(world);
    a.active && a.selected == Some(heli) && a.drop_zone.is_some()
}

/// port: CH47AIBrain.DropCrate.CanDrop
#[crate::probe::hit]
pub fn can_drop(world: &World, e: Entity, h: &Ch47) -> bool {
    (time(world) > h.brain.next_drop || is_responding_to_airfield_call(world, e)) && h.num_crates > 0
}

/// port: CH47AIBrain.PatrolState.AtPatrolDestination
#[crate::probe::hit]
pub fn at_patrol_destination(h: &Ch47) -> bool {
    distance_2d(h.brain.mip, h.pos) < 75.0
}

/// The current state's CanInterrupt (BasicAIState.CanLeave).
pub(super) fn can_interrupt(world: &World, e: Entity, h: &Ch47, s: State) -> bool {
    match s {
        State::DropCrate => drop_crate_can_interrupt(world, e, h),
        State::Egress => egress_can_interrupt(),
        State::Patrol => patrol_can_interrupt(world, h),
        State::Land => land_can_interrupt(),
        State::Idle | State::Orbit => true,
    }
}

/// port: CH47AIBrain.DropCrate.CanInterrupt
#[crate::probe::hit]
pub fn drop_crate_can_interrupt(world: &World, e: Entity, h: &Ch47) -> bool {
    !can_drop(world, e, h)
}

/// port: CH47AIBrain.EgressState.CanInterrupt
#[crate::probe::hit(host = true)]
pub fn egress_can_interrupt() -> bool {
    false
}

/// port: CH47AIBrain.PatrolState.CanInterrupt
#[crate::probe::hit]
pub fn patrol_can_interrupt(world: &World, h: &Ch47) -> bool {
    if !at_patrol_destination(h) {
        return patrol_active_airfield_call(world);
    }
    true
}

/// port: CH47AIBrain.LandState.CanInterrupt
#[crate::probe::hit(host = true)]
pub fn land_can_interrupt() -> bool {
    true
}

/// A state's GetWeight.
pub(super) fn weight(world: &World, e: Entity, h: &Ch47, s: State) -> f32 {
    match s {
        State::Idle => idle_weight(),
        State::Patrol => patrol_weight(world, h),
        State::Orbit => orbit_weight(h),
        State::Egress => egress_weight(h),
        State::DropCrate => drop_crate_weight(world, e, h),
        State::Land => land_weight(world, h),
    }
}

/// port: CH47AIBrain.IdleState.GetWeight
#[crate::probe::hit(host = true)]
pub fn idle_weight() -> f32 {
    0.1
}

/// port: CH47AIBrain.PatrolState.GetWeight
#[crate::probe::hit]
pub fn patrol_weight(world: &World, h: &Ch47) -> f32 {
    let s = State::Patrol;
    if in_state(h, s) {
        if at_patrol_destination(h) && time_in(h, s) > 2.0 {
            return 0.0;
        }
        return 3.0;
    }
    let since = (wide(time(world)) - wide(h.brain.times[s.index()].last_exit)) as f32;
    let num = (wide(inverse_lerp_exact(70.0, 120.0, since)) * 5.0) as f32;
    1.0 + num
}

/// port: CH47AIBrain.OrbitState.GetWeight
#[crate::probe::hit]
pub fn orbit_weight(h: &Ch47) -> f32 {
    let s = State::Orbit;
    if in_state(h, s) {
        return (5.0 * wide(1.0 - inverse_lerp_exact(120.0, 180.0, time_in(h, s)))) as f32;
    }
    if in_state(h, State::Patrol) && at_patrol_destination(h) {
        return 5.0;
    }
    0.0
}

/// port: CH47AIBrain.EgressState.GetWeight
#[crate::probe::hit]
pub fn egress_weight(h: &Ch47) -> f32 {
    if h.num_crates <= 0 && !h.should_land {
        return 10000.0;
    }
    if h.brain.age > 1800.0 { 10000.0 } else { 0.0 }
}

/// port: CH47AIBrain.DropCrate.GetWeight
#[crate::probe::hit]
pub fn drop_crate_weight(world: &World, e: Entity, h: &Ch47) -> f32 {
    if !can_drop(world, e, h) {
        return 0.0;
    }
    if in_state(h, State::DropCrate) {
        return 10000.0;
    }
    if active_airfield_call(world) {
        return 10000.0;
    }
    if in_state(h, State::Orbit)
        && time_in(h, State::Orbit) > 60.0
        && let Some(z) = closest_drop_zone(world, h.brain.mip)
        && distance_2d(z, h.brain.mip) < 200.0
    {
        return (1000.0 * wide(inverse_lerp_exact(300.0, 600.0, h.brain.age))) as f32;
    }
    0.0
}

/// port: CH47AIBrain.LandState.GetWeight
#[crate::probe::hit]
pub fn land_weight(world: &World, h: &Ch47) -> f32 {
    if !h.should_land {
        return 0.0;
    }
    let s = State::Land;
    let num = (wide(time(world)) - wide(h.brain.last_land)) as f32;
    if in_state(h, s) && h.brain.landed_for < 12.0 {
        return 1000.0;
    }
    if !in_state(h, s) && num > 10.0 {
        return 9000.0;
    }
    0.0
}
