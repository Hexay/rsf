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

/// `Quaternion * Vector3` (x, y, z, w); `Transform.TransformDirection` is assumed the same.
pub fn rotate(q: [f32; 4], v: V3) -> V3 {
    let [x, y, z, qw] = q;
    let (x2, y2, z2) = (x * 2.0, y * 2.0, z * 2.0);
    let (xx, yy, zz, xy, xz, yz) = (w(x * x2), w(y * y2), w(z * z2), w(x * y2), w(x * z2), w(y * z2));
    let (wx, wy, wz) = (w(qw * x2), w(qw * y2), w(qw * z2));
    let row = |a: f64, b: f64, c: f64| (a * w(v[0]) + b * w(v[1]) + c * w(v[2])) as f32;
    [
        row(1.0 - (yy + zz), xy - wz, xz + wy),
        row(xy + wz, 1.0 - (xx + zz), yz - wx),
        row(xz - wy, yz + wx, 1.0 - (xx + yy)),
    ]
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
