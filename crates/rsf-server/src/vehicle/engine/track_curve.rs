//! A track's curve from its points and tangents: vanilla's `PathInterpolator` and the `WorldSplineData` made over it.

use rsf_physics::Vec3;

use crate::math::cast;
use crate::math::mathf::{clamp, floor_to_int};
use crate::math::unity::{add_v, distance_v, magnitude, normalized_v, scale_v, sub_v};
use crate::truth::trains::SplineData;

fn wide(v: f32) -> f64 {
    f64::from(v)
}

/// port: PathInterpolator.RecalculateTangents
///
/// At least two points.
#[crate::probe::hit]
pub fn tangents(points: &[Vec3]) -> Vec<Vec3> {
    let last = points.len() - 1;
    let circular = distance_v(points[0], points[last]) < 0.1;
    let tangent = |i: usize| {
        let before = if i > 0 { i - 1 } else if circular { last - 1 } else { 0 };
        let after = if i < last { i + 1 } else if circular { 1 } else { last };
        normalized_v(sub_v(points[after], points[before]))
    };
    (0..=last).map(tangent).collect()
}

/// port: PathInterpolator.RecalculateLength
#[crate::probe::hit]
fn length(points: &[Vec3]) -> f32 {
    points.windows(2).fold(0.0, |sum, p| sum + magnitude(sub_v(p[1], p[0])))
}

/// port: PathInterpolator.GetPointCubicHermite
#[crate::probe::hit]
fn point_at(points: &[Vec3], tangents: &[Vec3], length: f32, distance: f32) -> Vec3 {
    let last = points.len() - 1;
    if length == 0.0 {
        return points[0];
    }
    let along = (wide(distance) / wide(length) * wide(last as f32)) as f32;
    if along <= 0.0 {
        return points[0];
    }
    if along >= last as f32 {
        return points[last];
    }
    let i = cast::f32_i32(along);
    let t = along - i as f32;
    let i = i as usize;
    let step = length / points.len() as f32;
    let t2 = t * t;
    let t3 = t * t2;
    let (w, w2, w3) = (wide(t), wide(t2), wide(t3));
    let weighted = |weight: f64, v: Vec3| scale_v(v, weight as f32);
    let start = add_v(weighted(2.0 * w3 - 3.0 * w2 + 1.0, points[i]), weighted(w3 - 2.0 * w2 + w, scale_v(tangents[i], step)));
    let with_end = add_v(start, weighted(-2.0 * w3 + 3.0 * w2, points[i + 1]));
    add_v(with_end, weighted(w3 - w2, scale_v(tangents[i + 1], step)))
}

/// port: WorldSplineData..ctor(WorldSpline)
/// port: WorldSplineData.CreateLookupTable
///
/// At least two points and as many tangents (`WorldSpline.CheckValidity`).
#[crate::probe::hit]
pub fn spline_data(points: &[Vec3], tangents: &[Vec3], lut_interval: f32) -> SplineData {
    let interval = clamp(lut_interval, 0.05, 100.0);
    let last = points.len() - 1;
    let mut data = SplineData { start: points[0], end: points[last], start_tangent: tangents[0], end_tangent: tangents[last], ..Default::default() };
    let path_length = length(points);
    let mut before = points[0];
    add_entry(&mut data, points[0]);
    let mut distance = interval;
    while distance < path_length {
        let at = point_at(points, tangents, path_length, distance);
        data.length += distance_v(at, before);
        add_entry(&mut data, at);
        before = at;
        distance += interval;
    }
    data.length += distance_v(points[last], before);
    add_entry(&mut data, points[last]);
    data
}

/// port: WorldSplineData.AddEntry
///
/// At the curve's length so far.
#[crate::probe::hit]
fn add_entry(data: &mut SplineData, at: Vec3) {
    let entry = floor_to_int(data.length) as usize;
    if data.lut.len() <= entry {
        data.lut.resize(entry + 1, Vec::new());
    }
    data.lut[entry].push((data.length, at));
}
