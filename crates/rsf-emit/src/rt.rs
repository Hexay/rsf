//! IL conversions whose Rust `as` differs from x64 Mono.

/// `conv.i4` from a float: x64 Mono's `cvttsd2si` gives `int.MinValue` for NaN and out of range
/// (Rust's `as` saturates).
pub fn f_i32(d: f64) -> i32 {
    if (-2_147_483_648.0..2_147_483_648.0).contains(&d) { d as i32 } else { i32::MIN } // as-ok: range-checked
}

/// `conv.i8` from a float: `cvttsd2si` (64-bit), `long.MinValue` for NaN and out of range.
pub fn f_i64(d: f64) -> i64 {
    if (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&d) { d as i64 } else { i64::MIN } // as-ok: range-checked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_float_to_int() {
        assert_eq!(f_i32(f64::NAN), i32::MIN);
        assert_eq!(f_i32(3e9), i32::MIN);
        assert_eq!(f_i32(-2.9), -2);
        assert_eq!(f_i32(2_147_483_647.5), i32::MAX);
        assert_eq!(f_i64(f64::INFINITY), i64::MIN);
        assert_eq!(f_i64(-1.5), -1);
    }
}
