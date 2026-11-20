//! Probe values, encoded as docs/net/PROBES.md § Record says: floats as their bits in hex.

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use crate::entity::Networkable;

#[derive(Debug, Clone, PartialEq)]
pub enum V {
    Null,
    Bool(bool),
    Int(i64),
    /// A net id or a SteamID.
    Id(u64),
    Str(String),
    F32(f32),
    F64(f64),
    /// Vector2/3, Quaternion (x, y, z, w).
    Floats(Vec<f32>),
    /// Already encoded (rsf-io's traced values).
    Json(Value),
    /// `+rsf.trace` only: resolved to a net id at the step's end (`trace::flush`).
    Ent(Entity),
}

pub fn bits(f: f32) -> String {
    format!("0x{:08x}", f.to_bits())
}

impl V {
    /// An entity as vanilla records a `BaseNetworkable`: its net id, null without one.
    pub fn ent(world: &World, e: Entity) -> Self {
        world.get::<Networkable>(e).map_or(V::Null, |n| V::Id(n.id.0))
    }

    /// An `Ent` as its net id now, not at the step's end.
    pub fn resolved(self, world: &World) -> Self {
        match self {
            V::Ent(e) => V::ent(world, e),
            v => v,
        }
    }

    pub fn json(&self) -> Value {
        match self {
            V::Null => Value::Null,
            V::Bool(b) => Value::Bool(*b),
            V::Int(i) => Value::from(*i),
            V::Id(u) => Value::from(*u),
            V::Str(s) => Value::String(s.clone()),
            V::F32(f) => Value::String(bits(*f)),
            V::F64(d) => Value::String(format!("0x{:016x}", d.to_bits())),
            V::Floats(fs) => Value::Array(fs.iter().map(|&f| Value::String(bits(f))).collect()),
            V::Json(v) => v.clone(),
            V::Ent(e) => Value::String(format!("e{e}")),
        }
    }
}

impl From<bool> for V {
    fn from(b: bool) -> Self {
        V::Bool(b)
    }
}

impl From<i32> for V {
    fn from(i: i32) -> Self {
        V::Int(i.into())
    }
}

impl From<u64> for V {
    fn from(u: u64) -> Self {
        V::Id(u)
    }
}

impl From<f32> for V {
    fn from(f: f32) -> Self {
        V::F32(f)
    }
}

impl From<f64> for V {
    fn from(d: f64) -> Self {
        V::F64(d)
    }
}

impl From<&str> for V {
    fn from(s: &str) -> Self {
        V::Str(s.to_owned())
    }
}

impl From<rsf_physics::Vec3> for V {
    fn from(v: rsf_physics::Vec3) -> Self {
        V::Floats(vec![v.x, v.y, v.z])
    }
}

impl From<crate::math::Vec3> for V {
    fn from(v: crate::math::Vec3) -> Self {
        V::Floats(vec![v.x, v.y, v.z])
    }
}

impl From<rsf_physics::Quat> for V {
    fn from(q: rsf_physics::Quat) -> Self {
        V::Floats(vec![q.x, q.y, q.z, q.w])
    }
}

/// A `Vector2`.
impl From<[f32; 2]> for V {
    fn from(v: [f32; 2]) -> Self {
        V::Floats(v.to_vec())
    }
}

impl<T: Into<V>> From<Option<T>> for V {
    fn from(o: Option<T>) -> Self {
        o.map_or(V::Null, Into::into)
    }
}
