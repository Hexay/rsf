//! `UnityEngine.Mathf` scalar helpers, f32 throughout as Mono evaluates them.

use crate::wide::Wide;

/// port: Mathf.Clamp01
#[cover]
pub fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

/// port: Mathf.FloorToInt — `(int)Math.Floor(f)`: x64 Mono gives `int.MinValue` for NaN and
/// anything out of `int` range (Rust's `as` saturates instead).
#[cover]
pub fn floor_to_int(f: f32) -> i32 {
    mono_int(f64::from(f).floor())
}

/// port: Mathf.CeilToInt — `(int)Math.Ceiling(f)` ([`floor_to_int`]'s conversion).
#[cover]
pub fn ceil_to_int(f: f32) -> i32 {
    mono_int(f64::from(f).ceil())
}

/// port: Mathf.RoundToInt — `(int)Math.Round(f)`: half to even ([`floor_to_int`]'s conversion).
#[cover]
pub fn round_to_int(f: f32) -> i32 {
    mono_int(f64::from(f).round_ties_even())
}

/// x64 Mono's `(int)d`: `int.MinValue` for NaN and out of range.
fn mono_int(d: f64) -> i32 {
    if d >= f64::from(i32::MIN) && d <= f64::from(i32::MAX) { d as i32 } else { i32::MIN }
}

/// port: Mathf.Cos — `(float)Math.Cos(f)` (glibc `cos`).
#[cover]
pub fn cos(f: f32) -> f32 {
    f64::from(f).cos() as f32
}

/// port: Mathf.Tan — `(float)Math.Tan(f)` (glibc).
#[cover]
pub fn tan(f: f32) -> f32 {
    f64::from(f).tan() as f32
}

/// port: Mathf.Asin — `(float)Math.Asin(f)` (glibc).
#[cover]
pub fn asin(f: f32) -> f32 {
    f64::from(f).asin() as f32
}

/// port: Mathf.Acos — `(float)Math.Acos(f)` (glibc).
#[cover]
pub fn acos(f: f32) -> f32 {
    f64::from(f).acos() as f32
}

/// port: Mathf.Atan — `(float)Math.Atan(f)` (glibc).
#[cover]
pub fn atan(f: f32) -> f32 {
    f64::from(f).atan() as f32
}

/// port: Mathf.Atan2 — `(float)Math.Atan2(y, x)` (glibc).
#[cover]
pub fn atan2(y: f32, x: f32) -> f32 {
    f64::from(y).atan2(f64::from(x)) as f32
}

/// port: Mathf.Exp — `(float)Math.Exp(power)` (glibc).
#[cover]
pub fn exp(power: f32) -> f32 {
    f64::from(power).exp() as f32
}

/// port: Mathf.Log(float) — `(float)Math.Log(f)` (glibc); a NaN input comes back quieted, a
/// negative one as +NaN (Mono's, per the mono-oracle; Rust's `ln` gives -NaN).
#[cover]
pub fn ln(f: f32) -> f32 {
    if f.is_nan() {
        return Wide::load(f).store();
    }
    if f < 0.0 { f32::from_bits(0x7fc0_0000) } else { f64::from(f).ln() as f32 }
}

/// port: Mathf.Sqrt — `(float)Math.Sqrt(f)`: correctly rounded, so equal to an f32 sqrt.
#[cover]
pub fn sqrt(f: f32) -> f32 {
    f64::from(f).sqrt() as f32
}

/// port: Mathf.Floor — `(float)Math.Floor(f)`.
#[cover]
pub fn floor(f: f32) -> f32 {
    f64::from(f).floor() as f32
}

/// port: Mathf.Ceil — `(float)Math.Ceiling(f)`.
#[cover]
pub fn ceil(f: f32) -> f32 {
    f64::from(f).ceil() as f32
}

/// port: Mathf.Abs(int) — `Math.Abs` throws OverflowException on `int.MinValue`.
#[cover]
pub fn abs_i(value: i32) -> i32 {
    let Some(a) = value.checked_abs() else { panic!("vanilla throws: System.OverflowException") };
    a
}

/// port: Mathf.Sin — `(float)Math.Sin(f)` (glibc `sin`).
#[cover]
pub fn sin(f: f32) -> f32 {
    f64::from(f).sin() as f32
}

/// port: Mathf.SmoothDamp(float,float,ref float,float,float,float) — the `deltaTime` overload; `vel` = `ref currentVelocity`.
#[cover]
pub fn smooth_damp(current: f32, target: f32, vel: &mut f32, smooth_time: f32, max_speed: f32, dt: f32) -> f32 {
    let w = f64::from;
    let smooth_time = max(0.0001, smooth_time);
    let num = (2.0 / w(smooth_time)) as f32;
    let num2 = (w(num) * w(dt)) as f32;
    let x = w(num2);
    let num3 = (1.0 / (1.0 + x + w(0.48) * x * x + w(0.235) * x * x * x)) as f32;
    let num4 = target;
    let num5 = (w(max_speed) * w(smooth_time)) as f32;
    let value = clamp((w(current) - w(target)) as f32, -num5, num5);
    let target = (w(current) - w(value)) as f32;
    let num6 = ((w(*vel) + w(num) * w(value)) * w(dt)) as f32;
    let num7 = *vel;
    *vel = ((w(*vel) - w(num) * w(num6)) * w(num3)) as f32;
    let mut num8 = (w(target) + (w(value) + w(num6)) * w(num3)) as f32;
    if (w(num4) - w(current) > 0.0) == (w(num8) > w(num4)) {
        num8 = num4;
        *vel = if dt != 0.0 { ((w(num8) - w(num4)) / w(dt)) as f32 } else { num7 };
    }
    num8
}

/// port: Mathf.Lerp — `t` clamped.
#[cover]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * clamp01(t)
}

/// port: Mathf.InverseLerp — 0 when `a == b`.
#[cover]
pub fn inverse_lerp(a: f32, b: f32, v: f32) -> f32 {
    if a != b { clamp01((v - a) / (b - a)) } else { 0.0 }
}

/// port: Mathf.MoveTowards
#[cover]
pub fn move_towards(current: f32, target: f32, max_delta: f32) -> f32 {
    if (target - current).abs() <= max_delta {
        return target;
    }
    current + sign(target - current) * max_delta
}

/// port: Mathf.Sign — 1 for zero.
#[cover]
pub fn sign(v: f32) -> f32 {
    if v >= 0.0 { 1.0 } else { -1.0 }
}

// The ports below are bit-exact against build 26139947 (tests/unity.rs): Mono evaluates float
// expressions wide (f64) and narrows at each local, argument and field store.

/// `Mathf.Epsilon` (a field): `FloatMinDenormal` (the server does not flush denormals).
pub const EPSILON: f32 = f32::from_bits(1);

/// port: Mathf.Clamp(float,float,float) — NaN passes through.
#[cover]
pub fn clamp(v: f32, min: f32, max: f32) -> f32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

/// port: Mathf.Clamp(int,int,int) — min wins when min > max (Rust's `Ord::clamp` panics).
#[cover]
pub fn clamp_int(v: i32, min: i32, max: i32) -> i32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

/// port: Mathf.Max(int,int)
#[cover]
pub fn max_int(a: i32, b: i32) -> i32 {
    if a > b { a } else { b }
}

/// port: Mathf.Min(int,int)
#[cover]
pub fn min_int(a: i32, b: i32) -> i32 {
    if a < b { a } else { b }
}

/// port: Mathf.Abs(float) — `Math.Abs`: clears the sign bit (NaN stays NaN).
#[cover]
pub fn abs(f: f32) -> f32 {
    f.abs()
}

/// port: Mathf.Lerp (bit-exact; `lerp` above narrows each step)
#[cover]
pub fn lerp_exact(a: f32, b: f32, t: f32) -> f32 {
    (a as f64 + (b as f64 - a as f64) * clamp01(t) as f64) as f32
}

/// port: Mathf.LerpUnclamped
#[cover]
pub fn lerp_unclamped(a: f32, b: f32, t: f32) -> f32 {
    (a as f64 + (b as f64 - a as f64) * t as f64) as f32
}

/// port: Mathf.SmoothStep (NaN bits too: [`Wide`])
#[cover]
pub fn smooth_step(from: f32, to: f32, t: f32) -> f32 {
    let t = Wide::load(clamp01(t));
    let t = Wide::load((Wide(-2.0) * t * t * t + Wide(3.0) * t * t).store());
    (Wide::load(to) * t + Wide::load(from) * (Wide(1.0) - t)).store()
}

/// port: Mathf.InverseLerp (bit-exact)
#[cover]
pub fn inverse_lerp_exact(a: f32, b: f32, v: f32) -> f32 {
    if a != b { clamp01(((v as f64 - a as f64) / (b as f64 - a as f64)) as f32) } else { 0.0 }
}

/// port: Mathf.Repeat
#[cover]
pub fn repeat(t: f32, length: f32) -> f32 {
    let floor = ((t as f64 / length as f64) as f32).floor();
    clamp((t as f64 - floor as f64 * length as f64) as f32, 0.0, length)
}

/// port: Mathf.DeltaAngle
#[cover]
pub fn delta_angle(current: f32, target: f32) -> f32 {
    let d = repeat(target - current, 360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// port: Mathf.LerpAngle
#[cover]
pub fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let d = delta_angle(a, b);
    (a as f64 + d as f64 * clamp01(t) as f64) as f32
}

/// port: Mathf.Approximately
#[cover]
pub fn approximately(a: f32, b: f32) -> bool {
    let tolerance = (1e-6f32 as f64 * max(a.abs(), b.abs()) as f64) as f32;
    (b - a).abs() < max(tolerance, EPSILON * 8.0)
}

/// port: Mathf.Max(float,float) — `a > b ? a : b` (unlike `f32::max` on NaN).
#[cover]
pub fn max(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

/// port: Mathf.Min(float,float)
#[cover]
pub fn min(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

/// port: Mathf.Pow — `Math.Pow` (glibc `pow`, as Mono calls it on Linux) narrowed.
#[cover]
pub fn pow(f: f32, p: f32) -> f32 {
    (f as f64).powf(p as f64) as f32
}

/// port: Mathf.FloatToHalf — IEEE 754 binary16, ties away from zero (not ties-to-even: tree 2216 of
/// out/tap/m2-vanilla, tests::vanilla_world).
#[cover]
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
