//! Parts of a component `this` lent to a port as `&mut T` (`&mut PatrolHeli`, `&mut Gun`): the
//! generated invoker decodes an owned copy ([`super::FromProbe`]), lends it to the call and puts it
//! back through [`ToWorld`], as the port's own callers do (`with_heli`). A `&mut` type without
//! `ToWorld` is not put back (the `PutSkip` autoref fallback).

use bevy_ecs::prelude::{Entity, World};
use rsf_vectors::Vector;
use serde_json::Value;

use super::Dec;
use crate::entity::{NetId, NetIndex};
use crate::probe::V;

pub trait ToWorld: Sized {
    fn put(self, world: &mut World, v: &Vector) -> Result<(), String>;
}

pub trait PutArg {
    type In;
    fn put(&self, world: &mut World, v: &Vector, value: Self::In) -> Result<(), String>;
}

impl<T: ToWorld> PutArg for Dec<T> {
    type In = T;
    fn put(&self, world: &mut World, v: &Vector, value: T) -> Result<(), String> {
        value.put(world, v)
    }
}

pub trait PutSkip {
    type In;
    fn put(&self, world: &mut World, v: &Vector, value: Self::In) -> Result<(), String>;
}

impl<T> PutSkip for &Dec<T> {
    type In = T;
    fn put(&self, _: &mut World, _: &Vector, _: T) -> Result<(), String> {
        Ok(())
    }
}

/// A component member as the probe encodes it (an entity as its net id).
pub trait Leaf: Sized {
    fn to_v(&self, world: &World) -> V;
    fn from_json(v: &Value, world: &World) -> Result<Self, String>;
}

macro_rules! plain_leaf {
    ($($t:ty),*) => {$(
        impl Leaf for $t {
            fn to_v(&self, _: &World) -> V {
                V::from(*self)
            }
            fn from_json(v: &Value, _: &World) -> Result<Self, String> {
                <$t as super::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))
            }
        }
    )*};
}

plain_leaf!(f32, f64, bool, i32, rsf_physics::Vec3, rsf_physics::Quat);

impl<const N: usize> Leaf for [f32; N] {
    fn to_v(&self, _: &World) -> V {
        V::Floats(self.to_vec())
    }
    fn from_json(v: &Value, _: &World) -> Result<Self, String> {
        super::arg::floats::<N>(v).ok_or_else(|| format!("can't decode {v}"))
    }
}

impl Leaf for u64 {
    fn to_v(&self, _: &World) -> V {
        V::Id(*self)
    }
    fn from_json(v: &Value, _: &World) -> Result<Self, String> {
        <u64 as super::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))
    }
}

impl Leaf for String {
    fn to_v(&self, _: &World) -> V {
        V::Str(self.clone())
    }
    fn from_json(v: &Value, _: &World) -> Result<Self, String> {
        v.as_str().map(str::to_owned).ok_or_else(|| format!("can't decode {v}"))
    }
}

impl Leaf for Option<String> {
    fn to_v(&self, w: &World) -> V {
        self.as_ref().map_or(V::Null, |s| s.to_v(w))
    }
    fn from_json(v: &Value, w: &World) -> Result<Self, String> {
        if v.is_null() { Ok(None) } else { String::from_json(v, w).map(Some) }
    }
}

impl Leaf for Vec<Entity> {
    fn to_v(&self, world: &World) -> V {
        V::Json(self.iter().map(|&e| V::ent(world, e).json()).collect())
    }
    fn from_json(v: &Value, world: &World) -> Result<Self, String> {
        let all = v.as_array().ok_or_else(|| format!("not a list: {v}"))?;
        all.iter().map(|v| Option::<Entity>::from_json(v, world)?.ok_or_else(|| "a null in a list of entities".to_owned())).collect()
    }
}

impl Leaf for u32 {
    fn to_v(&self, _: &World) -> V {
        V::Int(i64::from(*self))
    }
    fn from_json(v: &Value, _: &World) -> Result<Self, String> {
        <u32 as super::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))
    }
}

impl Leaf for Option<Entity> {
    fn to_v(&self, world: &World) -> V {
        self.map_or(V::Null, |e| V::ent(world, e))
    }
    fn from_json(v: &Value, world: &World) -> Result<Self, String> {
        let Some(id) = v.as_u64() else { return if v.is_null() { Ok(None) } else { Err(format!("not a net id: {v}")) } };
        world.resource::<NetIndex>().0.get(&NetId(id)).copied().map(Some).ok_or_else(|| format!("net id {id} not built"))
    }
}

/// `watch::Field`s for members of component `$comp` on the host entity, by vanilla path from the
/// host (`"myAI.leftGun.lastBurstTime" => |h| h.guns[0].last_burst`): read and set through [`Leaf`].
#[macro_export]
macro_rules! part_fields {
    ($comp:ty { $($path:literal => |$h:ident| $place:expr;)* }) => {$(
        $crate::probe::inventory::submit! {
            $crate::watch::Field {
                path: $path,
                read: |w, e| w.get::<$comp>(e).map(|$h| $crate::vector::Leaf::to_v(&$place, w)),
                set: Some(|w, e, v| {
                    let x = $crate::vector::Leaf::from_json(v, w)?;
                    let mut c = w.get_mut::<$comp>(e).ok_or(concat!("no ", stringify!($comp)))?;
                    let $h = &mut *c;
                    $place = x;
                    Ok(())
                }),
            }
        }
    )*};
}

/// [`part_fields`] for a `Default` component absent until first written (its absence is vanilla's
/// initial value): `(Comp, Host { … })`, on hosts carrying `Host`, read as the default when missing,
/// inserted on set.
#[macro_export]
macro_rules! default_fields {
    ($comp:ty, $host:ty { $($path:literal => |$h:ident| $place:expr;)* }) => {$(
        $crate::probe::inventory::submit! {
            $crate::watch::Field {
                path: $path,
                read: |w, e| {
                    w.get::<$host>(e)?;
                    let c = w.get::<$comp>(e).cloned().unwrap_or_default();
                    let $h = &c;
                    Some($crate::vector::Leaf::to_v(&$place, w))
                },
                set: Some(|w, e, v| {
                    // a type ours models without the host (a player-type NPC) holds the default
                    if w.get::<$host>(e).is_none() {
                        let c = <$comp>::default();
                        let $h = &c;
                        let held = $crate::vector::Leaf::to_v(&$place, w).json() == *v;
                        return if held { Ok(()) } else { Err(concat!("no ", stringify!($host)).into()) };
                    }
                    let x = $crate::vector::Leaf::from_json(v, w)?;
                    let mut c = w.get::<$comp>(e).cloned().unwrap_or_default();
                    {
                        let $h = &mut c;
                        $place = x;
                    }
                    w.entity_mut(e).insert(c);
                    Ok(())
                }),
            }
        }
    )*};
}

/// Read-only `watch::Field`s of hosts carrying `$comp`: prefab constants (`|w| expr` over the world);
/// a vector's pre must already hold vanilla's value.
#[macro_export]
macro_rules! part_consts {
    ($comp:ty { $($path:literal => |$w:ident| $val:expr;)* }) => {$(
        $crate::probe::inventory::submit! {
            $crate::watch::Field {
                path: $path,
                read: |$w, e| $w.get::<$comp>(e).map(|_| $crate::probe::V::from($val)),
                set: None,
            }
        }
    )*};
}

/// The host entity of the vector's `this` (`ent`).
pub fn host(world: &World, v: &Vector) -> Result<Entity, String> {
    let id = v.ent.ok_or("no this")?;
    world.resource::<NetIndex>().0.get(&NetId(id)).copied().ok_or_else(|| format!("net id {id} not built"))
}
