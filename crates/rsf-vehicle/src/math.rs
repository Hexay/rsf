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

pub type V3 = [f32; 3];
/// `(x, y, z, w)`
pub type Quat = [f32; 4];

/// `a + b`
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// `Vector3.Dot`
pub fn dot(a: V3, b: V3) -> f32 {
    let w = |x: f32| x as f64;
    (w(a[0]) * w(b[0]) + w(a[1]) * w(b[1]) + w(a[2]) * w(b[2])) as f32
}

/// `a - b`
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `Vector3.Distance`
pub fn distance(a: V3, b: V3) -> f32 {
    let d = sub(a, b);
    let w = |x: f32| x as f64;
    (w(d[0]) * w(d[0]) + w(d[1]) * w(d[1]) + w(d[2]) * w(d[2])).sqrt() as f32
}

/// `Vector3.normalized` (`Normalize`: zero at magnitude ≤ 1e-5).
pub fn normalized(v: V3) -> V3 {
    let w = |x: f32| x as f64;
    let mag = (w(v[0]) * w(v[0]) + w(v[1]) * w(v[1]) + w(v[2]) * w(v[2])).sqrt() as f32;
    if mag > 1e-5 { [v[0] / mag, v[1] / mag, v[2] / mag] } else { [0.0; 3] }
}

/// `Quaternion * Vector3` (UnityEngine's managed operator: each local stored as float).
pub fn rotate(q: Quat, p: V3) -> V3 {
    let w = |x: f32| x as f64;
    let (x2, y2, z2) = (q[0] * 2.0, q[1] * 2.0, q[2] * 2.0);
    let (xx, yy, zz) = (q[0] * x2, q[1] * y2, q[2] * z2);
    let (xy, xz, yz) = (q[0] * y2, q[0] * z2, q[1] * z2);
    let (wx, wy, wz) = (q[3] * x2, q[3] * y2, q[3] * z2);
    let row = |a: f64, b: f64, c: f64| (a * w(p[0]) + b * w(p[1]) + c * w(p[2])) as f32;
    [
        row(1.0 - (w(yy) + w(zz)), w(xy) - w(wz), w(xz) + w(wy)),
        row(w(xy) + w(wz), 1.0 - (w(xx) + w(zz)), w(yz) - w(wx)),
        row(w(xz) - w(wy), w(yz) + w(wx), 1.0 - (w(xx) + w(yy))),
    ]
}
