//! `Mathf` as vanilla's Mono runs it: float expressions evaluate in double, rounded at the store.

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
