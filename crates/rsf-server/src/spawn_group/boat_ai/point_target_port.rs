//! `PointTarget` (BoatAI's point `IAITarget`) over target.rs's `Target::Point`. Breadth pass: unwired.

use rsf_physics::Vec3;

use super::target::Target;
use crate::math::{mathf, unity};

/// `new PointTarget(pos, radius = 3)`: the radius is at least 0.1.
pub fn point_target(pos: Vec3, radius: f32) -> Target {
    Target::Point { pos, radius: mathf::max(0.1, radius) }
}

/// port: PointTarget.get_Position
#[crate::probe::hit]
pub fn position(t: &Target) -> Option<Vec3> {
    match *t {
        Target::Point { pos, .. } => Some(pos),
        Target::Player { .. } => None,
    }
}

/// port: PointTarget.IsValid — a position is set.
#[crate::probe::hit]
pub fn is_valid(t: &Target) -> bool {
    position(t).is_some()
}

/// port: PointTarget.IsReached — within the radius of the boat's position.
#[crate::probe::hit]
pub fn is_reached(t: &Target, boat_pos: Vec3) -> bool {
    match *t {
        Target::Point { pos, radius } => unity::distance_v(boat_pos, pos) <= radius,
        Target::Player { .. } => false,
    }
}
