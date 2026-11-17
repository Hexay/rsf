//! Strafe runs: `State_Strafe_*` puts 175–192.5 m between the heli and its target, turns, then
//! flies at it firing rockets (napalm when chosen) within 150 m; after it, `State_OrbitStrafe_*`
//! circles the spot firing a longer clip, or the heli moves on 120 m past it.

use bevy_ecs::prelude::*;
use rsf_physics::layers::{bit, layer};
use rsf_physics::{Vec3 as PVec3, v3};

use super::data::HeliData;
use super::flight::{UP, at_destination, at_rotation, distance, distance_2d, set_ideal_rotation, set_target_destination, yaw_rotation_to};
use super::states::{clear_aim_target, exit_current_state, move_enter, orbit_init, orbit_update, patrol_enter};
use super::targets::{can_use_napalm, live};
use super::{PatrolHeli, State, places, realtime};
use crate::math::{mathf, unity};

const START: &str = "PatrolHelicopterAI.StartStrafe";
const THINK: &str = "PatrolHelicopterAI.State_Strafe_Think";
const ORBIT_ENTER: &str = "PatrolHelicopterAI.State_OrbitStrafe_Enter";
const ROCKET: &str = "PatrolHelicopterAI.FireRocket";

fn w(x: f32) -> f64 {
    f64::from(x)
}

fn forward(h: &PatrolHeli) -> PVec3 {
    unity::rotate(h.rot, unity::FORWARD)
}

/// port: PatrolHelicopterAI.ValidRocketTarget
#[crate::probe::hit]
pub fn valid_rocket_target(world: &mut World, e: Entity, ply: Entity) -> bool {
    if let Some(answer) = crate::plugins::interact_hooks::answer(world, rsf_plugins::Hook::CanHelicopterStrafeTarget, e, ply) {
        return answer;
    }
    live(world, ply) && !crate::privilege::lookup::is_near_enemy_base(world, ply)
}

/// port: PatrolHelicopterAI.StartStrafe (State_Strafe_Enter)
#[crate::probe::hit]
pub fn strafe_enter(world: &mut World, e: Entity, h: &mut PatrolHeli, target: Entity, should_use_napalm: bool) {
    h.strafe_target = Some(target);
    h.get_out_of_strafe_distance = crate::rand::range(world, START, 13.0, 17.0);
    if can_use_napalm(world, e, h) && should_use_napalm {
        h.pass_napalm = should_use_napalm;
        h.use_napalm = true;
        h.last_napalm_time = realtime(world);
    }
    h.last_strafe_time = realtime(world);
    h.state = State::Strafe;
    refresh_target_position(world, h);
    h.num_rockets_left = 12 + crate::rand::range_int(world, START, -1, 1);
    h.last_rocket_time = 0.0;
    h.movement_locking_aiming = true;
    let off = places::random_offset(world, h.strafe_target_position, 175.0, 192.5, 50.0, 60.0);
    set_target_destination(world, h, off, 10.0, 30.0);
    let q = yaw_rotation_to(h, off);
    set_ideal_rotation(world, h, q, -1.0);
    h.putting_distance = true;
}

/// port: PatrolHelicopterAI.State_Strafe_Leave
#[crate::probe::hit]
pub fn strafe_leave(world: &World, h: &mut PatrolHeli) {
    let now = realtime(world);
    h.last_strafe_time = now;
    if h.use_napalm {
        h.last_napalm_time = now;
    }
    h.use_napalm = false;
    h.movement_locking_aiming = false;
}

/// port: PatrolHelicopterAI.RefreshTargetPosition — the ground under the target (its position
/// without one).
#[crate::probe::hit]
fn refresh_target_position(world: &World, h: &mut PatrolHeli) {
    let Some(t) = h.strafe_target.filter(|&t| live(world, t)) else { return };
    let mask = bit(layer::TERRAIN) | bit(layer::WORLD) | bit(layer::CONSTRUCTION) | bit(layer::WATER) | bit(layer::VEHICLE_LARGE);
    let pos = crate::entity::bounds::position(world, t).unwrap_or_default();
    h.strafe_target_position = places::ground_hit(world, pos, 100.0, mask).unwrap_or(pos);
}

/// port: PatrolHelicopterAI.CanSeeForStrafe — no terrain or world mesh up to 10 m short of it.
#[crate::probe::hit]
fn can_see_for_strafe(world: &World, h: &PatrolHeli, target: PVec3) -> bool {
    let num = mathf::max(distance(target, h.pos) - 10.0, 0.0);
    let dir = unity::normalized_v(target - h.pos);
    let Some(ph) = world.get_resource::<crate::physics::Physics>().filter(|_| num > 0.0) else { return true };
    let filter = rsf_physics::QueryFilter::mask(bit(layer::TERRAIN) | bit(layer::WORLD));
    ph.world.raycast(h.pos, dir, num, &filter).is_none()
}

/// The clip has rockets and the last one left more than `gap` ago.
fn rocket_ready(world: &World, h: &PatrolHeli, gap: f32) -> bool {
    h.num_rockets_left > 0 && w(realtime(world)) - w(h.last_rocket_time) > w(gap)
}

/// port: PatrolHelicopterAI.State_Strafe_Think
#[crate::probe::hit]
pub fn strafe_think(world: &mut World, e: Entity, h: &mut PatrolHeli) {
    if h.putting_distance {
        if at_destination(h) {
            refresh_target_position(world, h);
            let q = yaw_rotation_to(h, h.strafe_target_position);
            set_ideal_rotation(world, h, q, 1.2);
            if at_rotation(h) {
                h.putting_distance = false;
                h.cached_strafe_pos = h.strafe_target_position;
                set_target_destination(world, h, h.strafe_target_position + v3(0.0, 40.0, 0.0), 10.0, 30.0);
            }
        }
        return;
    }
    refresh_target_position(world, h);
    let q = yaw_rotation_to(h, h.strafe_target_position);
    set_ideal_rotation(world, h, q, -1.0);
    let num = distance_2d(h.cached_strafe_pos, h.pos);
    let gap = world.resource::<HeliData>().params.time_between_rockets;
    if num <= 150.0 && rocket_ready(world, h, gap) && can_see_for_strafe(world, h, h.strafe_target_position) {
        fire_rocket(world, e, h, h.strafe_target_position);
    }
    if num <= h.get_out_of_strafe_distance || h.num_rockets_left <= 0 {
        let orbit = crate::rand::value(world, THINK) > 0.6 && h.strafe_target.is_some_and(|t| live(world, t));
        exit_current_state(world, h);
        if orbit {
            orbit_strafe_enter(world, h);
        } else {
            move_past(world, h);
        }
    }
}

/// `State_Move_Enter(GetAppropriatePosition(strafe_target_position + forward × 120))`
fn move_past(world: &mut World, h: &mut PatrolHeli) {
    let p = places::appropriate_position(world, h.strafe_target_position + forward(h) * 120.0, 50.0, 60.0);
    move_enter(world, h, p);
}

/// port: PatrolHelicopterAI.State_OrbitStrafe_Enter — patrol instead without a target or with a
/// parented one; 95 m ahead at its height first; napalm near an enemy base or 25 %.
#[crate::probe::hit]
pub fn orbit_strafe_enter(world: &mut World, h: &mut PatrolHeli) {
    h.state = State::OrbitStrafe;
    let target = h.strafe_target.filter(|&t| live(world, t));
    let Some(t) = target.filter(|&t| crate::entity::bounds::parent_entity(world, t).is_none()) else {
        exit_current_state(world, h);
        patrol_enter(world, h);
        return;
    };
    h.interest_zone_origin = h.strafe_target_position;
    h.putting_distance = true;
    h.did_get_to_destination = false;
    let mut dest = h.interest_zone_origin + forward(h) * 95.0;
    dest.y = h.pos.y;
    set_target_destination(world, h, dest, 5.0, 30.0);
    if crate::privilege::lookup::is_near_enemy_base(world, t) || crate::rand::range(world, ORBIT_ENTER, 0.0, 1.0) > 0.75 {
        h.use_napalm = true;
        h.last_napalm_time = realtime(world);
    }
    h.num_rockets_left = 12 + crate::rand::range_int(world, ORBIT_ENTER, -3, 16);
    h.last_rocket_time = 0.0;
}

/// port: PatrolHelicopterAI.State_OrbitStrafe_Think — face the spot, orbit it (unbroken) firing
/// every 0.5 s; move on with the clip empty.
#[crate::probe::hit]
pub fn orbit_strafe_think(world: &mut World, e: Entity, h: &mut PatrolHeli, passed: f32) {
    let facing = |h: &PatrolHeli| unity::look_rotation(h.interest_zone_origin - h.pos, UP);
    if h.putting_distance {
        if at_destination(h) {
            h.did_get_to_destination = true;
        }
        if h.did_get_to_destination {
            let q = facing(h);
            set_ideal_rotation(world, h, q, 0.8);
            if at_rotation(h) {
                h.putting_distance = false;
                let b = mathf::max(70.0, distance_2d(h.pos, h.interest_zone_origin));
                orbit_init(world, h, b, 1000.0);
            }
        }
        return;
    }
    orbit_update(world, h, passed, 1000.0, false);
    if h.has_entered_orbit && !h.breaking_orbit {
        let q = facing(h);
        set_ideal_rotation(world, h, q, 3.5);
        let gap = world.resource::<HeliData>().params.time_between_rockets_orbit;
        if rocket_ready(world, h, gap) && can_see_for_strafe(world, h, h.interest_zone_origin) {
            fire_rocket(world, e, h, h.interest_zone_origin);
        }
    }
    if h.num_rockets_left <= 0 {
        exit_current_state(world, h);
        move_past(world, h);
    }
}

/// port: PatrolHelicopterAI.State_OrbitStrafe_Leave
#[crate::probe::hit]
pub fn orbit_strafe_leave(world: &World, h: &mut PatrolHeli) {
    h.breaking_orbit = false;
    h.has_entered_orbit = false;
    h.current_orbit_time = 0.0;
    clear_aim_target(h);
    h.last_strafe_time = realtime(world);
    h.strafe_target = None;
}

/// port: PatrolHelicopterAI.FireRocket — from 1 m ahead of a tube (gotcha: the left one when the
/// left fired last, as vanilla), a 3.9–4.1° cone; the fire effect on the tube's bone.
#[crate::probe::hit]
pub fn fire_rocket(world: &mut World, e: Entity, h: &mut PatrolHeli, target: PVec3) {
    h.num_rockets_left -= 1;
    h.last_rocket_time = realtime(world);
    let num = crate::rand::range(world, ROCKET, 3.9, 4.1);
    let left = h.left_tube_fired_last;
    h.left_tube_fired_last = !left;
    let p = world.resource::<HeliData>().params.clone();
    let chain = super::anim::rotor_chain(h, &p.tubes[usize::from(!left)]);
    let rot = unity::transform::world_rotation(&chain);
    let at = unity::transform::world_position(&chain) + unity::rotate(rot, unity::FORWARD) * 1.0;
    let mut dir = unity::normalized_v(target - at);
    if num > 0.0 {
        dir = crate::weapons::launcher::aim_cone_direction(world, num, dir);
    }
    let bone = world.resource::<crate::truth::StringPool>().get(if left { "rocket_tube_left" } else { "rocket_tube_right" });
    crate::combat::effects::run_on(world, &p.rocket_fire_effect, e, bone, PVec3::ZERO, unity::FORWARD, 0, 0);
    let path = if h.use_napalm { &p.rocket_napalm } else { &p.rocket };
    if crate::weapons::launcher::launch(world, None, path, at, dir, 1.0).is_none() {
        tracing::warn!("heli: no rocket prefab {path}");
    }
}
