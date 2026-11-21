//! `UnityEngine.Mathf` scalar helpers, f32 throughout as Mono evaluates them.

/// port: Mathf.Clamp01
pub fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

/// port: Mathf.FloorToInt — `(int)Math.Floor(f)`: x64 Mono gives `int.MinValue` for NaN and
/// anything out of `int` range (Rust's `as` saturates instead).
pub fn floor_to_int(f: f32) -> i32 {
    let d = f64::from(f).floor();
    if d >= f64::from(i32::MIN) && d <= f64::from(i32::MAX) { d as i32 } else { i32::MIN }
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

// The ports below are bit-exact against build 26139947 (tests/unity.rs): Mono evaluates float
// expressions wide (f64) and narrows at each local, argument and field store.

/// port: Mathf.Epsilon — `FloatMinDenormal` (the server does not flush denormals).
pub const EPSILON: f32 = f32::from_bits(1);

/// port: Mathf.Clamp — NaN passes through.
pub fn clamp(v: f32, min: f32, max: f32) -> f32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

/// port: Mathf.Lerp (bit-exact; `lerp` above narrows each step)
pub fn lerp_exact(a: f32, b: f32, t: f32) -> f32 {
    (a as f64 + (b as f64 - a as f64) * clamp01(t) as f64) as f32
}

/// port: Mathf.InverseLerp (bit-exact)
pub fn inverse_lerp_exact(a: f32, b: f32, v: f32) -> f32 {
    if a != b { clamp01(((v as f64 - a as f64) / (b as f64 - a as f64)) as f32) } else { 0.0 }
}

/// port: Mathf.Repeat
pub fn repeat(t: f32, length: f32) -> f32 {
    let floor = ((t as f64 / length as f64) as f32).floor();
    clamp((t as f64 - floor as f64 * length as f64) as f32, 0.0, length)
}

/// port: Mathf.DeltaAngle
pub fn delta_angle(current: f32, target: f32) -> f32 {
    let d = repeat(target - current, 360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// port: Mathf.LerpAngle
pub fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let d = delta_angle(a, b);
    (a as f64 + d as f64 * clamp01(t) as f64) as f32
}

/// port: Mathf.Approximately
pub fn approximately(a: f32, b: f32) -> bool {
    let tolerance = (1e-6f32 as f64 * max(a.abs(), b.abs()) as f64) as f32;
    (b - a).abs() < max(tolerance, EPSILON * 8.0)
}

/// port: Mathf.Max — `a > b ? a : b` (unlike `f32::max` on NaN).
pub fn max(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

/// port: Mathf.Min
pub fn min(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

/// port: Mathf.Pow — `Math.Pow` (glibc `pow`, as Mono calls it on Linux) narrowed.
pub fn pow(f: f32, p: f32) -> f32 {
    (f as f64).powf(p as f64) as f32
}

/// port: Mathf.FloatToHalf — IEEE 754 binary16, ties away from zero (not ties-to-even: tree 2216 of
/// out/tap/m2-vanilla, tests::vanilla_world).
pub fn float_to_half(f: f32) -> u16 {
    let bits = f.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let mant = bits & 0x7f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if mant != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = mant | 0x80_0000;
        let shift = (14 - e) as u32;
        let half = m >> shift;
        let rem = m & ((1 << shift) - 1);
        let mid = 1 << (shift - 1);
        let round = u32::from(rem >= mid);
        return sign | (half + round) as u16;
    }
    let half = ((e as u32) << 10) | (mant >> 13);
    let rem = mant & 0x1fff;
    let round = u32::from(rem >= 0x1000);
    sign | (half + round) as u16
}
