//! Sight geometry: `GetModifiedSenses`, `IsInAnyRange` (cone, long-range rectangle, touch),
//! `GetEyeTransform`'s look toward the target, Mono `Vector3.Angle` / `Quaternion.Angle`.

use super::{Body, Params, Vehicle};
use crate::agent::rotation::{look_rotation_native, slerp_native};
use crate::math::{self, V3};
use rsf_unity::arr;
use rsf_unity::unity::matrix;

type Quat = [f32; 4];

fn w(x: f32) -> f64 {
    f64::from(x)
}

pub use math::angle;
use math::{quat_angle, sqr_magnitude};

/// port: Rust.Ai.Gen2.SenseComponent.DistToLine
pub fn dist_to_line(start: V3, dir: V3, p: V3) -> f32 {
    math::magnitude(math::cross(math::normalized(dir), math::sub(p, start)))
}

/// port: Rust.Ai.Gen2.SenseComponent.DistToLineXZ
pub fn dist_to_line_xz(start: V3, dir: V3, p: V3) -> f32 {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.DistToLineXZ");
    let f = |v: V3| [v[0], 0.0, v[2]];
    dist_to_line(f(start), f(dir), f(p))
}

/// port: Rust.Ai.Gen2.SenseComponent.DistToLineYZ
pub fn dist_to_line_yz(start: V3, dir: V3, p: V3) -> f32 {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.DistToLineYZ");
    let f = |v: V3| [0.0, v[1], v[2]];
    dist_to_line(f(start), f(dir), f(p))
}

/// `PlayerEyes.EyeOffset` / `PlayerEyes.DuckOffset`.
pub const EYE_OFFSET: V3 = [0.0, 1.5, 0.0];
pub const DUCK_OFFSET: V3 = [0.0, -0.6, 0.0];

/// port: Rust.Ai.Gen2.SenseComponent.get_EyePosition
/// `scientist` = the owner is a `ScientistNPC2`, `ducked` its Reserved5 flag; else `CenterPoint()`.
pub fn eye_position(scientist: bool, ducked: bool, position: V3, center: V3) -> V3 {
    if !scientist {
        return center;
    }
    let off = if ducked { math::add(EYE_OFFSET, DUCK_OFFSET) } else { EYE_OFFSET };
    math::add(position, off)
}

/// port: Rust.Ai.Gen2.SenseComponent.get_EyeOffset
pub fn eye_offset(scientist: bool, ducked: bool, position: V3, center: V3) -> V3 {
    math::sub(eye_position(scientist, ducked, position, center), position)
}

/// port: Rust.Ai.Gen2.SenseComponent.Clamp
pub fn clamp(original: Quat, target: Quat, max_angle: f32) -> Quat {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.Clamp");
    let a = quat_angle(original, target);
    if a > max_angle {
        // t narrows at the call (one division: the f32 op); Slerp clamps t itself
        return slerp_native(original, target, ((w(max_angle) / w(a)) as f32).clamp(0.0, 1.0));
    }
    target
}

/// port: Rust.Ai.Gen2.SenseComponent.GetEyeTransform
/// (position, rotation) of `Matrix4x4.TRS(EyePosition, q, one)`. `lkp` = `FindTargetLKP(…,
/// applyHeightOffset, !predict, !ignoreCrouch)`; `scientist_sprinting` = a `ScientistNPC2` whose
/// agent `IsSprinting`. The rotation is what readers take back off the matrix (`.rotation`).
pub fn eye_transform(eye: V3, me_pos: V3, me_rot: Quat, lkp: Option<V3>, override_direction: bool, scientist_sprinting: bool) -> (V3, Quat) {
    let look = lkp.filter(|_| !override_direction && !scientist_sprinting);
    let q = eye_rotation(me_pos, me_rot, eye, look);
    let m = matrix::trs(arr::vec3(eye), arr::quat4(q), rsf_physics::Vec3::ONE);
    (eye, arr::arr4(matrix::rotation(&m)))
}

/// port: Rust.Ai.Gen2.SenseComponent.GetModifiedSenses
/// (touch distance, half angle, short range, long rectangle).
pub fn modified(p: &Params, me_extents_z: f32, e: Option<&Body>) -> (f32, f32, f32, V3) {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.GetModifiedSenses");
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

/// port: Rust.Ai.Gen2.SenseComponent.GetEntityLineOfSightTestPoint(BaseEntity,Boolean)
pub fn los_point_own(e: &Body, ignore_crouch: bool) -> V3 {
    los_point(e, e.position, ignore_crouch)
}

/// port: Rust.Ai.Gen2.SenseComponent.GetEntityLineOfSightTestPoint(BaseEntity,Vector3,Boolean)
pub fn los_point(e: &Body, at: V3, ignore_crouch: bool) -> V3 {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.GetEntityLineOfSightTestPoint");
    match &e.player {
        Some(_) if ignore_crouch => [at[0], (w(at[1]) + w(super::EYE_OFFSET_Y)) as f32, at[2]],
        Some(p) => math::add(at, math::sub(p.eyes, e.position)),
        None => [at[0], (w(at[1]) + w(e.size_y)) as f32, at[2]],
    }
}

/// `SenseComponent.lookBehindDotThreshold` = cos(60°).
pub fn look_behind_dot_threshold() -> f32 {
    f64::from(std::f32::consts::PI / 3.0).cos() as f32
}

/// `SenseComponent.lookDistanceThresholdSq` = 15².
pub const LOOK_DISTANCE_THRESHOLD_SQ: f32 = 225.0;

/// `GetEyeTransform` for an animal: from `eye`, its rotation turned toward `look` (the target's
/// LKP with the height offset), at most 90° (70°/0° behind it).
pub fn eye_rotation(me_pos: V3, me_rot: Quat, eye: V3, look: Option<V3>) -> Quat {
    let Some(lkp) = look else { return me_rot };
    let q = look_rotation_native(math::sub(lkp, eye));
    let fwd = math::rotate(me_rot, [0.0, 0.0, 1.0]);
    let mut max = 90.0;
    if math::dot(math::rotate(q, [0.0, 0.0, 1.0]), fwd) < -look_behind_dot_threshold() {
        max = if sqr_magnitude(math::sub(lkp, me_pos)) > LOOK_DISTANCE_THRESHOLD_SQ { 0.0 } else { 70.0 };
    }
    clamp(me_rot, q, max)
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
    rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.IsInAnyRange");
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
        let yz = dist_to_line_yz(eye, fwd, e.position);
        let xz = dist_to_line_xz(eye, fwd, e.position);
        if (combat || (day && mag < rect[2])) && yz < (w(rect[1]) * 0.5) as f32 && xz < (w(rect[0]) * 0.5) as f32 {
            return Range { in_range: true, clarity, sighted: true };
        }
    }
    Range { in_range: false, clarity: 0.0, sighted: false }
}
