//! A port type that is vanilla's `this` by value (`DamageTypeList`, `Building`): [`by_value!`] names
//! vanilla's field for each of ours; the type decodes from the recorded node and is put back for the
//! compare. A field the method reaches (`Cx::reads`, from `#[methods]`) must be recorded and mapped,
//! else the vector can't run; one it doesn't reach may stay the type's default.

use bevy_ecs::prelude::World;
use rsf_vectors::format::Node;
use rsf_vectors::reason;
use serde_json::{Map, Value};

use super::{Cx, Leaf};

/// `this`'s runtime class, as a [`by_value!`] path.
pub const CLASS: &str = "@class";

impl<'a> Cx<'a> {
    /// The `this` node for a type that maps `ours`.
    pub fn by_value(&self, name: &str, ty: &str, ours: &[&str]) -> Result<&'a Node, String> {
        let n = self.v.this().filter(|_| name == "this").ok_or_else(|| reason::detail(reason::no_decoder(ty), format!("param {name}")))?;
        match self.reads.and_then(|r| r.iter().find(|f| !ours.contains(f))) {
            Some(f) => Err(reason::unmapped(&format!("{ty}.{f}"))),
            None => Ok(n),
        }
    }

    /// Ours' `field`, recorded as `path`; `or` stands in only where the method never reaches it.
    pub fn member<T: Leaf>(&self, n: &Node, (field, path): (&str, &str), or: T) -> Result<T, String> {
        let got = if path == CLASS {
            T::from_json(&n.ty.as_str().into(), self.world)
        } else {
            n.v.get(path).map_or_else(|| Err(reason::unrecorded(path)), |v| T::from_json(v, self.world))
        };
        if self.reads.is_some_and(|r| !r.contains(&field)) { Ok(got.unwrap_or(or)) } else { got }
    }
}

/// `now` at `path` after the call, where the record's own value decodes (else nothing is claimed).
pub fn after<T: Leaf>(world: &World, n: &Node, path: &str, now: &T, out: &mut Map<String, Value>) {
    if n.v.get(path).is_some_and(|v| T::from_json(v, world).is_ok()) {
        out.insert(path.to_owned(), now.to_v(world).resolved(world).json());
    }
}

/// `by_value!(Type, <default>, { field => "vanillaField", … })`.
#[macro_export]
macro_rules! by_value {
    ($ty:ty, $or:expr, { $($f:tt => $path:expr),* $(,)? }) => {
        impl $crate::vector::FromProbe for $ty {
            #[allow(clippy::clone_on_copy)]
            fn from_probe(cx: &mut $crate::vector::Cx, name: &str) -> Result<Self, String> {
                let n = cx.by_value(name, stringify!($ty), &[$(stringify!($f)),*])?;
                let mut t: $ty = $or;
                $(t.$f = cx.member(n, (stringify!($f), $path), t.$f.clone())?;)*
                Ok(t)
            }
        }

        impl $crate::vector::ToWorld for $ty {
            fn put(self, world: &mut $crate::vector::World, v: &$crate::vector::Vector) -> Result<(), String> {
                let Some(n) = v.this().filter(|n| n.id.is_none()) else { return Ok(()) };
                let mut out = Default::default();
                $($crate::vector::by_value::after(world, n, $path, &self.$f, &mut out);)*
                $crate::vector::items::put_this(out);
                Ok(())
            }
        }
    };
}
