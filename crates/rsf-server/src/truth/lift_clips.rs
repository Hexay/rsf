//! `liftclips.json` (truth `liftclips`): each `Lift` prefab's way up and down as its animator plays it: the clip's
//! length, the trigger child's bone along it, and the cabin's trigger box.

use std::sync::Arc;

use rsf_physics::{Quat, Vec3, v3};
use serde_json::Value;

use super::prefabs::Prefabs;
use super::world_bounds::bits;
use crate::Error;

pub const FILE: &str = "liftclips.json";

/// One animator state: seconds, and the bone's pose under the lift by normalizedTime.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub length: f32,
    pub frames: Vec<(f32, Vec3, Quat)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiftFields {
    pub reset_delay: f32,
    /// `triggerPrefab`, `triggerBone`
    pub trigger: u32,
    pub bone: u32,
    /// The trigger child's collider under it: centre, size.
    pub cabin: (Vec3, Vec3),
    pub up: Clip,
    pub down: Clip,
}

impl LiftFields {
    pub fn clip(&self, open: bool) -> &Clip {
        if open { &self.up } else { &self.down }
    }
}

impl Clip {
    pub fn at(&self, n: f32) -> (Vec3, Quat) {
        let i = self.frames.partition_point(|f| f.0 <= n);
        let pose = |f: &(f32, Vec3, Quat)| (f.1, f.2);
        match (i.checked_sub(1).and_then(|i| self.frames.get(i)), self.frames.get(i)) {
            (Some(a), Some(b)) => {
                let t = (n - a.0) / (b.0 - a.0);
                (a.1 + (b.1 - a.1) * t, rsf_unity::unity::native::slerp(a.2, b.2, t))
            }
            (Some(a), None) | (None, Some(a)) => pose(a),
            (None, None) => (Vec3::ZERO, Quat::IDENTITY),
        }
    }
}

fn floats<const N: usize>(v: &Value) -> Option<[f32; N]> {
    v.as_array()?.iter().map(bits).collect::<Option<Vec<_>>>()?.try_into().ok()
}

fn clip(v: &Value) -> Option<Clip> {
    let pose = |n: f32, v: &Value| {
        let [x, y, z, qx, qy, qz, qw] = floats(v)?;
        Some((n, v3(x, y, z), Quat { x: qx, y: qy, z: qz, w: qw }))
    };
    let mut frames = v["frames"].as_array()?.iter().map(|f| pose(bits(&f[0])?, &f[1])).collect::<Option<Vec<_>>>()?;
    frames.push(pose(1.0, &v["end"])?);
    Some(Clip { length: v["length"].as_f64()? as f32, frames })
}

fn lift(row: &Value) -> Option<LiftFields> {
    let [cx, cy, cz, sx, sy, sz] = floats(&row["cabin"])?;
    Some(LiftFields {
        reset_delay: row["resetDelay"].as_f64()? as f32,
        trigger: u32::try_from(row["trigger"].as_u64()?).ok()?,
        bone: u32::try_from(row["bone"].as_u64()?).ok()?,
        cabin: (v3(cx, cy, cz), v3(sx, sy, sz)),
        up: clip(&row["open"])?,
        down: clip(&row["close"])?,
    })
}

/// Fails on a row it can't read.
pub fn apply(prefabs: &mut Prefabs, json: &str) -> Result<(), Error> {
    let bad = |m: &str| format!("{FILE}: {m}");
    let rows: Vec<Value> = serde_json::from_str(json).map_err(|e| bad(&e.to_string()))?;
    for row in rows {
        let id = row["prefabID"].as_u64().and_then(|id| u32::try_from(id).ok()).ok_or_else(|| bad("row without prefabID"))?;
        let f = lift(&row).ok_or_else(|| bad(&format!("prefab {id}")))?;
        if let Some(p) = prefabs.get_mut(id) {
            p.fields.base.lift = Some(Arc::new(f));
        }
    }
    Ok(())
}
