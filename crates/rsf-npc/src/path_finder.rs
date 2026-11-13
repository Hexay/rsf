//! `BasePathFinder`'s position pickers: random offsets, roam rings around an anchor, flee
//! directions. The navmesh sample and the terrain/water predicates are the owner's
//! `BaseNavigator` ([`PathHost`]).

use rsf_ai::math::{add, rotate, V3};

use crate::draws::Draws;
use crate::math::{clamp, direction_2d, euler_y, mathf_cos, mathf_sin, scale, sign};

pub trait PathHost: Draws {
    /// `navigator.transform.position`.
    fn navigator_position(&mut self) -> V3;
    /// `transform.position` of a live entity (None: destroyed / null).
    fn position(&mut self, id: u64) -> Option<V3>;
    /// `BaseNavigator.GetNearestNavmeshPosition(target, out position, maxRange)`; None = false.
    fn nearest_navmesh_position(&mut self, target: V3, max_range: f32) -> Option<V3>;
    /// `BaseNavigator` terrain/water predicates (biome/topology masks, `MaxWaterDepth`).
    fn is_position_a_biome_requirement(&mut self, p: V3) -> bool;
    fn is_acceptable_water_depth(&mut self, p: V3) -> bool;
    fn is_position_prevent_topology(&mut self, p: V3) -> bool;
    fn is_position_a_biome_preference(&mut self, p: V3) -> bool;
    fn is_position_a_topology_preference(&mut self, p: V3) -> bool;
}

const AROUND: &str = "BasePathFinder.GetRandomPositionAround";
const ROAM: &str = "BasePathFinder.GetBestRoamPosition";
const ANCHOR: &str = "BasePathFinder.GetBestRoamPositionFromAnchor";
const FLEE: &str = "BasePathFinder.GetBestFleePosition";
const TEST_FLEE: &str = "BasePathFinder.TestFleeDirection";

/// port: BasePathFinder.GetRandomPositionAround
pub fn random_position_around(r: &mut dyn Draws, position: V3, min: f32, mut max: f32) -> V3 {
    if max < 0.0 {
        max = 0.0;
    }
    let (cx, cy) = r.inside_unit_circle(AROUND);
    let (vx, vy) = (cx * max, cy * max);
    let x = clamp(vx.abs().max(min), min, max) * sign(vx);
    let z = clamp(vy.abs().max(min), min, max) * sign(vy);
    add(position, [x, 0.0, z])
}

/// port: BasePathFinder.GetPointOnCircle
pub fn point_on_circle(center: V3, radius: f32, degrees: f32) -> V3 {
    let rad = (f64::from(degrees) * f64::from(std::f32::consts::PI / 180.0)) as f32;
    let x = (f64::from(center[0]) + f64::from(radius) * f64::from(mathf_cos(rad))) as f32;
    let z = (f64::from(center[2]) + f64::from(radius) * f64::from(mathf_sin(rad))) as f32;
    [x, center[1], z]
}

/// The four ring samples both roam pickers take: (accepted, preferred).
fn ring(h: &mut dyn PathHost, site: &'static str, anchor: V3, min: f32, max: f32, strict: bool) -> (Vec<V3>, Vec<V3>) {
    let radius = h.range(site, min, max);
    let offset = h.range(site, 0.0, 90.0);
    let (mut all, mut preferred) = (Vec::with_capacity(4), Vec::with_capacity(4));
    let mut deg = 0.0f32;
    while deg < 360.0 {
        let p = point_on_circle(anchor, radius, deg + offset);
        deg += 90.0;
        let Some(pos) = h.nearest_navmesh_position(p, 10.0) else { continue };
        let ok = if strict {
            h.is_position_a_biome_requirement(pos) && h.is_acceptable_water_depth(pos) && !h.is_position_prevent_topology(pos)
        } else {
            h.is_acceptable_water_depth(pos)
        };
        if !ok {
            continue;
        }
        all.push(pos);
        if h.is_position_a_biome_preference(pos) && h.is_position_a_topology_preference(pos) {
            preferred.push(pos);
        }
    }
    (all, preferred)
}

/// port: BasePathFinder.GetBestRoamPosition
pub fn best_roam_position(h: &mut dyn PathHost, anchor: V3, fallback: V3, min: f32, max: f32) -> V3 {
    let (all, preferred) = ring(h, ROAM, anchor, min, max, true);
    if !preferred.is_empty() {
        preferred[h.range_int(ROAM, 0, preferred.len() as i32) as usize]
    } else if !all.is_empty() {
        all[h.range_int(ROAM, 0, all.len() as i32) as usize]
    } else {
        fallback
    }
}

/// port: BasePathFinder.GetBestRoamPositionFromAnchor
pub fn best_roam_position_from_anchor(h: &mut dyn PathHost, anchor: V3, fallback: V3, min: f32, max: f32) -> V3 {
    let (all, preferred) = ring(h, ANCHOR, anchor, min, max, false);
    if h.range(ANCHOR, 0.0, 1.0) <= 0.9 && !preferred.is_empty() {
        preferred[h.range_int(ANCHOR, 0, preferred.len() as i32) as usize]
    } else if !all.is_empty() {
        all[h.range_int(ANCHOR, 0, all.len() as i32) as usize]
    } else {
        fallback
    }
}

/// port: BasePathFinder.GetBestFleePosition
/// Err = vanilla's false with its `out result` (the navigator's position).
pub fn best_flee_position(h: &mut dyn PathHost, flee_from: Option<u64>, min: f32, max: f32) -> Result<V3, V3> {
    let Some(from) = flee_from.and_then(|id| h.position(id)) else { return Err(h.navigator_position()) };
    let dir = direction_2d(h.navigator_position(), from);
    if let Some(p) = test_flee_direction(h, dir, 0.0, min, max) {
        return Ok(p);
    }
    let side = h.range_int(FLEE, 0, 2) == 1;
    for (a, b) in [(45.0, 315.0), (315.0, 45.0), (90.0, 270.0), (270.0, 90.0)] {
        if let Some(p) = test_flee_direction(h, dir, if side { a } else { b }, min, max) {
            return Ok(p);
        }
    }
    let back = (135.0f64 + f64::from(h.range(FLEE, 0.0, 90.0))) as f32;
    test_flee_direction(h, dir, back, min, max).ok_or_else(|| h.navigator_position())
}

/// port: BasePathFinder.TestFleeDirection
fn test_flee_direction(h: &mut dyn PathHost, dir: V3, offset: f32, min: f32, max: f32) -> Option<V3> {
    let nav = h.navigator_position();
    let v = rotate(euler_y(offset), dir);
    let target = add(nav, scale(v, h.range(TEST_FLEE, min, max)));
    let pos = h.nearest_navmesh_position(target, 20.0)?;
    h.is_acceptable_water_depth(pos).then_some(pos)
}
