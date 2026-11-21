//! Fleeing a no-go zone (`NoGoZoneAdded` → `State_Flee_*`): flares, 130 m toward the nearest
//! crash-site monument (else a random way) at 50 m with the flee map marker, then patrols restricted
//! to 65–130 m hops for 240 s.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::flight::{distance, set_target_destination, throttle_for_distance};
use super::states::exit_current_state;
use super::{PatrolHeli, State, places};
use crate::math::unity;

const FLEE: &str = "PatrolHelicopterAI.State_Flee_Enter";

/// port: PatrolHelicopterAI.NoGoZoneAdded — targets dropped, then flee (the zone is outside any
/// crash-site monument: `UpdateNoGoZones` checked).
#[crate::probe::hit]
pub fn no_go_zone_added(world: &mut World, e: Entity, h: &mut PatrolHeli) {
    h.targets.clear();
    exit_current_state(world, h);
    flee_enter(world, e, h);
}

/// port: PatrolHelicopterAI.TryMove
#[crate::probe::hit]
pub fn try_move(world: &World, h: &mut PatrolHeli, to: PVec3) {
    h.destination_min_dist = 10.0;
    set_target_destination(world, h, to, 5.0, 30.0);
    h.target_throttle_speed = throttle_for_distance(distance(h.pos, h.destination));
}

/// port: PatrolHelicopterAI.State_Flee_Enter
#[crate::probe::hit]
pub fn flee_enter(world: &mut World, e: Entity, h: &mut PatrolHeli) {
    h.state = State::Flee;
    do_flare(world, e);
    h.restricted_patrol_size = true;
    h.restricted_since = crate::determinism::start::time(world);
    let mut n = match places::close_monument(world, h.pos, f32::INFINITY) {
        Some(m) => unity::normalized_v(m - h.pos),
        None => {
            let (x, y) = crate::rand::inside_unit_circle(world, FLEE);
            unity::normalized_v(v3(x, 0.0, y))
        }
    };
    n.y = 0.0;
    let mut to = h.pos + n * 130.0;
    to.y = 50.0;
    try_move(world, h, to);
    create_flee_marker(world, e, h, to);
}

/// port: PatrolHelicopterAI.State_Flee_Leave → PatrolHelicopter.DestroyFleeMarker
#[crate::probe::hit]
pub fn flee_leave(world: &mut World, h: &mut PatrolHeli) {
    if let Some(m) = h.flee_marker.take().filter(|&m| world.get_entity(m).is_ok()) {
        crate::entity::kill::kill(world, m);
    }
}

/// port: PatrolHelicopter.CreateFleeMarker
#[crate::probe::hit]
fn create_flee_marker(world: &mut World, e: Entity, h: &mut PatrolHeli, at: PVec3) {
    flee_leave(world, h);
    let path = super::super::raw_field(world, e, "fleeMapMarkerEntityPrefab").and_then(|v| v.as_str().map(str::to_owned));
    h.flee_marker = path.and_then(|p| super::super::spawn(world, &p, at.into()));
}

/// port: PatrolHelicopter.DoFlare — OnFire for `flareDuration` (no seeker targets here).
#[crate::probe::hit]
pub fn do_flare(world: &mut World, e: Entity) {
    crate::base::flags::set(world, e, crate::base::flags::ON_FIRE, true);
    let d = super::super::raw_field(world, e, "flareDuration").and_then(|v| v.as_f64()).map_or(5.0, |x| x as f32);
    crate::entity::invoke_lockstep::invoke(world, e, crate::entity::invoke::Invoke::Event(super::super::Timer::HeliClearFlares), d);
}

/// port: PatrolHelicopter.ClearFlares
#[crate::probe::hit]
pub fn clear_flares(world: &mut World, e: Entity) {
    crate::base::flags::set(world, e, crate::base::flags::ON_FIRE, false);
}
