//! What `#[port]` records of a parameter or result: a [`ProbeArg`] value converts, anything else
//! is skipped. The choice is autoref specialization — `(&Arg(&x)).probe_arg()` resolves to
//! [`RecArg`] when `x: ProbeArg`, else to [`SkipArg`] — so it needs concrete types at the call.

use super::V;

pub trait ProbeArg {
    fn probe_v(&self) -> V;
}

pub struct Arg<'a, T: ?Sized>(pub &'a T);

pub trait RecArg {
    fn probe_arg(&self) -> Option<V>;
}

impl<T: ProbeArg + ?Sized> RecArg for Arg<'_, T> {
    fn probe_arg(&self) -> Option<V> {
        Some(self.0.probe_v())
    }
}

pub trait SkipArg {
    fn probe_arg(&self) -> Option<V>;
}

impl<T: ?Sized> SkipArg for &Arg<'_, T> {
    fn probe_arg(&self) -> Option<V> {
        None
    }
}

macro_rules! via_into {
    ($($t:ty),*) => {$(
        impl ProbeArg for $t {
            fn probe_v(&self) -> V {
                V::from(*self)
            }
        }
    )*};
}

via_into!(bool, i32, u64, f32, f64, rsf_physics::Vec3, crate::math::Vec3, rsf_physics::Quat, [f32; 2]);

macro_rules! as_int {
    ($($t:ty),*) => {$(
        impl ProbeArg for $t {
            fn probe_v(&self) -> V {
                V::Int(*self as i64)
            }
        }
    )*};
}

as_int!(i8, i16, i64, u8, u16, u32, usize);

impl ProbeArg for str {
    fn probe_v(&self) -> V {
        V::Str(self.to_owned())
    }
}

impl ProbeArg for String {
    fn probe_v(&self) -> V {
        V::Str(self.clone())
    }
}

impl<T: ProbeArg> ProbeArg for Option<T> {
    fn probe_v(&self) -> V {
        self.as_ref().map_or(V::Null, ProbeArg::probe_v)
    }
}

impl<T: ProbeArg + ?Sized> ProbeArg for &T {
    fn probe_v(&self) -> V {
        (**self).probe_v()
    }
}

impl<T: ProbeArg + ?Sized> ProbeArg for &mut T {
    fn probe_v(&self) -> V {
        (**self).probe_v()
    }
}
