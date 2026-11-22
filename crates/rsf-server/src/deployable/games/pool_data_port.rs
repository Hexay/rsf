//! `PoolPhysics.Data` and the engine's pure geometry helpers (table space, x along the long
//! side). Breadth pass: unwired.

use rsf_physics::{Vec3, v3};

use crate::math::{mathf, unity};

/// `UnityEngine.Vector2`. Its managed ops go through rsf-unity's `Vector3` ones at z = 0 (the same
/// wide sums; `Vector2` itself is not in rsf-unity).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct V2 {
    pub x: f32,
    pub y: f32,
}

pub const fn v2(x: f32, y: f32) -> V2 {
    V2 { x, y }
}

#[allow(clippy::should_implement_trait)]
impl V2 {
    pub const ZERO: V2 = v2(0.0, 0.0);
    pub const UP: V2 = v2(0.0, 1.0);
    pub const DOWN: V2 = v2(0.0, -1.0);
    pub const LEFT: V2 = v2(-1.0, 0.0);
    pub const RIGHT: V2 = v2(1.0, 0.0);

    /// Implicit `Vector2 → Vector3`.
    pub fn v3(self) -> Vec3 {
        v3(self.x, self.y, 0.0)
    }

    /// Implicit `Vector3 → Vector2`.
    pub fn from_v3(v: Vec3) -> V2 {
        v2(v.x, v.y)
    }

    pub fn add(self, o: V2) -> V2 {
        v2(self.x + o.x, self.y + o.y)
    }

    pub fn sub(self, o: V2) -> V2 {
        v2(self.x - o.x, self.y - o.y)
    }

    pub fn scale(self, d: f32) -> V2 {
        v2(self.x * d, self.y * d)
    }

    pub fn div(self, d: f32) -> V2 {
        v2(self.x / d, self.y / d)
    }

    pub fn dot(self, o: V2) -> f32 {
        unity::dot_v(self.v3(), o.v3())
    }

    pub fn sqr_magnitude(self) -> f32 {
        unity::sqr_magnitude(self.v3())
    }

    pub fn magnitude(self) -> f32 {
        unity::magnitude(self.v3())
    }

    /// `Vector2.normalized` / `Normalize()`.
    pub fn normalized(self) -> V2 {
        let (x, y) = unity::normalized_2(self.x, self.y);
        v2(x, y)
    }

    /// `Vector2.Reflect(inDirection, inNormal)` — TODO(exact): not in rsf-unity; `-2·Dot(n, d)·n + d`, wide per component.
    pub fn reflect(dir: V2, normal: V2) -> V2 {
        let k = (-2.0 * f64::from(normal.dot(dir))) as f32;
        v2((f64::from(k) * f64::from(normal.x) + f64::from(dir.x)) as f32, (f64::from(k) * f64::from(normal.y) + f64::from(dir.y)) as f32)
    }
}

/// `Mathf.Sqrt`
pub fn sqrt(f: f32) -> f32 {
    f64::from(f).sqrt() as f32
}

/// `PoolPhysics.Data.Ball`
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Ball {
    pub id: i32,
    pub position: V2,
    pub velocity: V2,
    pub radius: f32,
    pub is_kinematic: bool,
}

/// `PoolPhysics.Data.Wall`
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Wall {
    pub a: V2,
    pub b: V2,
    pub normal: V2,
}

/// `PoolPhysics.Data.Pocket`
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pocket {
    pub position: V2,
    pub radius: f32,
}

/// `PoolPhysics.Engine.RaycastHit`
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RaycastHit {
    pub point: V2,
    pub normal: V2,
    pub distance: f32,
    pub ball_id: i32,
    pub wall_index: i32,
}

/// The engine's callbacks, in invocation order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EngineEvent {
    /// `OnBallPocketed(id)`
    BallPocketed(i32),
    /// `OnBallCollision(midpoint, closing speed)`
    BallCollision(V2, f32),
    /// `OnWallCollision(position, outgoing normal speed)`
    WallCollision(V2, f32),
}

pub const STOP_THRESHOLD_SQR: f32 = 0.005;
pub const MAX_SUBSTEPS: i32 = 32;

/// port: PoolPhysics.Engine.DeterministicExp
#[crate::probe::hit]
pub fn deterministic_exp(x: f32) -> f32 {
    let x = f64::from(x);
    (1.0 + x * (1.0 + x * (0.5 + x * (f64::from(1.0f32 / 6.0) + x * f64::from(1.0f32 / 24.0))))) as f32
}

/// port: PoolPhysics.Engine.ClosestPointOnSegment
#[crate::probe::hit]
pub fn closest_point_on_segment(p: V2, a: V2, b: V2) -> V2 {
    let ab = b.sub(a);
    let t = mathf::clamp01(p.sub(a).dot(ab) / ab.sqr_magnitude());
    a.add(ab.scale(t))
}

/// port: PoolPhysics.Engine.IntersectRaySegment — the ray distance; `None` when parallel or off the segment.
#[crate::probe::hit]
pub fn intersect_ray_segment(origin: V2, direction: V2, a: V2, b: V2) -> Option<f32> {
    let ab = b.sub(a);
    let denom = cross(direction, ab);
    if denom.abs() <= mathf::EPSILON {
        return None;
    }
    let ao = a.sub(origin);
    let t = cross(ao, ab) / denom;
    let u = cross(ao, direction) / denom;
    if t < 0.0 || u < 0.0 || u > 1.0 {
        return None;
    }
    Some(t)
}

/// port: PoolPhysics.Engine.IntersectRayCircle — 0 when the origin is inside.
#[crate::probe::hit]
pub fn intersect_ray_circle(origin: V2, direction: V2, center: V2, radius: f32) -> Option<f32> {
    let oc = origin.sub(center);
    let b = oc.dot(direction);
    let c = (f64::from(oc.sqr_magnitude()) - f64::from(radius) * f64::from(radius)) as f32;
    if c > 0.0 && b > 0.0 {
        return None;
    }
    let disc = (f64::from(b) * f64::from(b) - f64::from(c)) as f32;
    if disc < 0.0 {
        return None;
    }
    let t = ((0.0 - f64::from(b)) - f64::from(sqrt(disc))) as f32;
    Some(if t < 0.0 { 0.0 } else { t })
}

/// port: PoolPhysics.Engine.Cross
#[crate::probe::hit]
pub fn cross(a: V2, b: V2) -> f32 {
    (f64::from(a.x) * f64::from(b.y) - f64::from(a.y) * f64::from(b.x)) as f32
}
