//! Probe value codecs (floats as bits, vectors as arrays of those) and the scene-object table
//! (`AIPoint` / `AIInformationZone` / `AIMovePointPath` recorded as `{iid, pos, r, wait}`).

use rsf_ai::math::V3;
use rsf_vectors::format::{f32_of, f32_val};
use serde_json::Value;

pub fn f(v: &Value) -> f32 {
    f32_of(v).unwrap_or(0.0)
}

pub fn v3(v: &Value) -> Option<V3> {
    let a = v.as_array()?;
    Some([f32_of(a.first()?)?, f32_of(a.get(1)?)?, f32_of(a.get(2)?)?])
}

pub fn v3_val(p: V3) -> Value {
    Value::Array(p.iter().map(|&x| f32_val(x)).collect())
}

pub fn opt_id(v: Option<u64>) -> Value {
    v.map_or(Value::Null, Value::from)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub iid: i64,
    pub pos: V3,
    pub radius: f32,
    pub wait: f32,
}

/// Handles are `iid` as u64 (the instance id is unique per object for the run).
#[derive(Debug, Clone, Default)]
pub struct Points {
    pub all: Vec<Point>,
}

impl Points {
    pub fn intern(&mut self, v: &Value) -> Option<u64> {
        let o = v.as_object()?;
        let iid = o.get("iid")?.as_i64()?;
        let p = Point {
            iid,
            pos: o.get("pos").and_then(v3).unwrap_or_default(),
            radius: o.get("r").map_or(0.0, f),
            wait: o.get("wait").map_or(0.0, f),
        };
        if !self.all.iter().any(|q| q.iid == iid) {
            self.all.push(p);
        }
        Some(iid as u64)
    }

    pub fn get(&self, h: u64) -> Option<&Point> {
        self.all.iter().find(|p| p.iid as u64 == h)
    }

    /// The recorded form, for a call argument or a written slot.
    pub fn value(&self, h: Option<u64>) -> Value {
        match h.and_then(|h| self.get(h)) {
            None => Value::Null,
            Some(p) => serde_json::json!({ "iid": p.iid, "pos": v3_val(p.pos), "r": f32_val(p.radius), "wait": f32_val(p.wait) }),
        }
    }
}
