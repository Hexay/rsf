//! C#'s float→int casts (`conv.i1`…`conv.u8`) as x64 Mono JITs them, measured by `mono-oracle
//! convs`. Rust's `as` saturates and maps NaN to 0; Mono instead uses SSE `cvttsd2si`, whose
//! invalid result is the sign bit (`i32::MIN`/`i64::MIN`). Narrow targets truncate that 32-bit
//! result; `conv.u4` truncates the 64-bit one; `conv.u8` goes through Mono's `mono_fconv_u8`.
//! A float argument is widened to double first, which is exact, so the f32 forms only widen.

/// A float moved through Mono's eval stack (`ldind.r4`, `ldarg`, a `float` return): exact, but a
/// signalling NaN comes out quiet (`cvtss2sd`; `mono-oracle convs` nanmove). Struct copies
/// (`Read<Vector3>`) and doubles keep their bits.
pub fn f32_load(x: f32) -> f32 {
    if x.is_nan() { f32::from_bits(x.to_bits() | 0x0040_0000) } else { x }
}

/// Mathf.Clamp's compare-only clamp (`v < min ? min : v > max ? max : v`). Rust's `clamp` panics
/// when `min > max` or a bound is NaN; vanilla never throws, so in a plugin-settable path that panic
/// is a server crash. A NaN `v` passes through; f32 results are quieted like any Mono float load.
pub trait MonoClamp: PartialOrd + Sized {
    fn mono_clamp(self, min: Self, max: Self) -> Self {
        if self < min {
            min
        } else if self > max {
            max
        } else {
            self
        }
    }
}

impl MonoClamp for f32 {
    fn mono_clamp(self, min: f32, max: f32) -> f32 {
        f32_load(if self < min {
            min
        } else if self > max {
            max
        } else {
            self
        })
    }
}

impl MonoClamp for f64 {}
impl MonoClamp for i8 {}
impl MonoClamp for i16 {}
impl MonoClamp for i32 {}
impl MonoClamp for i64 {}
impl MonoClamp for isize {}
impl MonoClamp for u8 {}
impl MonoClamp for u16 {}
impl MonoClamp for u32 {}
impl MonoClamp for u64 {}
impl MonoClamp for usize {}

/// `cvttsd2si` to 32 bits.
fn cvtt32(d: f64) -> i32 {
    let t = d.trunc();
    if (-2_147_483_648.0..2_147_483_648.0).contains(&t) { t as i32 } else { i32::MIN }
}

/// `cvttsd2si` to 64 bits.
fn cvtt64(d: f64) -> i64 {
    let t = d.trunc();
    if (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&t) { t as i64 } else { i64::MIN }
}

/// `(int)d`
pub fn f64_i32(d: f64) -> i32 {
    cvtt32(d)
}

/// `(long)d`
pub fn f64_i64(d: f64) -> i64 {
    cvtt64(d)
}

/// `(sbyte)d`
pub fn f64_i8(d: f64) -> i8 {
    cvtt32(d) as i8
}

/// `(short)d`
pub fn f64_i16(d: f64) -> i16 {
    cvtt32(d) as i16
}

/// `(byte)d`
pub fn f64_u8(d: f64) -> u8 {
    cvtt32(d) as u8
}

/// `(ushort)d`
pub fn f64_u16(d: f64) -> u16 {
    cvtt32(d) as u16
}

/// `(uint)d`
pub fn f64_u32(d: f64) -> u32 {
    cvtt64(d) as u32
}

/// `(ulong)d`: below 2^63 a signed conversion, else offset by 2^63.
pub fn f64_u64(d: f64) -> u64 {
    const TWO63: f64 = 9_223_372_036_854_775_808.0;
    if d < TWO63 { cvtt64(d) as u64 } else { (cvtt64(d - TWO63) as u64).wrapping_add(1 << 63) }
}

pub fn f32_i32(f: f32) -> i32 {
    f64_i32(f64::from(f))
}

pub fn f32_i64(f: f32) -> i64 {
    f64_i64(f64::from(f))
}

pub fn f32_i8(f: f32) -> i8 {
    f64_i8(f64::from(f))
}

pub fn f32_i16(f: f32) -> i16 {
    f64_i16(f64::from(f))
}

pub fn f32_u8(f: f32) -> u8 {
    f64_u8(f64::from(f))
}

pub fn f32_u16(f: f32) -> u16 {
    f64_u16(f64::from(f))
}

pub fn f32_u32(f: f32) -> u32 {
    f64_u32(f64::from(f))
}

pub fn f32_u64(f: f32) -> u64 {
    f64_u64(f64::from(f))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spot values from `mono-oracle convs -v` (build 26139947's Mono).
    #[test]
    fn matches_mono() {
        for f in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 4_294_967_296.0, 1e20] {
            assert_eq!(f32_i32(f), i32::MIN);
            assert_eq!(f32_u8(f), 0);
            assert_eq!(f32_u32(f), 0);
        }
        assert_eq!(f32_i32(-1.5), -1);
        assert_eq!(f32_u8(-1.5), 0xff);
        assert_eq!(f32_u8(256.0), 0);
        assert_eq!(f32_u32(-1.5), u32::MAX);
        assert_eq!(f32_u64(f32::NEG_INFINITY), 1 << 63);
        assert_eq!(f32_u64(-1.5), u64::MAX);
        assert_eq!(f32_u64(4_294_967_296.0), 1 << 32);
        assert_eq!(f32_u64(1e20), 0);
        for (s, q) in [(0x7f80_0001u32, 0x7fc0_0001u32), (0xff80_0002, 0xffc0_0002), (0x7fa0_0000, 0x7fe0_0000), (0x7fc0_0001, 0x7fc0_0001), (0x3f80_0000, 0x3f80_0000)] {
            assert_eq!(f32_load(f32::from_bits(s)).to_bits(), q);
        }
        assert_eq!(5.0f32.mono_clamp(2.0, -2.0), -2.0);
        assert_eq!((-5.0f32).mono_clamp(2.0, -2.0), 2.0);
        assert_eq!(1.0f32.mono_clamp(f32::NAN, f32::NAN), 1.0);
        assert!(f32::NAN.mono_clamp(0.0, 1.0).is_nan());
        assert_eq!(f32::from_bits(0x7f80_0001).mono_clamp(0.0, 1.0).to_bits(), 0x7fc0_0001);
        assert_eq!(7i32.mono_clamp(3, 1), 1);
        assert_eq!(0usize.mono_clamp(3, 1), 3);
    }
}
