//! `WaterVolume.WaterVolumeBoundsGrid` as `WaterVolumeBurst.TestBurst` reads it (Buoyancy's batched
//! water info). An entry is the volume's OBB and cut-off planes as `WaterVolume.OnEnable` took them,
//! refreshed only by a managed `Test` that passed `waterEnabled`; `TestBurst` never reads
//! `waterEnabled`. So an empty pool's volume, at its spawn pose, still floats what is inside it.
//! TODO(exact): map and monument volumes (no truth); a volume entity moved after spawn; a scaled
//! one; NativeHashSet order within a grid cell (net id order here); Unity's native child
//! transforms and `math.inverse` (ulps at a box face).

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::{Bounds, Obb, dot_managed, rotate_managed};
use rsf_physics::{Quat, Vec3, v3};
use serde_json::Value;

use crate::entity::Networkable;
use crate::truth::Prefabs;
use crate::world::water_level_port::WaterInfo;

/// `NativeGrid` defaults (`new NativeGrid<T>(allocator)`).
const CELL: f32 = 32.0;
const WORLD: f32 = 8096.0;
/// `TestBurst`'s default `queryRadius`.
const QUERY_RADIUS: f32 = 100.0;

/// One grid entry (`WaterVolumeBurstData`).
pub(super) struct Volume {
    cell: (i32, i32),
    uid: u64,
    obb: Obb,
    natural: bool,
    /// Each cut-off plane's world position, rotation and its `up`.
    planes: Vec<(Vec3, Quat, Vec3)>,
}

/// port: NativeGrid.Clamp — truncation, clamped to the grid (`CellColumns` = 253).
#[crate::probe::hit]
fn clamp(input: f32) -> i32 {
    let columns = (WORLD / CELL + 0.5) as i32; // as-ok: constants; the next line is C#'s (int) truncation, clamped
    (input as i32).clamp(0, columns - 1) // clamp-ok: columns is the constant 253
}

fn cell(x: f32) -> i32 {
    clamp((x + WORLD * 0.5) / CELL)
}

/// `NativeGrid.Query`'s cell span on one axis: `(x + Center ± radius) / CellSize`.
fn span(x: f32) -> (i32, i32) {
    (clamp((x + WORLD * 0.5 - QUERY_RADIUS) / CELL), clamp((x + WORLD * 0.5 + QUERY_RADIUS) / CELL))
}

fn f3(v: &Value) -> Option<Vec3> {
    let g = |k: &str| v.get(k)?.as_f64().map(|x| x as f32);
    Some(v3(g("x")?, g("y")?, g("z")?))
}

/// The grid's entries: every live entity whose prefab carries a `WaterVolume`, posed at its
/// current (= spawn) pose, in grid order.
pub(super) fn collect(world: &mut World) -> Vec<Volume> {
    let mut q = world.query::<(Entity, &Networkable)>();
    let ents: Vec<(Entity, u64, u32)> = q.iter(world).map(|(e, n)| (e, n.id.0, n.prefab_id)).collect();
    let mut out = Vec::new();
    for (e, uid, prefab) in ents {
        let Some(rec) = world.resource::<Prefabs>().get(prefab).and_then(|p| p.components.trigger("WaterVolume")).cloned() else { continue };
        let (root_p, root_q) = crate::entity::bounds::world_frame(world, e);
        let tree = crate::truth::bones::tree(world).0.get(&prefab).cloned();
        let node = |name: &str| tree.as_ref().and_then(|t| t.0.get(name)).map(|n| (root_p + rotate_managed(root_q, n.root.pos), rsf_unity::unity::mul(root_q, n.root.rot)));
        let name = rec.get("$path").and_then(Value::as_str).and_then(|p| p.rsplit('/').next()).unwrap_or_default();
        let Some((vp, vq)) = node(name) else { continue };
        let wb = rec.get("WaterBounds");
        let (Some(c), Some(x)) = (wb.and_then(|b| b.get("center")).and_then(f3), wb.and_then(|b| b.get("extents")).and_then(f3)) else { continue };
        let planes = rec
            .get("cutOffPlanes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|r| node(r.as_str()?.strip_prefix("Transform:")?))
            .map(|(p, q)| (p, q, rotate_managed(q, v3(0.0, 1.0, 0.0))))
            .collect();
        out.push(Volume {
            cell: (cell(vp.x), cell(vp.z)),
            uid,
            obb: Obb::new(vp, Vec3::ONE, vq, Bounds { center: c, extents: x }),
            natural: rec.get("naturalSource").and_then(Value::as_bool).unwrap_or(false),
            planes,
        });
    }
    out.sort_by_key(|v| (v.cell, v.uid));
    out
}

/// port: WaterVolumeBurst.CheckCutOffPlanesBurst — inside when below every plane; the lowest
/// plane facing against the volume's `up` bounds the bottom.
#[crate::probe::hit]
fn below_planes(v: &Volume, pos: Vec3) -> Option<f32> {
    let mut bottom = f32::MAX;
    for &(p, q, up) in &v.planes {
        let local = rotate_managed(q.conjugate(), pos - p);
        if up.dot(v.obb.up) < -0.1 {
            bottom = bottom.min(p.y);
        }
        if local.y > 0.0 {
            return None;
        }
    }
    Some(bottom)
}

/// port: WaterVolumeBurst.TestBurst — the first grid entry within `QUERY_RADIUS` cells holding `pos`.
#[crate::probe::hit]
pub(super) fn test(vols: &[Volume], pos: Vec3) -> Option<WaterInfo> {
    let ((x0, x1), (z0, z1)) = (span(pos.x), span(pos.z));
    let near = vols.iter().filter(|v| (x0..=x1).contains(&v.cell.0) && (z0..=z1).contains(&v.cell.1));
    for v in near {
        if !v.obb.contains(pos) {
            continue;
        }
        let Some(bottom_cut) = below_planes(v, pos) else { continue };
        let b = v.obb;
        // Plane(up, position).ClosestPointOnPlane: distance = -Dot(up, position)
        let d = -dot_managed(b.up, b.position);
        let on_plane = pos - b.up * (dot_managed(b.up, pos) + d);
        let top = (on_plane + b.up * b.extents.y).y;
        let bottom = (on_plane - b.up * b.extents.y).y.max(bottom_cut);
        return Some(WaterInfo {
            is_valid: true,
            artifical_water: !v.natural,
            current_depth: (top - pos.y).max(0.0),
            overall_depth: (top - bottom).max(0.0),
            surface_level: top,
            ..WaterInfo::default()
        });
    }
    None
}
