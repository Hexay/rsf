//! What `rsre emit` output (rsf-server's `src/emit/generated/`, or out/emit/<crate>/) needs besides its generated traits: the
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
/// delegate, boxed value, array, game struct) is an opaque [`Core::R`] the binding resolves.
/// A game struct's handle is a value: a field store makes a new handle (`set_T__f` returns it).
pub trait Core {
    /// `'static` so emitted closures can capture handles (`Box<dyn FnMut(&mut Self, …)>`).
    type R: Copy + PartialEq + core::fmt::Debug + 'static;

    /// C# `null`.
    fn null() -> Self::R;

    /// A call member's default body: the callee's emitted body `f`, run as vanilla method `tag`
    /// (a binding records it as the hand port's `#[hit]` would); `this` is its receiver, if an instance member.
    fn routed<T>(&mut self, tag: &'static str, this: Option<Self::R>, f: impl FnOnce(&mut Self) -> T) -> T
    where
        Self: Sized,
    {
        let _ = (tag, this);
        f(self)
    }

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

    /// `box T(v)`: a new object holding `v` (a primitive, a Unity value or a struct handle); `ty`
    /// is `T`'s reflection name (an enum keeps its own, for `ToString`).
    fn box_<T: Copy + core::fmt::Debug + 'static>(&mut self, ty: &'static str, v: T) -> Self::R {
        unbound(&format!("box {ty} {v:?}"))
    }

    /// `unbox.any T(o)`: the value `o` holds; vanilla throws on null or another type.
    fn unbox<T: Copy + 'static>(&mut self, ty: &'static str, o: Self::R) -> T {
        unbound(&format!("unbox {ty} ({o:?})"))
    }

    /// `new T[len]` (`elem` = `T`'s reflection name), every element at its default; vanilla throws
    /// on a negative length.
    fn new_arr(&mut self, elem: &'static str, len: i32) -> Self::R {
        unbound(&format!("new {elem}[{len}]"))
    }

    /// `default(T)` of a game or BCL struct: every field zero.
    fn default_of(&mut self, ty: &'static str) -> Self::R {
        unbound(&format!("default({ty})"))
    }

    /// The exception object a `catch` binds, from the panic `message` its `try` body raised ([`rt::try_`]).
    fn exception(&mut self, message: &str) -> Self::R {
        unbound(&format!("exception {message:?}"))
    }
}
