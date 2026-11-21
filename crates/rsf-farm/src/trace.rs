//! Probe-shaped call records for the vector harness (as rsf-io's `trace`): each ported fn reports
//! itself under vanilla's `Type.Method` and parameter names.

use serde_json::Value;

use crate::model::{Env, Farm};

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

pub type Args = Vec<(&'static str, Value)>;

/// The coverage bit of an untraced port fn (`rsf_vectors::cover`).
#[inline]
pub fn mark(f: &str) {
    rsf_vectors::cover::hit(f);
}

/// Runs `body` as vanilla's `f` on `this` (`ent`), recording it when a trace is on.
pub fn traced<R: ToVal>(
    fm: &mut Farm,
    env: &mut dyn Env,
    f: &str,
    ent: Option<u64>,
    args: impl FnOnce() -> Args,
    body: impl FnOnce(&mut Farm, &mut dyn Env) -> R,
) -> R {
    rsf_vectors::cover::hit(f);
    if fm.trace.is_none() {
        return body(fm, env);
    }
    if let Some(t) = fm.trace.as_mut() {
        t.enter(f, ent, &args());
    }
    let r = body(fm, env);
    if let Some(t) = fm.trace.as_mut() {
        t.exit(r.to_val());
    }
    r
}

pub fn none() -> Args {
    Vec::new()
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

pub fn vec3(v: [f32; 3]) -> Value {
    Value::Array(v.iter().map(|x| float(*x)).collect())
}
