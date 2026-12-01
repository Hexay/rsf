//! CH47AIBrain's states' StateEnter / StateLeave / StateThink (`brain` picks the state).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::Ch47;
use super::brain::{State, UP, base_leave, closest_drop_zone, closest_landing_zone, tick, time, time_in, wide};
use super::weights::{active_airfield_call, can_drop};
use crate::events::heli::flight::distance_2d;
use crate::math::unity::{dot_v, magnitude, normalized_v};

/// The states' StateEnter.
pub(super) fn enter(world: &mut World, e: Entity, h: &mut Ch47, s: State) {
    let now = time(world);
    match s {
        State::Idle => h.move_target = h.pos + normalized_v(h.vel) * 10.0,
        State::Patrol => {
            h.brain.times[s.index()].in_state = 0.0;
            h.brain.mip = super::path::random_patrol_point(world, &mut h.brain.visited);
            return;
        }
        State::Orbit => {
            h.aim_override = true;
            super::crew::initiate_anger(world, e);
        }
        State::Egress => egress_enter(h),
        State::DropCrate => {
            super::crew::set_drop_door(world, e, true);
            h.aim_override = false;
            let mut zone = closest_drop_zone(world, h.pos);
            if active_airfield_call(world) {
                zone = select_airfield_zone(world, e);
            }
            let Some(z) = zone else {
                // vanilla throws on the missing zone after this
                h.brain.next_drop = now + 60.0;
                return;
            };
            h.brain.mip = z;
            h.move_target = z;
        }
        State::Land => land_enter(h),
    }
    h.brain.times[s.index()].in_state = 0.0;
}

/// port: CH47AIBrain.EgressState.StateEnter (before `base.StateEnter`, the caller's) — facing
/// override off, the egress point as interest point and move target.
#[crate::probe::hit]
fn egress_enter(h: &mut Ch47) {
    h.aim_override = false;
    h.brain.mip = egress_point(h);
    h.move_target = h.brain.mip;
}

/// port: CH47AIBrain.LandState.StateEnter (before `base.StateEnter`, the caller's)
#[crate::probe::hit]
fn land_enter(h: &mut Ch47) {
    h.brain.mip = h.landing_target;
    h.brain.landing_height = 15.0;
}

/// port: CH47AIBrain.LandState.StateLeave (before `base.StateLeave`, the caller's) — facing
/// override off, altitude protection on, 30 m minimum hover.
#[crate::probe::hit]
fn land_leave(h: &mut Ch47) {
    h.aim_override = false;
    h.alt_protection = true;
    h.hover_height = 30.0;
    h.brain.landed_for = 0.0;
}

/// DropCrate's airfield branch: `selectedChinook = heli`, the selected zone's position.
fn select_airfield_zone(world: &mut World, e: Entity) -> Option<PVec3> {
    let mut d = world.get_resource_mut::<super::data::Ch47Data>()?;
    d.airfield.selected = Some(e);
    d.airfield.drop_zone.and_then(|i| d.drop_zones.get(i).copied())
}

/// EgressState.StateEnter's point: 8 km off sideways (flipped to +x), at 100 m.
fn egress_point(h: &Ch47) -> PVec3 {
    let up = crate::math::unity::rotate(h.rot, UP);
    let rhs = if magnitude(h.vel) < 0.1 { crate::math::unity::rotate(h.rot, v3(0.0, 0.0, 1.0)) } else { normalized_v(h.vel) };
    let mut v = super::flight::cross(super::flight::cross(up, rhs), UP);
    if v.x <= 0.0 {
        v.x = -v.x;
        v = normalized_v(v3(v.x, 0.0, v.z));
    }
    let mut p = h.pos + v * 8000.0;
    p.y = 100.0;
    p
}

/// The states' StateLeave.
pub(super) fn leave(world: &mut World, e: Entity, h: &mut Ch47, s: State) {
    match s {
        State::Orbit => {
            h.aim_override = false;
            super::crew::cancel_anger(world, e);
        }
        State::DropCrate => {
            super::crew::set_drop_door(world, e, false);
            h.brain.next_drop = time(world) + 60.0;
        }
        State::Land => land_leave(h),
        _ => {}
    }
    base_leave(world, h, s);
}

/// The states' StateThink.
pub(super) fn think(world: &mut World, e: Entity, h: &mut Ch47, s: State, delta: f32) {
    match s {
        State::Idle => tick(h, s, delta),
        State::Patrol => {
            tick(h, s, delta);
            h.move_target = h.brain.mip;
        }
        State::Orbit => {
            orbit_think(h);
            tick(h, s, delta);
        }
        State::Egress => egress_think(world, e, h, delta),
        State::DropCrate => {
            tick(h, s, delta);
            if active_airfield_call(world)
                && let Some(z) = select_airfield_zone(world, e)
            {
                h.brain.mip = z;
                h.move_target = z;
            }
            if can_drop(world, e, h) && distance_2d(h.brain.mip, h.pos) < 5.0 && magnitude(h.vel) < 5.0 {
                super::crew::drop_crate(world, e, h);
                h.brain.next_drop = time(world) + 120.0;
                // TODO(exact): CH47DropZone.Used (`lastDropTime = 0`, no reader here) when IsRespondingToAirfieldCall
            }
        }
        State::Land => {
            tick(h, s, delta);
            super::flight::land_think(world, e, h, delta);
        }
    }
}

/// OrbitState.StateThink: 75 m out from the centre, a 0.6 sideways lead on the side it faces.
fn orbit_think(h: &mut Ch47) {
    let center = h.brain.mip;
    let dir = super::flight::direction_2d(center, h.pos);
    let side = super::flight::cross(UP, dir);
    let right = crate::math::unity::rotate(h.rot, v3(1.0, 0.0, 0.0));
    let sign = if dot_v(super::flight::cross(right, UP), side) < 0.0 { -1.0 } else { 1.0 };
    let n = normalized_v(-dir + side * sign * 0.6);
    let target = center + n * 75.0;
    h.move_target = target;
    h.aim_dir = super::flight::direction_2d(target, h.pos);
}

/// port: CH47AIBrain.EgressState.StateThink — the base tick, then: climb 100 m off a landing zone
/// first, then the egress point; past 300 s `DelayedKill` in 2 s.
#[crate::probe::hit]
fn egress_think(world: &mut World, e: Entity, h: &mut Ch47, delta: f32) {
    tick(h, State::Egress, delta);
    if h.brain.killing {
        return;
    }
    if h.pos.y < 85.0
        && !h.brain.egress_alt
        && closest_landing_zone(world, h.pos).is_some_and(|z| distance_2d(z.position, h.pos) < 20.0)
    {
        let y = (wide(super::water_or_terrain_surface(world, h.pos)) + 100.0) as f32;
        h.move_target = v3(h.pos.x, y, h.pos.z);
        return;
    }
    h.brain.egress_alt = true;
    h.move_target = h.brain.mip;
    if time_in(h, State::Egress) > 300.0 {
        super::timer(world, e, super::Timer::DelayedKill, 2.0);
        h.brain.killing = true;
    }
}
