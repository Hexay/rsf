//! `WorldSplineData`'s end points and `WorldSpline.GetPointCubicHermiteWorld`, over truth
//! trains.json (`train_track`). Breadth pass: unwired.

use rsf_physics::Vec3;

use super::train_track::{point_and_tangent, point_and_tangent_world};
use crate::truth::trains::{SplineData, TrainTracks};

/// port: WorldSplineData.GetStartPoint — `inputPoints[0]`.
#[crate::probe::hit]
pub fn get_start_point(d: &SplineData) -> Vec3 {
    d.start
}

/// port: WorldSplineData.GetEndPoint — `inputPoints[maxPointsIndex]`.
#[crate::probe::hit]
pub fn get_end_point(d: &SplineData) -> Vec3 {
    d.end
}

/// port: WorldSplineData.GetStartTangent
#[crate::probe::hit]
pub fn get_start_tangent(d: &SplineData) -> Vec3 {
    d.start_tangent
}

/// port: WorldSplineData.GetEndTangent
#[crate::probe::hit]
pub fn get_end_tangent(d: &SplineData) -> Vec3 {
    d.end_tangent
}

/// port: WorldSplineData.GetPointCubicHermite
#[crate::probe::hit]
pub fn get_point_cubic_hermite(d: &SplineData, distance: f32) -> Vec3 {
    point_and_tangent(d, distance).0
}

/// port: WorldSpline.GetPointCubicHermiteWorld(Single) — `GetData()`'s point, `TransformPoint`ed.
#[crate::probe::hit]
pub fn get_point_cubic_hermite_world(t: &TrainTracks, s: usize, distance: f32) -> Vec3 {
    point_and_tangent_world(t, s, distance).0
}
