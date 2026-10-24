//! `UnityEngine.Mathf` scalar helpers, f32 throughout as Mono evaluates them.

/// port: Mathf.Clamp01
pub fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

/// port: Mathf.Lerp — `t` clamped.
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * clamp01(t)
}

/// port: Mathf.InverseLerp — 0 when `a == b`.
pub fn inverse_lerp(a: f32, b: f32, v: f32) -> f32 {
    if a != b { clamp01((v - a) / (b - a)) } else { 0.0 }
}

/// port: Mathf.MoveTowards
pub fn move_towards(current: f32, target: f32, max_delta: f32) -> f32 {
    if (target - current).abs() <= max_delta {
        return target;
    }
    current + sign(target - current) * max_delta
}

/// port: Mathf.Sign — 1 for zero.
pub fn sign(v: f32) -> f32 {
    if v >= 0.0 { 1.0 } else { -1.0 }
}
