//! The path-following math `RustNavMeshAgent.MovementTransformJob` runs under Burst: plain
//! single-precision ops in source order (Burst does not widen to double as Mono does), Unity's
//! managed `Vector3`/`Quaternion` and Unity.Mathematics formulas. Rotations: `rotation`.

pub use super::rotation::{look_rotation_native, look_rotation_safe, rotate_toward, rotate_towards_mono};

pub type V3 = [f32; 3];
pub type Quat = [f32; 4];

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

/// `Vector3.magnitude` (float sum, the sqrt rounds the same in either width).
pub fn magnitude(v: V3) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// `Vector3.magnitude` under Mono: the sum is one double expression (the unbatched path's
/// `navVector2.magnitude`; matches every animal step in the ai3 captures, the f32 sum does not).
pub fn magnitude_mono(v: V3) -> f32 {
    v.iter().map(|&e| f64::from(e) * f64::from(e)).sum::<f64>().sqrt() as f32
}

/// `Vector3.normalized`.
pub fn normalized(v: V3) -> V3 {
    let m = magnitude(v);
    if m > 1e-5 { [v[0] / m, v[1] / m, v[2] / m] } else { [0.0; 3] }
}

/// `Quaternion * Vector3`.
pub fn rotate(q: Quat, p: V3) -> V3 {
    let [x, y, z, w] = q;
    let (n, n2, n3) = (x * 2.0, y * 2.0, z * 2.0);
    let (n4, n5, n6, n7, n8, n9) = (x * n, y * n2, z * n3, x * n2, x * n3, y * n3);
    let (n10, n11, n12) = (w * n, w * n2, w * n3);
    [
        (1.0 - (n5 + n6)) * p[0] + (n7 - n12) * p[1] + (n8 + n11) * p[2],
        (n7 + n12) * p[0] + (1.0 - (n4 + n6)) * p[1] + (n9 - n10) * p[2],
        (n8 - n11) * p[0] + (n9 + n10) * p[1] + (1.0 - (n4 + n5)) * p[2],
    ]
}

/// `RustNavMeshAgent.PathFollowingSpeed`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Speed {
    pub current: f32,
    pub desired: f32,
    pub acceleration: f32,
    pub deceleration: f32,
    pub emergency: f32,
    pub walk: f32,
    pub brake_floor: f32,
    pub slow_down_radius: f32,
    pub unity_braking: bool,
    pub remaining: f32,
    pub stopping: f32,
    pub auto_braking: bool,
}

/// port: Rust.Ai.Gen2.RustNavMeshAgent.GetBrakingDistance
pub fn braking_distance(speed: f32, dec: f32) -> f32 {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.GetBrakingDistance");
    let n = speed / dec.max(0.001);
    0.5 * dec * n * n
}

impl Speed {
    /// port: Rust.Ai.Gen2.RustNavMeshAgent+PathFollowingSpeed.Advance
    pub fn advance(&self, dt: f32) -> f32 {
        let c = self.current;
        let mut braking = self.auto_braking;
        if self.unity_braking {
            let r = self.remaining;
            if braking && r < self.slow_down_radius && r * self.desired < self.slow_down_radius * c {
                return 0f32.max(c - dt * c * c / (2.0 * r.max(0.001)));
            }
            braking = false;
        }
        if braking && self.remaining - self.stopping < braking_distance(c, self.deceleration) {
            return self.brake_floor.max(c - self.deceleration * dt);
        }
        if c > self.desired {
            let n = (c - self.desired) / self.deceleration;
            let d = if c > self.walk && n > 1.0 { self.emergency } else { self.deceleration };
            return self.desired.max(c - d * dt);
        }
        if c < self.desired {
            return self.desired.min(c + self.acceleration * dt);
        }
        c
    }
}

/// `Mathx.RemapValClamped` in single precision.
pub fn remap_clamped(v: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    c + (d - c) * t
}

/// A steering step turned by the path's `deviation` degrees about up, as CalculatePathFollowing and
/// AdjustMovementForSteering do while the path left is within 5 m of the straight distance to its end.
/// TODO(exact): Burst math.mul(quaternion.AxisAngle(up, rad), v), not Unity's native AngleAxis.
pub fn deviate(deviation: f32, remaining: f32, pos: V3, destination: V3, v: V3) -> V3 {
    if deviation == 0.0 || (remaining - magnitude(sub(pos, destination))).abs() >= 5.0 {
        return v;
    }
    let q = rsf_unity::arr::arr4(rsf_unity::unity::native::angle_axis(deviation, rsf_unity::arr::vec3([0.0, 1.0, 0.0])));
    rsf_unity::arr::rotate(q, v)
}

/// port: Rust.Ai.Gen2.RustNavMeshAgent.RotateTowardsFlat
pub fn rotate_towards_flat(cur: V3, target: V3, max_rad: f32) -> V3 {
    let (mut x, mut z, mut x2, mut z2) = (cur[0], cur[2], target[0], target[2]);
    let n = (x * x + z * z).sqrt();
    let n2 = (x2 * x2 + z2 * z2).sqrt();
    if n < 1e-6 || n2 < 1e-6 {
        return normalized([target[0], 0.0, target[2]]);
    }
    x /= n;
    z /= n;
    x2 /= n2;
    z2 /= n2;
    if x * x2 + z * z2 >= (f64::from(max_rad).cos() as f32) {
        return [x2, 0.0, z2];
    }
    let f = if x * z2 - z * x2 >= 0.0 { max_rad } else { -max_rad };
    let (c, s) = (f64::from(f).cos() as f32, f64::from(f).sin() as f32);
    [x * c - z * s, 0.0, x * s + z * c]
}
