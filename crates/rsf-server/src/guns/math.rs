//! The geometry ProjectileHack measures with: `Line`, `Sphere.Trace`, `Mathx` ulp steps, the
//! server's projectile integrator and `Vector3.Angle`.

use rsf_physics::Vec3 as PVec3;
use rsf_physics::math::unity::normalized_managed as normalized;

use crate::entity::tick_history::{closest_on_segment, magnitude};

/// `Projectile.moveDeltaTime`.
pub const MOVE_DELTA: f32 = 1.0 / 32.0;
/// `Physics.gravity`.
pub const GRAVITY: PVec3 = PVec3 {
    x: 0.0,
    y: -9.81,
    z: 0.0,
};

/// port: Line.Distance(Vector3)
#[crate::probe::hit]
pub fn line_distance(a: PVec3, b: PVec3, p: PVec3) -> f32 {
    magnitude(p - closest_on_segment(a, b, p))
}

/// port: Mathx.Increment — the next larger float.
#[crate::probe::hit]
pub fn increment(f: f32) -> f32 {
    if f.is_nan() {
        return f;
    }
    if f == 0.0 {
        return f32::from_bits(1);
    }
    let b = f.to_bits() as i32;
    f32::from_bits((if f > 0.0 { b + 1 } else { b - 1 }) as u32)
}

/// port: Mathx.Decrement — the next smaller float.
#[crate::probe::hit]
pub fn decrement(f: f32) -> f32 {
    if f.is_nan() {
        return f;
    }
    if f == 0.0 {
        return -f32::from_bits(1);
    }
    let b = f.to_bits() as i32;
    f32::from_bits((if f > 0.0 { b - 1 } else { b + 1 }) as u32)
}

/// port: Sphere.Trace(Ray, out RaycastHit, float) — the entry point, the origin when inside.
#[crate::probe::hit]
pub fn sphere_trace(center: PVec3, radius: f32, origin: PVec3, dir: PVec3) -> Option<PVec3> {
    if radius <= 0.0 {
        return None;
    }
    let oc = origin - center;
    let b = 2.0 * crate::math::unity::dot_v(dir, oc);
    let r = f64::from(radius);
    let c = (f64::from(crate::math::unity::sqr_magnitude(oc)) - r * r) as f32;
    let disc = (f64::from(b) * f64::from(b) - 4.0 * f64::from(c)) as f32;
    if disc < 0.0 {
        return None;
    }
    let (nb, root) = (f64::from(-b), f64::from(disc.sqrt()));
    let t = ((nb - root) / 2.0) as f32;
    if t >= 0.0 {
        return Some(origin + dir * t);
    }
    ((nb + root) / 2.0 >= 0.0).then_some(origin)
}

pub use crate::math::unity::angle_v as angle;

/// One 1/32 s step of `BasePlayer.SimulateProjectile`'s integrator.
fn step(position: &mut PVec3, velocity: &mut PVec3, gravity: PVec3, drag: f32, dt: f32) {
    *position = *position + *velocity * dt;
    *velocity = *velocity + gravity * MOVE_DELTA;
    *velocity = *velocity - *velocity * (drag * MOVE_DELTA);
}

/// port: BasePlayer.SimulateProjectile — advances `position`/`velocity` by `travel_time` in
/// 1/32 s steps carrying `partial_time`; returns `(prevPosition, prevVelocity)`.
#[crate::probe::hit]
pub fn simulate(
    position: &mut PVec3,
    velocity: &mut PVec3,
    partial_time: &mut f32,
    mut travel_time: f32,
    gravity: PVec3,
    drag: f32,
) -> (PVec3, PVec3) {
    let mut prev = (*position, *velocity);
    if *partial_time > f32::EPSILON {
        let rest = MOVE_DELTA - *partial_time;
        if travel_time < rest {
            prev = (*position, *velocity);
            *position = *position + *velocity * travel_time;
            *partial_time += travel_time;
            return prev;
        }
        prev = (*position, *velocity);
        step(position, velocity, gravity, drag, rest);
        travel_time -= rest;
    }
    let steps = crate::math::mathf::floor_to_int(travel_time / MOVE_DELTA);
    for _ in 0..steps {
        prev = (*position, *velocity);
        step(position, velocity, gravity, drag, MOVE_DELTA);
    }
    *partial_time = travel_time - MOVE_DELTA * steps as f32;
    if *partial_time > f32::EPSILON {
        prev = (*position, *velocity);
        *position = *position + *velocity * *partial_time;
    }
    prev
}

/// The smallest distance from `p` to the three lines around a simulated step (OnProjectileUpdate
/// / OnProjectileAttack's trajectory test).
pub fn trajectory_distance(
    prev: (PVec3, PVec3),
    position: PVec3,
    velocity: PVec3,
    p: PVec3,
) -> f32 {
    let (pp, pv) = prev;
    line_distance(pp - pv, pp, p)
        .min(line_distance(pp, position, p))
        .min(line_distance(position, position + velocity, p))
}

pub fn normalize(v: PVec3) -> PVec3 {
    normalized(v)
}
