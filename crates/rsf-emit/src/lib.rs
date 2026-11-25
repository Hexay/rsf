//! What `rsre emit` output (out/emit/<crate>/, untracked) needs besides its generated traits: the
//! [`Core`] binding trait every per-type trait extends, and Mono's exact conversions ([`rt`]).
//! Design: research/emit/DESIGN.md.

pub mod rt;

/// Prefix of the panic an unbound accessor or call raises (a vector harness counts it as "not run").
pub const UNBOUND: &str = "emit-unbound: ";

/// A generated trait member nobody bound yet.
#[cold]
#[track_caller]
pub fn unbound(what: &str) -> ! {
    panic!("{UNBOUND}{what}")
}

/// The object model emitted bodies see: every vanilla reference (entity, slot, collection, string,
/// delegate, game struct) is an opaque [`Core::R`] the binding resolves.
pub trait Core {
    type R: Copy + PartialEq + core::fmt::Debug;

    /// C# `null`.
    fn null() -> Self::R;

    /// `x as T` (`isinst`): `x`, or null when it isn't a `T`. `ty` is the reflection name.
    fn isinst(&mut self, x: Self::R, ty: &'static str) -> Self::R {
        unbound(&format!("isinst {ty} ({x:?})"))
    }

    /// `(T)x` (`castclass`); vanilla throws on a mismatch.
    fn castclass(&mut self, x: Self::R, ty: &'static str) -> Self::R {
        unbound(&format!("castclass {ty} ({x:?})"))
    }

    /// An array's `Length`.
    fn len(&mut self, a: Self::R) -> i32 {
        unbound(&format!("len ({a:?})"))
    }

    /// A string literal.
    fn str(&mut self, s: &'static str) -> Self::R {
        unbound(&format!("str {s:?}"))
    }

    /// A delegate over `target`'s method `method` (`Type.Method`), as `Invoke(Method, t)` passes it.
    fn delegate(&mut self, target: Self::R, method: &'static str) -> Self::R {
        unbound(&format!("delegate {method} ({target:?})"))
    }
}
