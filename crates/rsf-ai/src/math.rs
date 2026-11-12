//! The managed Unity math the states use. Mono evaluates a float expression in double and rounds
//! once at the store (rsf-server `math::unity` is the checked reference; this crate stays
//! server-free).

pub type V3 = [f32; 3];

fn w(x: f32) -> f64 {
    f64::from(x)
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// `Vector3.Dot`.
pub fn dot(a: V3, b: V3) -> f32 {
    (w(a[0]) * w(b[0]) + w(a[1]) * w(b[1]) + w(a[2]) * w(b[2])) as f32
}

/// `Vector3.magnitude`.
pub fn magnitude(v: V3) -> f32 {
    (w(v[0]) * w(v[0]) + w(v[1]) * w(v[1]) + w(v[2]) * w(v[2])).sqrt() as f32
}

/// `Vector3.Distance`.
pub fn distance(a: V3, b: V3) -> f32 {
    magnitude(sub(a, b))
}

/// `Vector3.normalized`: zero at or below 1e-5.
pub fn normalized(v: V3) -> V3 {
    let m = magnitude(v);
    if m.is_nan() || m <= 1e-5 {
        return [0.0; 3];
    }
    let m = w(m);
    [(w(v[0]) / m) as f32, (w(v[1]) / m) as f32, (w(v[2]) / m) as f32]
}

/// `NavVector3.NormalizeXZ`.
pub fn normalize_xz(v: V3) -> V3 {
    normalized([v[0], 0.0, v[2]])
}

/// `Mathf.Clamp01`.
pub fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// `Mathf.InverseLerp`.
pub fn inverse_lerp(a: f32, b: f32, v: f32) -> f32 {
    if a == b {
        return 0.0;
    }
    clamp01(((w(v) - w(a)) / (w(b) - w(a))) as f32)
}

/// `Mathf.Lerp`.
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    (w(a) + (w(b) - w(a)) * w(clamp01(t))) as f32
}

/// `Mathx.RemapValClamped`.
pub fn remap_clamped(v: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    if a == b {
        return if v - b >= 0.0 { d } else { c };
    }
    let t = clamp01(((w(v) - w(a)) / (w(b) - w(a))) as f32);
    (w(c) + (w(d) - w(c)) * w(t)) as f32
}
