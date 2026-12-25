//! What `#[port]` records of a parameter or result: a [`ProbeArg`] value converts, anything else
//! is skipped. The choice is autoref specialization — `(&Arg(&x)).probe_arg()` resolves to
//! [`RecArg`] when `x: ProbeArg`, else to [`SkipArg`] — so it needs concrete types at the call.

use bevy_ecs::prelude::Entity;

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

/// An `Item` is recorded as its uid.
impl ProbeArg for crate::item::Item {
    fn probe_v(&self) -> V {
        V::from(self.uid)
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

/// An `Entity` parameter or result, as `V::Ent` (`+rsf.trace` resolves it to a net id at the
/// step's end; probe records drop it). Same specialization as [`Arg`].
pub trait ProbeEnt {
    fn probe_e(&self) -> Option<Entity>;
}

impl ProbeEnt for Entity {
    fn probe_e(&self) -> Option<Entity> {
        Some(*self)
    }
}

impl ProbeEnt for Option<Entity> {
    fn probe_e(&self) -> Option<Entity> {
        *self
    }
}

impl<T: ProbeEnt + ?Sized> ProbeEnt for &T {
    fn probe_e(&self) -> Option<Entity> {
        (**self).probe_e()
    }
}

impl<T: ProbeEnt + ?Sized> ProbeEnt for &mut T {
    fn probe_e(&self) -> Option<Entity> {
        (**self).probe_e()
    }
}

pub struct EntOf<'a, T: ?Sized>(pub &'a T);

pub trait RecEnt {
    fn probe_ent(&self) -> Option<V>;
}

impl<T: ProbeEnt + ?Sized> RecEnt for EntOf<'_, T> {
    fn probe_ent(&self) -> Option<V> {
        self.0.probe_e().map(V::Ent)
    }
}

pub trait SkipEnt {
    fn probe_ent(&self) -> Option<V>;
}

impl<T: ?Sized> SkipEnt for &EntOf<'_, T> {
    fn probe_ent(&self) -> Option<V> {
        None
    }
}
