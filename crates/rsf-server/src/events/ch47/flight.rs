//! The CH47's fixed step: the brain's `Think` and `VehicleFixedUpdate` (BaseVehicle's stationary
//! flag, BaseHelicopter's default input and `MovementUpdate` forces, CH47HelicopterAIController's
//! night flag, desired altitude and altitude force), on the pose PhysX left; then the step's motion
//! (`pins`, else `body`). Float maths follows Mono (wide within a statement, narrowed per store).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::Ch47;
use super::body::Forces;
use super::data::Params;
use crate::base::flags;
use crate::entity::net_cached::with_query;
use crate::events::heli::flight::distance_2d;
use crate::item_physics::FIXED_DT;
use crate::math::mathf::{clamp, clamp01, inverse_lerp_exact, lerp_exact, max, move_towards};
use crate::math::unity::{angle_v, dot_v, magnitude, normalized_v, rotate};

const UP: PVec3 = v3(0.0, 1.0, 0.0);
/// CalculateOverrideAltitude's and LandState's SphereCast mask.
const ALT_MASK: i32 = 1218511105;
const GRAVITY: f32 = -9.81;

fn wide(v: f32) -> f64 {
    f64::from(v)
}

/// `Vector3.Cross` (each component wide, then narrowed).
pub fn cross(a: PVec3, b: PVec3) -> PVec3 {
    let (ax, ay, az, bx, by, bz) = (wide(a.x), wide(a.y), wide(a.z), wide(b.x), wide(b.y), wide(b.z));
    v3((ay * bz - az * by) as f32, (az * bx - ax * bz) as f32, (ax * by - ay * bx) as f32)
}

pub use crate::math::rot::direction_2d;

pub(super) fn forward(h: &Ch47) -> PVec3 {
    rotate(h.rot, v3(0.0, 0.0, 1.0))
}

fn right(h: &Ch47) -> PVec3 {
    rotate(h.rot, v3(1.0, 0.0, 0.0))
}

fn up(h: &Ch47) -> PVec3 {
    rotate(h.rot, UP)
}

/// Each frame before `Update`, per fixed step due (`clocks::fixed`): every CH47 in net id order.
pub fn fixed_update(world: &mut World) {
    crate::clocks::fixed::each_step(world, |world, _| {
        let mut all: Vec<(u64, Entity)> = with_query::<(Entity, &crate::entity::Networkable, &Ch47), (), _>(world, |q, w| q.iter(w).map(|(e, n, _)| (n.id.0, e)).collect());
        all.sort_unstable();
        for (_, e) in all {
            super::with_ch47(world, e, |world, h| step(world, e, h));
            super::pins::write_pose(world, e);
        }
    });
}

/// One fixed step: the pose PhysX left, the vehicle's update (`ServerMgr.FixedUpdate` runs before
/// the brain's: probe order), the brain (`CH47AIBrain.FixedUpdate`), then the step's motion.
fn step(world: &mut World, e: Entity, h: &mut Ch47) {
    let pinned = super::pins::take(world, e, h);
    let forces = vehicle_fixed_update(world, e, h);
    brain_fixed_update(world, e, h);
    if pinned {
        super::pins::advance(world, e, h);
    } else {
        super::body::integrate(world, h, &forces);
    }
}

/// port: CH47AIBrain.FixedUpdate — `Think(Time.fixedDeltaTime)` on the server's brain.
#[crate::probe::hit]
fn brain_fixed_update(world: &mut World, e: Entity, h: &mut Ch47) {
    super::brain::think(world, e, h, FIXED_DT);
}

/// port: CH47HelicopterAIController.VehicleFixedUpdate (with BaseHelicopter's and BaseVehicle's)
#[crate::probe::hit]
fn vehicle_fixed_update(world: &mut World, e: Entity, h: &mut Ch47) -> Forces {
    let p = super::data::params(world, e);
    h.hover_force_scale = 1.0;
    // a body under forces never sleeps: DetermineIfStationary is false
    flags::set(world, e, flags::RESERVED7, false);
    set_default_input_state(&p, h);
    let mut f = Forces::default();
    movement_update(world, &p, h, &mut f);
    let night = crate::metabolism::sun::is_night(world);
    flags::set(world, e, flags::RESERVED6, night);
    flags::set(world, e, flags::RESERVED5, night);
    calculate_desired_altitude(world, e, h);
    maintain_ai_altitude(&p, h, &mut f);
    f
}

/// port: CH47HelicopterAIController.SetDefaultInputState
#[crate::probe::hit]
fn set_default_input_state(p: &Params, h: &mut Ch47) {
    let (fwd, rgt) = (forward(h), right(h));
    let vector = cross(rgt, UP);
    let vector2 = cross(UP, vector);
    let num = -dot_v(UP, rgt);
    let num2 = dot_v(UP, fwd);
    let num3 = distance_2d(h.pos, h.move_target);
    let num4 = h.desired_alt;
    let lhs = direction_2d(h.move_target, h.pos);
    let num5 = -dot_v(lhs, vector2);
    let num6 = dot_v(lhs, vector);
    let num7 = inverse_lerp_exact(0.0, 25.0, num3);
    let tilt = p.max_tilt_angle;
    let scaled = |a: f32, b: f32, c: f32| (wide(a) * wide(b) * wide(c)) as f32;
    let pitch = if num6 > 0.0 {
        scaled(num6, inverse_lerp_exact(-tilt, 0.0, num2), num7)
    } else {
        scaled(num6, 1.0 - inverse_lerp_exact(0.0, tilt, num2), num7)
    };
    let roll = if num5 > 0.0 {
        scaled(num5, inverse_lerp_exact(-tilt, 0.0, num), num7)
    } else {
        scaled(num5, 1.0 - inverse_lerp_exact(0.0, tilt, num), num7)
    };
    let mut i = super::Input { pitch, roll, ..Default::default() };
    let num12 = 1.0 - inverse_lerp_exact(10.0, 30.0, (num4 - h.pos.y).abs());
    i.pitch *= num12;
    i.roll *= num12;
    let lean = |input: f32, dot: f32| {
        let a = wide(input.abs()) * wide(tilt);
        let t = inverse_lerp_exact(a as f32, (wide(tilt) + a) as f32, dot.abs());
        (wide(input) + wide(t) * if dot < 0.0 { -1.0 } else { 1.0 }) as f32
    };
    i.pitch = lean(i.pitch, num2);
    i.roll = lean(i.roll, num);
    if h.aim_override || num3 > 30.0 {
        let dir = if h.aim_override { h.aim_dir } else { direction_2d(h.move_target, h.pos) };
        let num16 = dot_v(vector2, dir);
        let num17 = inverse_lerp_exact(0.0, 70.0, angle_v(vector, dir).abs());
        let yaw = if num16 > 0.0 { 1.0 } else { 0.0 } - if num16 < 0.0 { 1.0 } else { 0.0 };
        i.yaw = yaw * num17;
    }
    i.throttle = inverse_lerp_exact(5.0, 30.0, num3);
    h.input = i;
}

/// port: BaseHelicopter.MovementUpdate — throttle and thrust lerps, the torque and the three lift
/// forces (into `f`).
#[crate::probe::hit]
fn movement_update(world: &World, p: &Params, h: &mut Ch47, f: &mut Forces) {
    let i = h.input;
    h.throttle = clamp(lerp_exact(h.throttle, i.throttle, 2.0 * FIXED_DT), -0.8, 1.0);
    if i.pitch != 0.0 || i.roll != 0.0 || i.yaw != 0.0 {
        let ts = p.torque_scale;
        f.relative_torque.push(v3(i.pitch * ts.x, i.yaw * ts.y, i.roll * ts.z));
    }
    h.avg_thrust = lerp_exact(h.avg_thrust, p.engine_thrust_max * h.throttle, FIXED_DT * p.thrust_lerp_speed);
    let u = up(h);
    let value = clamp01(dot_v(u, UP));
    let mut num2 = inverse_lerp_exact(p.lift_dot_max, 1.0, value);
    let terrain = world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(h.pos.x, h.pos.z));
    h.avg_terrain = lerp_exact(h.avg_terrain, max(0.0, terrain), FIXED_DT);
    let top = (wide(h.avg_terrain) + 1000.0) as f32;
    let num3 = 1.0 - inverse_lerp_exact((wide(h.avg_terrain) + 1000.0 - 20.0) as f32, top, h.pos.y);
    num2 *= num3;
    let num4 = 1.0 - inverse_lerp_exact(p.alt_force_dot_min, 1.0, value);
    let force = UP * p.engine_thrust_max * p.lift_fraction * h.throttle * num2;
    let force2 = normalized_v(u - UP) * p.engine_thrust_max * h.throttle * num4;
    let mass = super::body::mass(world);
    let num5 = (wide(mass) * -wide(GRAVITY)) as f32;
    f.force.push(u * num5 * num2 * h.hover_force_scale);
    f.force.push(force);
    f.force.push(force2);
}

/// port: CH47HelicopterAIController.CalculateDesiredAltitude
#[crate::probe::hit]
fn calculate_desired_altitude(world: &World, e: Entity, h: &mut Ch47) {
    calculate_override_altitude(world, h);
    // the sphere sweeps' hit points are PhysX's to a few ulps (EVENTS.md § CH47): a pinned run
    // takes vanilla's value when it agrees to 1 cm
    if let Some(v) = super::pins::override_altitude(world, e).filter(|v| (v - h.alt_override).abs() < 0.01) {
        h.alt_override = v;
    }
    h.desired_alt = if h.alt_override > h.desired_alt { h.alt_override } else { move_towards(h.desired_alt, h.alt_override, FIXED_DT * 5.0) };
}

/// port: CH47HelicopterAIController.CalculateOverrideAltitude — the move target's height or the
/// ground's plus `hoverHeight`; with altitude protection, the ground ahead (two 20 m sphere casts).
#[crate::probe::hit]
fn calculate_override_altitude(world: &World, h: &mut Ch47) {
    let mt = h.move_target;
    let surface = super::water_or_terrain_surface(world, mt);
    let mut num = max(mt.y, (wide(surface) + wide(h.hover_height)) as f32);
    if h.alt_protection {
        let rhs = if magnitude(h.vel) < 0.1 { forward(h) } else { normalized_v(h.vel) };
        let n = normalized_v(cross(cross(up(h), rhs), UP) + v3(0.0, -1.0, 0.0) * 0.3);
        let ahead = sphere_cast(world, h.pos - n * 20.0, n, 75.0);
        if let Some(down) = ahead.and_then(|a| sphere_cast(world, a + UP * 200.0, v3(0.0, -1.0, 0.0), 200.0)) {
            num = (wide(down.y) + wide(h.hover_height)) as f32;
        }
    }
    h.alt_override = num;
}

/// `Physics.SphereCast(origin, 20, dir, out hit, max, 1218511105)`'s hit point.
fn sphere_cast(world: &World, origin: PVec3, dir: PVec3, max_d: f32) -> Option<PVec3> {
    let ph = world.get_resource::<crate::physics::Physics>()?;
    ph.world.spherecast(origin, dir, 20.0, max_d, &rsf_physics::QueryFilter::mask(ALT_MASK)).map(|hit| hit.point)
}

/// port: CH47HelicopterAIController.MaintainAIAltutide — up/down by the desired altitude's gap one
/// second ahead.
#[crate::probe::hit]
fn maintain_ai_altitude(p: &Params, h: &Ch47, f: &mut Forces) {
    let y = (h.pos + h.vel).y;
    let num = h.desired_alt;
    let value = (num - y).abs();
    let sign = if num > y { 1.0 } else { -1.0 };
    let num2 = (wide(inverse_lerp_exact(0.0, 10.0, value)) * wide(p.ai_altitude_force) * sign) as f32;
    f.force.push(UP * num2);
}

/// port: CH47AIBrain.LandState.StateThink (after its tick)
#[crate::probe::hit]
pub(super) fn land_think(world: &mut World, e: Entity, h: &mut Ch47, delta: f32) {
    let Some(zone) = super::brain::closest_landing_zone(world, h.landing_target) else { return };
    let speed = magnitude(h.vel);
    let num = distance_2d(zone.position, h.pos);
    h.aim_override = num < 40.0;
    h.alt_protection = num > 15.0 && wide(h.pos.y) < wide(zone.position.y) + 10.0;
    let landed = (zone.position.y - h.pos.y).abs() < 3.0 && num <= 5.0 && speed < 1.0;
    let now = super::brain::time(world);
    if landed {
        h.brain.landed_for += delta;
        if h.brain.last_land == 0.0 {
            h.brain.last_land = now;
        }
    }
    let num3 = 1.0 - inverse_lerp_exact(0.0, 7.0, num);
    // Time.deltaTime in FixedUpdate is the fixed step
    h.brain.landing_height = (wide(h.brain.landing_height) - 4.0 * wide(num3) * wide(FIXED_DT)) as f32;
    if h.brain.landing_height < -5.0 {
        h.brain.landing_height = -5.0;
    }
    h.aim_dir = rotate(zone.rotation, v3(0.0, 0.0, 1.0));
    let mut target = h.brain.mip + v3(0.0, h.brain.landing_height, 0.0);
    if num < 100.0 && num > 15.0 {
        let dir = direction_2d(zone.position, h.pos);
        let ph = world.get_resource::<crate::physics::Physics>();
        let hit = ph.and_then(|ph| ph.world.spherecast(h.pos, dir, 15.0, num, &rsf_physics::QueryFilter::mask(ALT_MASK)));
        if let Some(hit) = hit {
            target = hit.point + cross(dir, UP) * 50.0;
        }
    }
    h.move_target = target;
    if landed {
        if h.brain.landed_for > 1.0 && now > h.brain.next_dismount && super::crew::try_dismount_one(world, e) {
            h.brain.next_dismount = now + 0.5;
        }
        if h.brain.landed_for > 8.0 {
            h.brain.age = f32::INFINITY;
        }
    }
}
