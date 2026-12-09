//! Mono's float evaluation, NaN bits included: a float loads into a double register exactly
//! (`cvtss2sd`, which quiets a signalling NaN), each op runs in double, a store rounds once
//! (`cvtsd2ss`). x64 SSE NaN rule per op: the first NaN operand wins (quieted); a NaN made from
//! non-NaN operands is the default NaN (negative, quiet). Rust's own f64 ops leave which NaN comes
//! out unspecified (LLVM may commute), so code that must match NaN bits goes through [`Wide`].

use std::ops::{Add, Div, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug)]
pub struct Wide(pub f64);

const QUIET: u64 = 1 << 51;
const DEFAULT_NAN: u64 = 0xfff8_0000_0000_0000;

impl Wide {
    /// A float load: exact; a NaN keeps sign and payload, quieted.
    pub fn load(x: f32) -> Wide {
        if !x.is_nan() {
            return Wide(f64::from(x));
        }
        let b = u64::from(x.to_bits());
        Wide(f64::from_bits((b >> 31) << 63 | 0x7ff0_0000_0000_0000 | (b & 0x007f_ffff) << 29 | QUIET))
    }

    /// A float store: rounds to nearest; a NaN keeps sign and its top 23 payload bits.
    pub fn store(self) -> f32 {
        if !self.0.is_nan() {
            return self.0 as f32;
        }
        let b = self.0.to_bits();
        f32::from_bits(((b >> 63) as u32) << 31 | 0x7f80_0000 | ((b >> 29) as u32 & 0x007f_ffff) | 0x0040_0000)
    }

    fn op(self, o: Wide, r: f64) -> Wide {
        let q = |x: f64| f64::from_bits(x.to_bits() | QUIET);
        Wide(if self.0.is_nan() {
            q(self.0)
        } else if o.0.is_nan() {
            q(o.0)
        } else if r.is_nan() {
            f64::from_bits(DEFAULT_NAN)
        } else {
            r
        })
    }
}

impl Add for Wide {
    type Output = Wide;
    fn add(self, o: Wide) -> Wide {
        self.op(o, self.0 + o.0)
    }
}

impl Sub for Wide {
    type Output = Wide;
    fn sub(self, o: Wide) -> Wide {
        self.op(o, self.0 - o.0)
    }
}

impl Mul for Wide {
    type Output = Wide;
    fn mul(self, o: Wide) -> Wide {
        self.op(o, self.0 * o.0)
    }
}

impl Div for Wide {
    type Output = Wide;
    fn div(self, o: Wide) -> Wide {
        self.op(o, self.0 / o.0)
    }
}

/// `neg` flips the sign bit only (NaN included).
impl Neg for Wide {
    type Output = Wide;
    fn neg(self) -> Wide {
        Wide(-self.0)
    }
}
