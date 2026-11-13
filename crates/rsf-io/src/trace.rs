//! Probe-shaped call records for the vector harness: each ported fn reports itself under vanilla's
//! `Type.Method` and parameter names (rsf_vectors::Trace keeps the direct callees of the checked call).

use serde_json::Value;

use crate::graph::Io;

pub trait ToVal {
    fn to_val(&self) -> Option<Value>;
}

impl ToVal for () {
    fn to_val(&self) -> Option<Value> {
        None
    }
}

impl ToVal for i32 {
    fn to_val(&self) -> Option<Value> {
        Some(Value::from(*self))
    }
}

impl ToVal for bool {
    fn to_val(&self) -> Option<Value> {
        Some(Value::Bool(*self))
    }
}

impl ToVal for f32 {
    fn to_val(&self) -> Option<Value> {
        Some(rsf_vectors::format::f32_val(*self))
    }
}

/// An entity return: its net id, or null.
impl ToVal for Option<u64> {
    fn to_val(&self) -> Option<Value> {
        Some(self.map_or(Value::Null, Value::from))
    }
}

impl ToVal for [f32; 3] {
    fn to_val(&self) -> Option<Value> {
        Some(vec3(*self))
    }
}

/// Runs `body` as vanilla's `f` on `this` (`ent`), recording it when a trace is on.
pub fn traced<R: ToVal>(io: &mut Io, f: &str, ent: Option<u64>, args: impl FnOnce() -> Vec<(&'static str, Value)>, body: impl FnOnce(&mut Io) -> R) -> R {
    if io.trace.is_none() {
        return body(io);
    }
    if let Some(t) = io.trace.as_mut() {
        t.enter(f, ent, &args());
    }
    let r = body(io);
    if let Some(t) = io.trace.as_mut() {
        t.exit(r.to_val());
    }
    r
}

pub fn int(v: i32) -> Value {
    Value::from(v)
}

pub fn flag(v: bool) -> Value {
    Value::Bool(v)
}

pub fn float(v: f32) -> Value {
    rsf_vectors::format::f32_val(v)
}

/// A `Vector3` as the probe writes it.
pub fn vec3(v: [f32; 3]) -> Value {
    Value::Array(v.iter().map(|&x| float(x)).collect())
}
