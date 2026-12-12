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

/// A `try` body (research/emit/DESIGN.md § Control flow): `Err(message)` when it panicked with what vanilla
/// throws. A binding gap or an emitter `todo!` propagates: vanilla has no such exception to catch.
pub fn try_(body: impl FnOnce()) -> Result<(), String> {
    let p = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)) {
        Ok(()) => return Ok(()),
        Err(p) => p,
    };
    let msg = p.downcast_ref::<String>().map(String::as_str).or_else(|| p.downcast_ref::<&str>().copied()).unwrap_or("");
    if msg.starts_with(crate::UNBOUND) || msg.starts_with("not yet implemented") {
        std::panic::resume_unwind(p)
    }
    Err(msg.to_owned())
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

    #[test]
    fn try_catches_vanilla_throws_only() {
        assert_eq!(try_(|| {}), Ok(()));
        assert_eq!(try_(|| panic!("vanilla throws: System.Exception")), Err("vanilla throws: System.Exception".to_owned()));
        assert!(std::panic::catch_unwind(|| try_(|| crate::unbound("T.m"))).is_err());
        assert!(std::panic::catch_unwind(|| try_(|| todo!("emit: x"))).is_err());
    }
}
