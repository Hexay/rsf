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

/// `Vector3.magnitude`
pub fn magnitude(v: V3) -> f32 {
    distance(v, [0.0; 3])
}

/// `v * s` (each component stored as float).
pub fn scale(v: V3, s: f32) -> V3 {
    [v[0] * s, v[1] * s, v[2] * s]
}

/// `Vector3.ProjectOnPlane(vector, planeNormal)`; `Mathf.Epsilon` is the min denormal.
// TODO(exact): no UnityEngine.CoreModule decomp in out/; formula is Unity 2022's managed one from memory.
pub fn project_on_plane(v: V3, n: V3) -> V3 {
    let num = dot(n, n);
    if num < f32::from_bits(1) {
        return v;
    }
    let num2 = dot(v, n);
    let c = |a: f32, b: f32| (a as f64 - b as f64 * num2 as f64 / num as f64) as f32;
    [c(v[0], n[0]), c(v[1], n[1]), c(v[2], n[2])]
}

/// `Vector3 ==`: squared distance below 1e-10.
pub fn v3_eq(a: V3, b: V3) -> bool {
    let (x, y, z) = ((a[0] - b[0]) as f64, (a[1] - b[1]) as f64, (a[2] - b[2]) as f64);
    ((x * x + y * y + z * z) as f32) < 9.999_999_4e-11
}

/// `Quaternion * Quaternion` (managed; each component one double expression).
// TODO(exact): no UnityEngine.CoreModule decomp in out/; operator* and Angle are from memory.
pub fn quat_mul(l: Quat, r: Quat) -> Quat {
    let w = |x: f32| x as f64;
    let [lx, ly, lz, lw] = l.map(w);
    let [rx, ry, rz, rw] = r.map(w);
    [
        (lw * rx + lx * rw + ly * rz - lz * ry) as f32,
        (lw * ry + ly * rw + lz * rx - lx * rz) as f32,
        (lw * rz + lz * rw + lx * ry - ly * rx) as f32,
        (lw * rw - lx * rx - ly * ry - lz * rz) as f32,
    ]
}

/// `Quaternion.Angle(a, b)`: 0 when `Dot > 0.999999`, else `Acos(Min(|Dot|, 1)) × 2 × Rad2Deg`.
pub fn quat_angle(a: Quat, b: Quat) -> f32 {
    let d = (0..4).fold(0.0f64, |s, i| s + a[i] as f64 * b[i] as f64) as f32;
    let num = d.abs().min(1.0);
    if num > 0.999_999 { 0.0 } else { ((num as f64).acos() as f32 as f64 * 2.0 * 57.29578f32 as f64) as f32 }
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
