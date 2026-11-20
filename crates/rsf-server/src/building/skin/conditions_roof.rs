//! The roof edge and side conditions.

use rsf_physics::v3;

use super::{View, signed_angle};
use crate::building::skin::defs::Shape;

/// port: ModelConditionTest_RoofTop.DoTest — false only when both of this edge's
/// neighbour sockets meet the opposite edge's (`a`↔`c`, `b`↔`d`).
/// port: ModelConditionTest_RoofBottom.DoTest
#[crate::probe::hit]
pub(super) fn roof_edge(v: &View, a: &str, b: &str, c: &str, d: &str) -> bool {
    let meets = |mine: &str, theirs: &str| -> Option<bool> {
        let names = [format!("roof/sockets/neighbour/{mine}"), format!("roof.triangle/sockets/neighbour/{mine}")];
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let conns = v.find(&names)?;
        Some(conns.iter().any(|x| x.name.ends_with(&format!("sockets/neighbour/{theirs}"))))
    };
    let (Some(first), Some(second)) = (meets(a, c), meets(b, d)) else {
        return false;
    };
    !(first && second)
}

/// port: ModelConditionTest_RoofLeft.DoTest
/// port: ModelConditionTest_RoofRight.DoTest
#[crate::probe::hit]
pub(super) fn roof_side(v: &View, angle_type: i32, shape: Shape, left: bool) -> bool {
    let (mine, theirs) = if left { ("4", "3") } else { ("3", "4") };
    let Some(grade) = v.grade(v.e) else {
        return false;
    };
    let names = [format!("roof/sockets/neighbour/{mine}"), format!("roof.triangle/sockets/neighbour/{mine}")];
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let Some(conns) = v.find(&names) else {
        return false;
    };
    let end = format!("sockets/neighbour/{theirs}");
    if angle_type == -1 {
        return !conns.iter().any(|c| c.name.ends_with(&end));
    }
    if conns.is_empty() {
        return false;
    }
    let convex = angle_type > 10;
    let mut result = false;
    for c in &conns {
        let shape_ok = match shape {
            Shape::Any => true,
            Shape::Square => c.name.starts_with("roof/"),
            Shape::Triangle => c.name.starts_with("roof.triangle/"),
        };
        if !c.name.ends_with(&end) || !shape_ok || v.grade(c.other) != Some(grade) {
            continue;
        }
        let a = signed_angle(v.forward(v.e), v.forward(c.other), v3(0.0, 1.0, 0.0));
        let a = if left { a } else { -a };
        let n = angle_type as f32;
        if a < n - 10.0 || a > n + 10.0 {
            if convex {
                return false;
            }
        } else {
            result = true;
        }
    }
    result
}
