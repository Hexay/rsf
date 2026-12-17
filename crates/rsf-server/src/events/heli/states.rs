//! PatrolHelicopterAI's state machine: `ExitCurrentState` → `State_X_Leave`, `State_X_Enter`,
//! and `AIThink`'s `State_X_Think` with the realtime passed since the last think.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::flight::{at_destination, distance, distance_2d, set_target_destination, throttle_for_distance};
use super::{PatrolHeli, State, places, realtime, strafe};
use crate::math::mathf;
use crate::math::unity;

const RETIRE: &str = "PatrolHelicopterAI.Retire";
/// `GetPlaneHeight`
const PLANE_HEIGHT: f32 = 50.0;

/// port: PatrolHelicopterAI.ExitCurrentState — not while retiring or dying.
#[crate::probe::hit]
pub fn exit_current_state(world: &mut World, h: &mut PatrolHeli) {
    if h.is_retiring || h.is_dead {
        return;
    }
    on_current_state_exit(world, h);
    h.state = State::Idle;
}

/// port: PatrolHelicopterAI.OnCurrentStateExit — Move (and Death's default) leave nothing.
#[crate::probe::hit]
fn on_current_state_exit(world: &mut World, h: &mut PatrolHeli) {
    match h.state {
        State::Orbit => orbit_leave(h),
        State::Strafe => strafe::strafe_leave(world, h),
        State::OrbitStrafe => strafe::orbit_strafe_leave(world, h),
        State::Flee => super::flee::flee_leave(world, h),
        State::Idle => crate::emit::live::hooks::heli_idle_leave(world),
        State::Patrol => crate::emit::live::hooks::heli_patrol_leave(world),
        State::Move => move_leave(),
        State::Death => {}
    }
}

/// port: PatrolHelicopterAI.State_Move_Leave — empty in vanilla.
#[crate::probe::hit]
fn move_leave() {}

/// port: PatrolHelicopterAI.State_Idle_Enter
#[crate::probe::hit]
fn idle_enter(h: &mut PatrolHeli) {
    h.state = State::Idle;
}

/// port: PatrolHelicopterAI.GetTime
#[crate::probe::hit]
fn get_time(world: &World) -> f32 {
    realtime(world)
}

/// port: PatrolHelicopterAI.SetInitialDestination — spawn offshore on the water, then move to
/// 45 m over `dest`.
#[crate::probe::hit]
pub fn set_initial_destination(world: &mut World, h: &mut PatrolHeli, dest: PVec3, map_scale_distance: f32) {
    h.has_interest_zone = true;
    h.interest_zone_origin = dest;
    let mut v = places::random_point_offshore(world);
    // WaterLevel.GetWaterSurface(waves: false, volumes: false): the calm ocean
    v.y = rsf_physics::water::OCEAN_LEVEL;
    if map_scale_distance == 0.0 {
        v = h.interest_zone_origin + v3(0.0, 10.0, 0.0);
    }
    h.pos = v;
    exit_current_state(world, h);
    move_enter(world, h, v3(dest.x, dest.y + 45.0, dest.z));
}

/// port: PatrolHelicopterAI.Retire — DestroyMe in 240 s, off to 20 world sizes out at 200 m.
#[crate::probe::hit]
pub fn retire(world: &mut World, h: &mut PatrolHeli, e: Entity) {
    if h.is_retiring {
        return;
    }
    crate::entity::invoke_lockstep::invoke(world, e, crate::entity::invoke::Invoke::Event(crate::events::Timer::HeliDestroy), 240.0);
    let x = world.resource::<crate::world::WorldInfo>().height.size();
    let [rx, _, rz] = crate::rand::vector3_range(world, RETIRE, -1.0, 1.0);
    let n = unity::normalized_v(v3(rx, 0.0, rz)) * (x * 20.0);
    exit_current_state(world, h);
    h.is_retiring = true;
    move_enter(world, h, v3(n.x, 200.0, n.z));
}

/// port: PatrolHelicopterAI.AIThink
#[crate::probe::hit]
pub fn think(world: &mut World, e: Entity, h: &mut PatrolHeli) {
    let time = get_time(world);
    let passed = time - h.last_think_time;
    h.last_think_time = time;
    match h.state {
        State::Move => move_think(world, h),
        State::Flee => update_move(world, h),
        State::Orbit => orbit_think(world, h, passed),
        State::Patrol => patrol_think(world, h),
        State::Strafe => strafe::strafe_think(world, e, h),
        State::OrbitStrafe => strafe::orbit_strafe_think(world, e, h, passed),
        State::Death => h.natural_death = super::death::death_think(world, h),
        State::Idle => idle_think(world, h),
    }
}

/// port: PatrolHelicopterAI.State_Idle_Think
#[crate::probe::hit]
fn idle_think(world: &mut World, h: &mut PatrolHeli) {
    exit_current_state(world, h);
    patrol_enter(world, h);
}

/// port: PatrolHelicopterAI.State_Move_Think
#[crate::probe::hit]
fn move_think(world: &mut World, h: &mut PatrolHeli) {
    update_move(world, h);
}

/// port: PatrolHelicopterAI.State_Move_Enter → TryMove
#[crate::probe::hit]
pub fn move_enter(world: &mut World, h: &mut PatrolHeli, to: PVec3) {
    h.state = State::Move;
    super::flee::try_move(world, h, to);
}

/// port: PatrolHelicopterAI.UpdateMove (Move/Flee think) — idle on arrival.
#[crate::probe::hit]
fn update_move(world: &mut World, h: &mut PatrolHeli) {
    h.target_throttle_speed = throttle_for_distance(distance(h.pos, h.destination));
    if at_destination(h) {
        exit_current_state(world, h);
        idle_enter(h);
    }
}

/// port: PatrolHelicopterAI.State_Patrol_Enter
#[crate::probe::hit]
pub fn patrol_enter(world: &mut World, h: &mut PatrolHeli) {
    h.state = State::Patrol;
    let dest = places::random_patrol_destination(world, h);
    set_target_destination(world, h, dest, 10.0, 30.0);
    h.interest_zone_origin = dest;
    h.arrival_time = 0.0;
}

/// port: PatrolHelicopterAI.State_Patrol_Think — half throttle until 25 m out, orbit on arrival;
/// no targets: the interest zone follows the heli; else it orbits the target in the top danger zone.
#[crate::probe::hit]
fn patrol_think(world: &mut World, h: &mut PatrolHeli) {
    let num = distance_2d(h.pos, h.destination);
    h.target_throttle_speed = if num <= 25.0 { throttle_for_distance(num) } else { 0.5 };
    if at_destination(h) && h.arrival_time == 0.0 {
        h.arrival_time = realtime(world);
        exit_current_state(world, h);
        h.max_orbit_duration = 20.0;
        orbit_enter(world, h, 75.0);
    }
    if h.targets.is_empty() {
        h.interest_zone_origin = h.pos;
    } else if let Some(v) = super::zones::find_target_with_zones(world, h) {
        // OrbitInterestZone
        h.interest_zone_origin = v;
        exit_current_state(world, h);
        h.max_orbit_duration = 10.0;
        orbit_enter(world, h, 80.0);
    }
}

/// port: PatrolHelicopterAI.State_Orbit_Think — `OrbitUpdate`'s defaults.
#[crate::probe::hit]
fn orbit_think(world: &mut World, h: &mut PatrolHeli, time_passed: f32) {
    orbit_update(world, h, time_passed, 1.0, true);
}

/// port: PatrolHelicopterAI.State_Orbit_Enter
#[crate::probe::hit]
pub(super) fn orbit_enter(world: &mut World, h: &mut PatrolHeli, distance: f32) {
    h.state = State::Orbit;
    orbit_init(world, h, distance, 0.0);
}

/// port: PatrolHelicopterAI.State_Orbit_Leave
#[crate::probe::hit]
fn orbit_leave(h: &mut PatrolHeli) {
    h.breaking_orbit = false;
    h.has_entered_orbit = false;
    h.current_orbit_time = 0.0;
    clear_aim_target(h);
}

/// port: PatrolHelicopterAI.ClearAimTarget
#[crate::probe::hit]
pub(super) fn clear_aim_target(h: &mut PatrolHeli) {
    h.has_aim_target = false;
    h.aim_target = PVec3::ZERO;
}

/// port: PatrolHelicopterAI.GetOrbitPosition
#[crate::probe::hit]
fn orbit_position(h: &PatrolHeli, rate: f32) -> PVec3 {
    let sin = f64::from(rate).sin() as f32;
    let cos = f64::from(rate).cos() as f32;
    let off = v3(sin * h.current_orbit_distance, 0.0, cos * h.current_orbit_distance);
    let r = h.interest_zone_origin + off;
    v3(r.x, mathf::max(h.interest_zone_origin.y, PLANE_HEIGHT), r.z)
}

/// port: PatrolHelicopterAI.OrbitInit
#[crate::probe::hit]
pub(super) fn orbit_init(world: &mut World, h: &mut PatrolHeli, orbit_distance: f32, min_dist_facing: f32) {
    h.orbit_points_reached = 0;
    h.breaking_orbit = false;
    h.has_entered_orbit = false;
    h.orbit_start_time = realtime(world);
    let v = h.pos - h.interest_zone_origin;
    h.current_orbit_time = f64::from(v.x).atan2(f64::from(v.z)) as f32;
    h.current_orbit_distance = orbit_distance;
    clear_aim_target(h);
    let num = distance_2d(h.pos, h.interest_zone_origin);
    if num > orbit_distance && num < 120.0 {
        h.current_orbit_distance = num;
    }
    let p = orbit_position(h, h.current_orbit_time);
    set_target_destination(world, h, p, 20.0, min_dist_facing);
}

/// port: PatrolHelicopterAI.OrbitUpdate — circle at half speed; break off after 15 points
/// without targets, or after the orbit's time.
#[crate::probe::hit]
pub(super) fn orbit_update(world: &mut World, h: &mut PatrolHeli, passed: f32, min_dist_facing: f32, can_break: bool) {
    if h.breaking_orbit {
        if at_destination(h) {
            exit_current_state(world, h);
            idle_enter(h);
        }
    } else {
        if distance_2d(h.pos, h.destination) > 15.0 {
            return;
        }
        h.orbit_points_reached += 1;
        if !h.has_entered_orbit {
            h.has_entered_orbit = true;
            h.orbit_start_time = realtime(world);
        }
        if h.targets.is_empty() && !h.is_retiring && can_break && h.orbit_points_reached > 15 {
            return start_break_orbit(world, h);
        }
        let max_speed = world.resource::<super::data::HeliData>().params.max_speed;
        let num = (f64::from(std::f32::consts::PI) * 2.0 * f64::from(h.current_orbit_distance)) as f32;
        let num2 = 0.5 * max_speed;
        let num3 = num / num2;
        h.current_orbit_time = (f64::from(h.current_orbit_time) + f64::from(passed) / f64::from(num3)) as f32;
        let p = orbit_position(h, h.current_orbit_time * 30.0);
        clear_aim_target(h);
        set_target_destination(world, h, p, 2.0, min_dist_facing);
        h.target_throttle_speed = 0.5;
    }
    if f64::from(realtime(world)) - f64::from(h.orbit_start_time) > f64::from(h.max_orbit_duration) && !h.breaking_orbit && can_break {
        start_break_orbit(world, h);
    }
}

/// port: PatrolHelicopterAI.StartBreakOrbit — 75 m ahead.
#[crate::probe::hit]
fn start_break_orbit(world: &mut World, h: &mut PatrolHeli) {
    h.breaking_orbit = true;
    let ahead = h.pos + unity::rotate(h.rot, unity::FORWARD) * 75.0;
    let p = places::appropriate_position(world, ahead, 50.0, 60.0);
    set_target_destination(world, h, p, 15.0, 0.0);
}
