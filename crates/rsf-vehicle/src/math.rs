//! `Mathf` as vanilla's Mono runs it: float expressions evaluate in double, rounded at the store.
//! Vector3/Quaternion built-ins beyond component-wise `+ - *` go through `EntityEnv` (bit-exact ones
//! live in rsf-server's `math::unity`); never hand-write them here.

pub fn clamp(v: f32, min: f32, max: f32) -> f32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

pub fn clamp01(v: f32) -> f32 {
    clamp(v, 0.0, 1.0)
}

/// `Mathf.Lerp(a, b, t)`
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    let t = clamp01(t) as f64;
    (a as f64 + (b as f64 - a as f64) * t) as f32
}

/// `Mathf.InverseLerp(a, b, v)`
pub fn inverse_lerp(a: f32, b: f32, v: f32) -> f32 {
    if a == b {
        return 0.0;
    }
    clamp01(((v as f64 - a as f64) / (b as f64 - a as f64)) as f32)
}

/// `Mathf.FloorToInt`
pub fn floor_to_int(v: f32) -> i32 {
    (v as f64).floor() as i32
}

/// `Mathf.RoundToInt` (`Math.Round`: halves to even)
pub fn round_to_int(v: f32) -> i32 {
    (v as f64).round_ties_even() as i32
}

/// `Mathf.Pow` (`(float)Math.Pow`)
pub fn pow(f: f32, p: f32) -> f32 {
    (f as f64).powf(p as f64) as f32
}

pub type V3 = [f32; 3];
/// `(x, y, z, w)`
pub type Quat = [f32; 4];

/// `a + b`
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// `a - b`
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `v * s`
pub fn scale(v: V3, s: f32) -> V3 {
    [v[0] * s, v[1] * s, v[2] * s]
}
