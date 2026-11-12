//! Agent rotation as vanilla computes it (build 26139947). Two paths:
//! - unbatched `RustNavMeshAgent.MoveInternal` (what every animal in the ai3 captures runs):
//!   native `Quaternion.LookRotation`, Mono `RotateTowards` over UnityPlayer's native slerp, then
//!   the transform write's normalize — bit-exact on all 12.8k animal rotation frames;
//! - the Burst `MovementTransformJob` (batched path following): Sleef acos/sin and inlined
//!   Unity.Mathematics, read from `lib_burst_generated.so` (avx2) but never exercised by a capture.
//!
//! Native sequences: `UnityPlayer.so` 0xc27540 (LookRotationToMatrix), 0xc2a7a0 (matrix to
//! quaternion), 0xc29630 (slerp); Burst: job `da7f878a…_avx2`, `CalculatePathFollowing` 0x17afe0.

// Sleef's coefficients as the binary holds them, not shortest-round-trip literals.
#![allow(clippy::excessive_precision)]

use super::burst::{Quat, V3};

/// Burst's inlined `math.acos` (Sleef `acosf_u35`, no FMA).
pub fn sleef_acosf(d: f32) -> f32 {
    let a = d.abs();
    let o = a < 0.5;
    let x2 = if o { d * d } else { (1.0 - a) * 0.5 };
    let mut x = if o { a } else { x2.sqrt() };
    if a == 1.0 {
        x = 0.0;
    }
    let mut u = x2 * 0.041_974_548;
    for c in [0.024_240_46, 0.045_474_24, 0.074_950_29, 0.166_667_73] {
        u = u * x2 + c;
    }
    let u = x2 * x * u;
    let r = if o {
        std::f32::consts::FRAC_PI_2 - (x.copysign(d) + u.copysign(d))
    } else {
        (x + u) * 2.0
    };
    if !o && d < 0.0 { std::f32::consts::PI - r } else { r }
}

/// `burst.Sleef_sinf_u35_avx2` (FMA) for |d| < 125; larger arguments never reach it here.
pub fn sleef_sinf(d: f32) -> f32 {
    if d.is_nan() || d.abs() >= 125.0 {
        return (f64::from(d).sin()) as f32;
    }
    if d.to_bits() == 0x8000_0000 {
        return d;
    }
    let p = d * std::f32::consts::FRAC_1_PI;
    let qi = (p + if p < 0.0 { -0.5 } else { 0.5 }) as i32;
    let q = qi as f32;
    let mut s = q.mul_add(-3.141_479_5, d);
    s = q.mul_add(-0.000_113_159_42, s);
    s = q.mul_add(-1.984_187_3e-9, s);
    let s2 = s * s;
    let s = if qi & 1 != 0 { -s } else { s };
    let mut u = s2.mul_add(2.608_316e-6, -0.000_198_106_91);
    u = s2.mul_add(u, 0.008_333_079);
    u = s2.mul_add(u, -0.166_666_6);
    s2.mul_add(s * u, s)
}

/// Burst's horizontal float4 sum: (x + y) + (z + w).
fn dot4_pair(a: Quat, b: Quat) -> f32 {
    (a[0] * b[0] + a[1] * b[1]) + (a[2] * b[2] + a[3] * b[3])
}

/// Native SSE sums: ((x + y) + z) + w.
fn dot4(a: Quat, b: Quat) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

fn dot3(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn rsqrt(x: f32) -> f32 {
    1.0 / x.sqrt()
}

fn scale(v: V3, s: f32) -> V3 {
    v.map(|e| e * s)
}

fn cross(x: V3, y: V3) -> V3 {
    // (x * y.yzx - x.yzx * y).yzx
    let t = [x[0] * y[1] - x[1] * y[0], x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2]];
    [t[1], t[2], t[0]]
}

/// `quaternion(float3x3)` (columns c0, c1, c2) up to its final `normalize`.
fn from_matrix(c: V3, c2: V3, c3: V3) -> Quat {
    let sign = c[0].to_bits() & 0x8000_0000;
    let x = c2[1] + f32::from_bits(c3[2].to_bits() ^ sign);
    let u5 = if sign != 0 { u32::MAX } else { 0 };
    let u6 = if (x.to_bits() as i32) >> 31 != 0 { u32::MAX } else { 0 };
    let x2 = 1.0 + c[0].abs();
    let k = 0x8000_0000u32;
    let (m7, m5, m6) = ([0, k, k, k], [0, k, 0, k], [k, k, k, 0]);
    let a = [x2, c[1], c3[0], c2[2]];
    let b = [x, c2[0], c[2], c3[1]];
    let v: Quat = std::array::from_fn(|i| a[i] + f32::from_bits(b[i].to_bits() ^ (m7[i] ^ (u5 & m5[i]) ^ (u6 & m6[i]))));
    let zwxy = [v[2], v[3], v[0], v[1]];
    let v: Quat = std::array::from_fn(|i| f32::from_bits((v[i].to_bits() & !u5) | (zwxy[i].to_bits() & u5)));
    let wzyx = [v[3], v[2], v[1], v[0]];
    std::array::from_fn(|i| f32::from_bits((wzyx[i].to_bits() & !u6) | (v[i].to_bits() & u6)))
}

/// `quaternion.LookRotationSafe(forward, up)` as Burst compiled it.
pub fn look_rotation_safe(forward: V3, up: V3) -> Quat {
    let x = dot3(forward, forward);
    let n = dot3(up, up);
    let f = scale(forward, rsqrt(x));
    let u = scale(up, rsqrt(n));
    let t = cross(u, f);
    let n2 = dot3(t, t);
    let t = scale(t, rsqrt(n2));
    let mn = x.min(n).min(n2);
    let mx = x.max(n).max(n2);
    if !(mn > 1e-35 && mx < 1e35 && x.is_finite() && n.is_finite() && n2.is_finite()) {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let v = from_matrix(t, cross(f, t), f);
    let r = rsqrt(dot4_pair(v, v));
    v.map(|e| r * e)
}

/// `MovementTransformJob.Execute`'s interpolated rotation (flag 4): `math.slerp` toward `to` by at
/// most `max_deg`, with Burst's Sleef acos/sin.
pub fn rotate_toward(from: Quat, to: Quat, max_deg: f32) -> Quat {
    let d = dot4_pair(from, to);
    let n = d.abs().min(1.0);
    if n > 0.999_999 {
        return to;
    }
    let t = (max_deg / (2.0 * sleef_acosf(n) * 57.29578)).min(1.0);
    let q2 = if d < 0.0 { to.map(|e| -e) } else { to };
    let dt = d.abs();
    if dt < 0.9995 {
        let a = sleef_acosf(dt);
        let r = 1.0 / (1.0 - dt * dt).sqrt();
        let (s1, s2) = (sleef_sinf((1.0 - t) * a) * r, sleef_sinf(t * a) * r);
        return std::array::from_fn(|i| from[i] * s1 + q2[i] * s2);
    }
    // nlerp re-checks the sign on the flipped target (a -0 dot still flips)
    let q2 = if dot4_pair(from, q2).is_sign_negative() { q2.map(|e| -e) } else { q2 };
    let v: Quat = std::array::from_fn(|i| from[i] + (q2[i] - from[i]) * t);
    let r = rsqrt(dot4_pair(v, v));
    v.map(|e| e * r)
}

/// UnityPlayer's native `Quaternion.LookRotation(forward)` (up = Y): ortho basis by division,
/// Shoemake matrix-to-quaternion, normalize by division.
pub fn look_rotation_native(forward: V3) -> Quat {
    let len = |v: V3| ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).sqrt();
    // failures (zero view, view parallel to up) log and return identity
    let m = len(forward);
    if m < 1e-5 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let z = forward.map(|e| e / m);
    let x = [z[2], 0.0, -z[0]];
    let m = len(x);
    if m < 1e-5 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let x = x.map(|e| e / m);
    let y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]];
    let cols = [x, y, z];
    let g = |r: usize, c: usize| cols[c][r];
    let tr = g(0, 0) + g(1, 1) + g(2, 2);
    let q = if tr > 0.0 {
        let root = (tr + 1.0).sqrt();
        let f = 0.5 / root;
        [(g(2, 1) - g(1, 2)) * f, (g(0, 2) - g(2, 0)) * f, (g(1, 0) - g(0, 1)) * f, 0.5 * root]
    } else {
        let mut i = (g(1, 1) > g(0, 0)) as usize;
        if g(2, 2) > g(i, i) {
            i = 2;
        }
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let root = (g(i, i) - g(j, j) - g(k, k) + 1.0).sqrt();
        let f = 0.5 / root;
        let mut q = [0.0; 4];
        q[i] = root * 0.5;
        q[3] = (g(k, j) - g(j, k)) * f;
        q[j] = (g(j, i) + g(i, j)) * f;
        q[k] = (g(k, i) + g(i, k)) * f;
        q
    };
    store_rotation(q)
}

/// The normalize a native rotation write (`Transform.rotation`/`SetPositionAndRotation`) applies;
/// fitted to captures (it is what makes sin-based slerp results match), not read from the binary.
pub fn store_rotation(q: Quat) -> Quat {
    let m = dot4(q, q).sqrt();
    if m < 1e-5 { [0.0, 0.0, 0.0, 1.0] } else { q.map(|e| e / m) }
}

/// UnityPlayer's native `Quaternion` slerp (behind `SlerpUnclamped`): nlerp from dot 0.95.
pub fn slerp_native(q1: Quat, q2: Quat, t: f32) -> Quat {
    let mut d = dot4(q1, q2);
    let mut q = q2;
    if d < 0.0 {
        d = -d;
        q = q2.map(|e| -e);
    }
    if d < 0.95 {
        let a = d.acos();
        let sd = 1.0 / a.sin();
        let (st, so) = ((a * t).sin(), ((1.0 - t) * a).sin());
        return std::array::from_fn(|i| (q1[i] * so + q[i] * st) * sd);
    }
    if dot4(q1, q) < 0.0 {
        q = q.map(|e| -e);
    }
    let v: Quat = std::array::from_fn(|i| q1[i] + (q[i] - q1[i]) * t);
    store_rotation(v)
}

/// `Quaternion.RotateTowards` under Mono: `Angle` widens to double, then the native slerp.
pub fn rotate_towards_mono(from: Quat, to: Quat, max_deg: f32) -> Quat {
    let w = f64::from;
    let n = ((0..4).map(|i| w(from[i]) * w(to[i])).sum::<f64>() as f32).abs().min(1.0);
    if n > 0.999_999 {
        return to;
    }
    let deg = (w(w(n).acos() as f32) * 2.0 * w(57.29578f32)) as f32;
    slerp_native(from, to, ((w(max_deg) / w(deg)) as f32).min(1.0))
}
