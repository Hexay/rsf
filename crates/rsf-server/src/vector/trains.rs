//! A `WorldSplineData` `this` (a plain class, no host) as truth's [`SplineData`]: the one with
//! vanilla's `Length` and end points, bit for bit.

use bevy_ecs::prelude::World;
use rsf_physics::Vec3;
use serde_json::{Map, Value};

use super::{Cx, FromProbe, FromValue};
use crate::truth::trains::{SplineData, TrainTracks};

fn point(v: &Map<String, Value>, i: usize) -> Option<Vec3> {
    v.get("inputPoints")?.get(i).and_then(Vec3::from_value)
}

/// The truth spline a recorded `WorldSplineData` node's fields name.
pub(crate) fn spline_of(world: &World, v: &Map<String, Value>) -> Result<SplineData, String> {
    let length = v.get("Length").and_then(f32::from_value).ok_or("this: no Length")?;
    let last = v.get("maxPointsIndex").and_then(Value::as_u64).ok_or("this: no maxPointsIndex")? as usize;
    let (start, end) = (point(v, 0).ok_or("this: no inputPoints")?, point(v, last).ok_or("this: no end point")?);
    let tracks = world.get_resource::<TrainTracks>().ok_or("no truth trains")?;
    let same = |a: Vec3, b: Vec3| [a.x, a.y, a.z].map(f32::to_bits) == [b.x, b.y, b.z].map(f32::to_bits);
    tracks
        .datas
        .iter()
        .find(|d| d.length.to_bits() == length.to_bits() && same(d.start, start) && same(d.end, end))
        .cloned()
        .ok_or_else(|| "this: no truth spline with its length and end points".into())
}

impl FromProbe for SplineData {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        let n = cx.this_node().ok_or_else(|| format!("arg {name}: no WorldSplineData this"))?;
        spline_of(cx.world, &n.v)
    }
}
