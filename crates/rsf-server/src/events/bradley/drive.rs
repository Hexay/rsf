//! `BradleyAPC.FixedUpdate` on vanilla's 1/16 s grid: `DoSimpleAI` (night flag, target, patrol or
//! hunt, path advance, steering and throttle), `DoPhysicsMove`'s decisions (per-side throttles,
//! speed cap, brake; the wheel torques are PhysX), `DoWeapons`, `DoHealing`.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_physics::{Vec3 as PVec3, v3};

use super::movement::{self, direction_2d, forward, path_complete, right};
use super::path::distance;
use super::{Bradley, time, wide};
use crate::base::flags;
use crate::entity::net_cached::with_query;
use crate::math::mathf::{clamp, inverse_lerp_exact, lerp_exact, min};
use crate::math::unity::{dot_v, magnitude};

/// Each frame before `Update`: on the 1/16 s grid every Bradley's step in net id order, then
/// (every frame) the colliders at the body's stepped pose and the transform at its interpolated
/// one, which Unity applies before `Update`.
pub fn fixed_update(world: &mut World) {
    let mut all: Vec<(u64, Entity)> = with_query::<(Entity, &crate::entity::Networkable, &Bradley), (), _>(world, |q, w| q.iter(w).map(|(e, n, _)| (n.id.0, e)).collect());
    all.sort_unstable();
    crate::clocks::fixed::each_step(world, |world, _| {
        // every hull at its pre-step body pose first: the others' colliders are where PhysX has them
        let pinned: Vec<bool> = all
            .iter()
            .map(|&(_, e)| {
                let p = super::with_bradley(world, e, |world, b| super::pins::take(world, e, b)).unwrap_or(false);
                if p {
                    move_hull(world, e);
                }
                p
            })
            .collect();
        for (&(_, e), pinned) in all.iter().zip(pinned) {
            super::with_bradley(world, e, |world, b| step(world, e, b, pinned));
        }
    });
    for (_, e) in all {
        if super::with_bradley(world, e, |world, b| super::pins::take_body(world, e, b)).unwrap_or(false) {
            move_hull(world, e);
        }
        super::with_bradley(world, e, |world, b| super::pins::take_late(world, e, b));
        super::pins::write_pose(world, e);
    }
}

/// The transform and the colliders at the Bradley's pose.
fn move_hull(world: &mut World, e: Entity) {
    super::pins::write_pose(world, e);
    crate::entity::colliders::move_colliders(world, e);
    super::hull::pose_turret(world, e);
}

/// port: BradleyAPC.FixedUpdate — the scientists' deployed/mounting checks, the AI, the move
/// decisions, weapons, healing; then the step's physics (pinned).
#[crate::probe::hit]
fn step(world: &mut World, e: Entity, b: &mut Bradley, pinned: bool) {
    super::scientists::fixed_update(world, e, b);
    do_simple_ai(world, e, b);
    do_physics_move(b);
    super::guns::do_weapons(world, e, b);
    super::death::do_healing(world, e, b);
    if pinned {
        super::pins::advance(world, e, b);
    }
}

/// port: BradleyAPC.SetTarget
#[crate::probe::hit]
fn set_target(world: &World, b: &mut Bradley) {
    let now = time(world);
    b.main_gun_target = b.targets.first().filter(|t| super::targets::is_valid(world, t) && super::targets::is_visible(t, now)).map(|t| t.entity);
}

/// port: BradleyAPC.DoSimpleAI
#[crate::probe::hit]
fn do_simple_ai(world: &mut World, e: Entity, b: &mut Bradley) {
    let night = crate::metabolism::sun::is_night(world);
    flags::set(world, e, flags::RESERVED5, night);
    set_target(world, b);
    if world.get::<super::scientists::Crew>(e).is_some_and(|c| c.mounting || c.deployed) {
        movement::clear_path(b);
    } else if b.targets.is_empty() {
        movement::update_movement_patrol(world, b);
    } else {
        movement::update_movement_hunt(world, b);
    }
    movement::advance_path_movement(b, false);
    let to_dest = distance(b.pos, b.destination);
    let to_final = distance(b.pos, b.final_destination);
    if to_dest > movement::stopping_dist() {
        let lhs = direction_2d(b.destination, b.pos);
        let r = dot_v(lhs, right(b));
        let r2 = r;
        let l = dot_v(lhs, -right(b));
        // vanilla compares dot(right) with itself (num2 vs num3): always the right turn when behind
        if dot_v(lhs, -forward(b)) > r {
            b.turning = if r2 >= l { 1.0 } else { -1.0 };
        } else {
            b.turning = clamp((wide(r) * 3.0) as f32, -1.0, 1.0);
        }
        let scale = (1.0 - wide(inverse_lerp_exact(0.0, 0.3, b.turning.abs()))) as f32;
        let scale = avoid_obstacles(world, e, b, scale);
        let now = time(world);
        let fwd_speed = dot_v(b.vel, forward(b));
        if !(b.throttle > 0.0) || !(fwd_speed < 0.5) {
            b.stuck_since = now;
        } else if now - b.stuck_since > 10.0 {
            b.reverse_since = now;
            b.stuck_since = now;
        }
        let slope = inverse_lerp_exact(0.1, 0.4, dot_v(forward(b), v3(0.0, 1.0, 0.0)));
        if now - b.reverse_since < 3.0 {
            b.throttle = -0.75;
            b.turning = 1.0;
        } else {
            b.throttle = ((wide(0.1) + wide(inverse_lerp_exact(0.0, 20.0, to_final))) * wide(scale) + wide(slope)) as f32;
        }
    }
    super::turret::do_weapon_aiming(world, b);
}

/// `TransformEx.AngleToPos`: the signed yaw (degrees) from the hull's heading to `at`.
fn angle_to_pos(b: &Bradley, at: PVec3) -> f32 {
    let yaw = crate::math::unity::euler_angles(b.rot).y;
    let d = at - b.pos;
    let mut a = (wide((f64::from(d.x).atan2(f64::from(d.z))) as f32) * wide(57.29578) - wide(yaw)) as f32;
    if a > 180.0 {
        a -= 360.0;
    } else if a < -180.0 {
        a += 360.0;
    }
    a
}

/// port: BradleyAPC.AvoidObstacles — a 3 m sphere 20 m ahead on Vehicle World; only another
/// BradleyAPC within 75° makes it turn away (and reverse when close), skipping near path nodes.
#[crate::probe::hit]
fn avoid_obstacles(world: &World, e: Entity, b: &mut Bradley, scale: f32) -> f32 {
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return scale };
    let fwd = forward(b);
    let origin = b.pos + fwd * (world.resource::<super::data::BradleyData>().extents.z - 1.0);
    let me = world.get::<crate::entity::Networkable>(e).map(|n| crate::entity::colliders::owner(n.id));
    let mask = 1 << rsf_physics::layers::layer::VEHICLE_WORLD;
    // SphereCastNonAlloc keeps colliders the sphere starts in (distance 0, point zero), and they are
    // nearest; the point then comes from `ClosestPointOnBounds(ray.origin)`.
    let filter = me.map_or(rsf_physics::QueryFilter::mask(mask), |o| rsf_physics::QueryFilter::mask(mask).ignoring(o));
    let mut inside = Vec::new();
    phys.world.overlap(&rsf_physics::shape::Volume::Sphere { center: origin, radius: 3.0 }, &filter, &mut inside);
    let started_in = inside.iter().find_map(|&r| match r {
        rsf_physics::ColliderRef::Dynamic(h) => phys.world.dynamic(h),
        _ => None,
    });
    let (point, owner) = match started_in {
        Some(c) => {
            let bb = c.geom.aabb();
            (v3(origin.x.mono_clamp(bb.min.x, bb.max.x), origin.y.mono_clamp(bb.min.y, bb.max.y), origin.z.mono_clamp(bb.min.z, bb.max.z)), c.owner)
        }
        None => match phys.game().trace(origin, fwd, 3.0, 20.0, mask, me) {
            Some(hit) => (hit.point, hit.owner),
            None => return scale,
        },
    };
    let angle = angle_to_pos(b, point);
    let other = (owner != 0).then(|| world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(owner)).copied()).flatten();
    if angle.abs() > 75.0 || !other.is_some_and(|o| world.get::<Bradley>(o).is_some()) {
        return scale;
    }
    let close = angle.abs() < 5.0 && {
        let limit = if b.throttle < 0.0 { 150.0 } else { 50.0 };
        crate::math::unity::sqr_magnitude(b.pos - point) < limit
    };
    b.turning = if angle > 30.0 { -1.0 } else { 1.0 };
    let start = b.index;
    let mut d = distance(b.pos, b.destination);
    while movement::has_path(b) && f64::from(d) < 26.6 && b.index >= 0 {
        let before = b.index;
        movement::advance_path_movement(b, true);
        d = distance(b.pos, b.destination);
        if b.index == start || b.index == before {
            break;
        }
    }
    if close { -1.0 } else { 1.0 }
}

/// port: BradleyAPC.DoPhysicsMove — the decisions; `ApplyBrakes`, `SetMotorTorque` and
/// `ScaleSidewaysFriction` act on WheelColliders (pinned).
#[crate::probe::hit]
fn do_physics_move(b: &mut Bradley) {
    b.throttle = clamp(b.throttle, -1.0, 1.0);
    b.left = b.throttle;
    b.right = b.throttle;
    if b.turning > 0.0 {
        b.right = -b.turning;
        b.left = b.turning;
    } else if b.turning < 0.0 {
        b.left = b.turning;
        b.right = -b.turning;
    }
    let to_node = distance(b.pos, movement::current_path_destination(b));
    let mut cap = 15.0f32;
    if to_node < 20.0 {
        let corner = dot_v(movement::path_direction(b, b.index), movement::path_direction(b, b.index + 1));
        let near = inverse_lerp_exact(2.0, 10.0, to_node);
        let straight = inverse_lerp_exact(0.5, 0.8, corner);
        cap = (15.0 - 14.0 * ((1.0 - wide(straight)) * (1.0 - wide(near)))) as f32;
    }
    if let Some(path) = &b.patrol {
        let zoned = path.speed_zones.iter().filter(|z| z.bounds.contains(b.pos)).fold(cap, |m, z| min(m, z.max));
        b.speed_zone_limit = lerp_exact(b.speed_zone_limit, zoned, crate::item_physics::FIXED_DT);
        cap = min(cap, b.speed_zone_limit);
    }
    if path_complete(b) {
        cap = 0.0;
    }
    b.brake = magnitude(b.vel) >= cap;
    let t = b.throttle;
    b.left = clamp(b.left + t, -1.0, 1.0);
    b.right = clamp(b.right + t, -1.0, 1.0);
}
