//! The managed Unity math the states use, on `[f32; 3]`: Unity built-ins come from rsf-unity (the
//! oracle-checked ports); what stays here has no rsf-unity port yet.

pub use rsf_unity::arr::{V3, angle, cross, dot, magnitude, normalized, quat_angle, rotate, sqr_magnitude};
pub use rsf_unity::arr::eq as approx_eq;
pub use rsf_unity::mathf::{approximately, clamp01, floor_to_int, move_towards};
pub use rsf_unity::mathf::{inverse_lerp_exact as inverse_lerp, lerp_exact as lerp};

fn w(x: f32) -> f64 {
    f64::from(x)
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// `Vector3.Distance`.
// TODO(exact): no rsf-unity Vector3.Distance port; assumed magnitude(a - b)
pub fn distance(a: V3, b: V3) -> f32 {
    magnitude(sub(a, b))
}

/// `NavVector3.NormalizeXZ`.
pub fn normalize_xz(v: V3) -> V3 {
    normalized([v[0], 0.0, v[2]])
}

/// `Mathf.SmoothDamp`.
// TODO(exact): no rsf-unity Mathf.SmoothDamp port; NaN smooth/max_speed and dt == 0 unchecked
pub fn smooth_damp(current: f32, target: f32, vel: &mut f32, smooth: f32, max_speed: f32, dt: f32) -> f32 {
    let smooth = smooth.max(0.0001);
    let n = (2.0 / w(smooth)) as f32;
    let n2 = (w(n) * w(dt)) as f32;
    let x = w(n2);
    let n3 = (1.0 / (1.0 + x + w(0.48f32) * x * x + w(0.235f32) * x * x * x)) as f32;
    let n5 = (w(max_speed) * w(smooth)) as f32;
    let value = ((w(current) - w(target)) as f32).clamp(-n5, n5);
    let goal = target;
    let target = (w(current) - w(value)) as f32;
    let n6 = ((w(*vel) + w(n) * w(value)) * w(dt)) as f32;
    let old = *vel;
    *vel = ((w(*vel) - w(n) * w(n6)) * w(n3)) as f32;
    let mut out = (w(target) + (w(value) + w(n6)) * w(n3)) as f32;
    if (w(goal) - w(current) > 0.0) == (out > goal) {
        out = goal;
        *vel = if dt != 0.0 { ((w(out) - w(goal)) / w(dt)) as f32 } else { old };
    }
    out
}

/// `Mathx.RemapValClamped`.
pub fn remap_clamped(v: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    if a == b {
        return if v - b >= 0.0 { d } else { c };
    }
    let t = clamp01(((w(v) - w(a)) / (w(b) - w(a))) as f32);
    (w(c) + (w(d) - w(c)) * w(t)) as f32
}

/// `Mathf.RoundToInt` (`Math.Round`: half to even); int.MinValue for NaN/out of range.
// TODO(exact): no rsf-unity Mathf.RoundToInt port
pub fn round_to_int(x: f32) -> i32 {
    let d = f64::from(x).round_ties_even();
    if d >= f64::from(i32::MIN) && d <= f64::from(i32::MAX) { d as i32 } else { i32::MIN }
}
