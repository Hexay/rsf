//! Sight geometry: `GetModifiedSenses`, `IsInAnyRange` (cone, long-range rectangle, touch),
//! `GetEyeTransform`'s look toward the target, Mono `Vector3.Angle` / `Quaternion.Angle`.

use super::{Body, Params, Vehicle};
use crate::agent::rotation::{look_rotation_native, slerp_native};
use crate::math::{self, V3};

type Quat = [f32; 4];

fn w(x: f32) -> f64 {
    f64::from(x)
}

pub use math::angle;
use math::{quat_angle, sqr_magnitude};

fn dist_to_line(start: V3, dir: V3, p: V3) -> f32 {
    math::magnitude(math::cross(math::normalized(dir), math::sub(p, start)))
}

/// `GetModifiedSenses`: (touch distance, half angle, short range, long rectangle).
pub fn modified(p: &Params, me_extents_z: f32, e: Option<&Body>) -> (f32, f32, f32, V3) {
    let base = (p.touch_distance, p.cone_half_angle, p.cone_range, p.long_rect);
    let Some(pl) = e.and_then(|b| b.player.as_ref()) else { return base };
    match pl.vehicle {
        Some(Vehicle::QuiteObvious) => ((w(p.touch_distance) * 6.0) as f32, base.1, p.long_rect[2], base.3),
        Some(Vehicle::VeryObvious) => (p.long_rect[2], base.1, p.long_rect[2], base.3),
        Some(Vehicle::LikeNormalPlayer) => base,
        None if pl.ducked => (
            (w(me_extents_z) * 1.5) as f32,
            (w(p.cone_half_angle) * 0.85) as f32,
            (w(p.cone_range) * 0.5) as f32,
            [p.long_rect[0] * 3.0, p.long_rect[1] * 0.5, p.long_rect[2] * 0.5],
        ),
        None if pl.running => ((w(p.touch_distance) * 3.0) as f32, base.1, (w(p.cone_range) * 1.3) as f32, p.long_rect.map(|x| x * 1.15)),
        None => base,
    }
}

/// `GetEntityLineOfSightTestPoint(entity, position, ignoreCrouch)`.
pub fn los_point(e: &Body, at: V3, ignore_crouch: bool) -> V3 {
    match &e.player {
        Some(_) if ignore_crouch => [at[0], (w(at[1]) + w(super::EYE_OFFSET_Y)) as f32, at[2]],
        Some(p) => math::add(at, math::sub(p.eyes, e.position)),
        None => [at[0], (w(at[1]) + w(e.size_y)) as f32, at[2]],
    }
}

/// `GetEyeTransform` for an animal: from `eye`, its rotation turned toward `look` (the target's
/// LKP with the height offset), at most 90° (70°/0° behind it).
pub fn eye_rotation(me_pos: V3, me_rot: Quat, eye: V3, look: Option<V3>) -> Quat {
    let Some(lkp) = look else { return me_rot };
    let q = look_rotation_native(math::sub(lkp, eye));
    let fwd = math::rotate(me_rot, [0.0, 0.0, 1.0]);
    let mut max = 90.0;
    // lookBehindDotThreshold = cos(60°); 15² = lookDistanceThresholdSq
    let look_behind = f64::from(std::f32::consts::PI / 3.0).cos() as f32;
    if math::dot(math::rotate(q, [0.0, 0.0, 1.0]), fwd) < -look_behind {
        max = if sqr_magnitude(math::sub(lkp, me_pos)) > 15f32.powi(2) { 0.0 } else { 70.0 };
    }
    let a = quat_angle(me_rot, q);
    if a > max { slerp_native(me_rot, q, ((w(max) / w(a)) as f32).clamp(0.0, 1.0)) } else { q }
}

/// What `IsInAnyRange` decides before the smoke and LOS tests.
pub struct Range {
    pub in_range: bool,
    pub clarity: f32,
    /// Inside the cone or the rectangle (not only touch): vanilla tests smoke here.
    pub sighted: bool,
}

/// port: Rust.Ai.Gen2.SenseComponent.IsInAnyRange
/// (smoke is the caller's: a `sighted` hit broken by smoke is out of range, clarity 0.)
pub fn in_any_range(p: &Params, eye: V3, eye_rot: Quat, me_extents_z: f32, e: &Body, day: bool, combat: bool) -> Range {
    let fwd = math::rotate(eye_rot, [0.0, 0.0, 1.0]);
    let to = math::sub(los_point(e, e.position, false), eye);
    let mag = math::magnitude(to);
    let (touch, half, short, rect) = modified(p, me_extents_z, Some(e));
    let a = angle(fwd, math::normalized(to));
    let mut clarity = 0.0;
    if mag < 1.2 {
        clarity = 999.0;
    } else if a < half {
        clarity = if mag < short {
            let c1 = math::remap_clamped(a, half, 0.0, 0.0, 1.0);
            let c2 = math::remap_clamped(mag, short, p.touch_distance, 0.0, 1.0);
            ((w(c1) + w(c2)) * 0.5) as f32
        } else {
            math::remap_clamped(mag, rect[2], short, 0.0, 0.5)
        };
    } else if mag < touch {
        clarity = match &e.player {
            Some(pl) if pl.running => 2.0,
            Some(pl) if pl.ducked => 0.5,
            _ => 1.0,
        };
    }
    if mag < touch {
        return Range { in_range: true, clarity, sighted: false };
    }
    if a < half {
        if mag < short {
            return Range { in_range: true, clarity, sighted: true };
        }
        let flat = |v: V3, keep_x: bool| if keep_x { [v[0], 0.0, v[2]] } else { [0.0, v[1], v[2]] };
        let yz = dist_to_line(flat(eye, false), flat(fwd, false), flat(e.position, false));
        let xz = dist_to_line(flat(eye, true), flat(fwd, true), flat(e.position, true));
        if (combat || (day && mag < rect[2])) && yz < (w(rect[1]) * 0.5) as f32 && xz < (w(rect[0]) * 0.5) as f32 {
            return Range { in_range: true, clarity, sighted: true };
        }
    }
    Range { in_range: false, clarity: 0.0, sighted: false }
}
