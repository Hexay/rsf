//! Door-gate bake volumes (`RustNavDoorGates.BuildBakeVolumes`): a gate door's leaf rest slabs
//! (area 6) and doorway (area 3) as `NavMeshBuildVolume` prisms marked into the compact heightfield.
//! Inputs are truth `doornav.json` (tools/truth `DoorNavDump`), door-local `Bounds`.

use super::params::{Bounds, BuildVolume};
use super::tile::{Mat4, mul_point};

/// `RustNavDoorGates.apertureHalfThickness` / `apertureStepOver`.
pub const APERTURE_HALF_THICKNESS: f32 = 0.5;
pub const APERTURE_STEP_OVER: f32 = 0.5;

/// A gate door's measured nav state (`Door.navGate*`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gate {
    /// `navGateApertureRawLocal`.
    pub aperture_raw: Bounds,
    /// `navGateApertureLocal` (`RefreshNavAperture`).
    pub aperture: Bounds,
    /// `GetNavLeafRestSlabs` (empty without a swing leaf).
    pub leaf_slabs: Vec<Bounds>,
}

/// port: Door.RefreshNavAperture
pub fn aperture_of(raw: &Bounds) -> Bounds {
    rsf_vectors::cover::hit("Door.RefreshNavAperture");
    let mut e = raw.extents;
    if e[0] <= e[2] {
        e[0] = e[0].max(APERTURE_HALF_THICKNESS);
    } else {
        e[2] = e[2].max(APERTURE_HALF_THICKNESS);
    }
    let mut min = [raw.center[0] - e[0], raw.center[1] - e[1], raw.center[2] - e[2]];
    let max = [raw.center[0] + e[0], raw.center[1] + e[1], raw.center[2] + e[2]];
    min[1] -= 0.6;
    let mut b = Bounds::default();
    b.set_min_max(min, max);
    b
}

/// port: Door.IsNavGateMovingCollider
/// `moving` is the door's `navGateMovingColliders` (`None` while unset); `C` is the host's collider handle.
pub fn is_nav_gate_moving_collider<C: PartialEq>(moving: Option<&[C]>, col: &C) -> bool {
    moving.is_some_and(|m| m.contains(col))
}

/// port: Door.TryGetNavDoorwayBakeVolume
pub fn doorway_bake(g: &Gate, agent_radius: f32) -> Bounds {
    let (mut min, mut max) = (g.aperture.min(), g.aperture.max());
    let (e, c) = (g.aperture_raw.extents, g.aperture_raw.center);
    let axis = if e[0] <= e[2] { 0 } else { 2 };
    let n = (e[axis] + agent_radius).min(g.aperture.extents[axis]);
    min[axis] = c[axis] - n;
    max[axis] = c[axis] + n;
    max[1] = min[1].max(max[1] - APERTURE_STEP_OVER);
    let mut b = Bounds::default();
    b.set_min_max(min, max);
    b
}

/// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.BuildDoorVolume
/// The local box's 8 corners to world, their XZ convex hull (monotone chain) and Y range.
pub fn volume(local: &Bounds, m: &Mat4, area: i32) -> BuildVolume {
    let mut v = BuildVolume { area, hmin: f32::MAX, hmax: f32::MIN, ..Default::default() };
    let e = local.extents;
    let mut pts = [[0f32; 2]; 8];
    for (i, p) in pts.iter_mut().enumerate() {
        let s = |bit: usize, x: f32| if i & bit != 0 { x } else { -x };
        let c = [local.center[0] + s(1, e[0]), local.center[1] + s(2, e[1]), local.center[2] + s(4, e[2])];
        let w = mul_point(m, c);
        *p = [w.x, w.z];
        v.hmin = v.hmin.min(w.y);
        v.hmax = v.hmax.max(w.y);
    }
    for j in 1..8 {
        let x = pts[j];
        let mut k = j as i32 - 1;
        while k >= 0 && (pts[k as usize][0] > x[0] || (pts[k as usize][0] == x[0] && pts[k as usize][1] > x[1])) {
            pts[k as usize + 1] = pts[k as usize];
            k -= 1;
        }
        pts[(k + 1) as usize] = x;
    }
    let cross = |o: [f32; 2], a: [f32; 2], b: [f32; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut hull = [[0f32; 2]; 16];
    let mut n = 0usize;
    for &p in &pts {
        while n >= 2 && cross(hull[n - 2], hull[n - 1], p) <= 0.0 {
            n -= 1;
        }
        hull[n] = p;
        n += 1;
    }
    let lower = n + 1;
    for &p in pts[..7].iter().rev() {
        while n >= lower && cross(hull[n - 2], hull[n - 1], p) <= 0.0 {
            n -= 1;
        }
        hull[n] = p;
        n += 1;
    }
    n -= 1;
    v.nverts = n.min(8) as i32;
    for (l, h) in hull.iter().take(v.nverts as usize).enumerate() {
        v.verts[l * 3] = h[0];
        v.verts[l * 3 + 2] = h[1];
    }
    v
}

/// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.BuildBakeVolumes
/// Leaf slabs (area 6), then the doorway (area 3); the leaf count.
pub fn bake_volumes(g: &Gate, m: &Mat4, agent_radius: f32) -> (Vec<BuildVolume>, usize) {
    let mut out: Vec<BuildVolume> = g.leaf_slabs.iter().map(|s| volume(s, m, 6)).collect();
    let leaves = out.len();
    out.push(volume(&doorway_bake(g, agent_radius), m, 3));
    (out, leaves)
}
