//! `WaterVolume.WaterVolumeBoundsGrid` as `WaterVolumeBurst.TestBurst` reads it (Buoyancy's batched
//! water info). An entry is the volume's OBB and cut-off planes as `WaterVolume.OnEnable` took them,
//! refreshed only by a managed `Test` that passed `waterEnabled`; `TestBurst` never reads
//! `waterEnabled`. So an empty pool's volume, at its spawn pose, still floats what is inside it.
//! `live` and the `test_*`s are the managed `WaterVolume.Test`, at the volume's pose now.
//! TODO(exact): map and monument volumes (no truth); a volume entity moved after spawn; a scaled
//! one; NativeHashSet order within a grid cell (net id order here); Unity's native child
//! transforms and `math.inverse` (ulps at a box face).

use bevy_ecs::prelude::*;
use rsf_physics::layers::layer;
use rsf_physics::vanilla::{Bounds, Obb, dot_managed, rotate_managed};
use rsf_physics::{Quat, QueryFilter, Vec3, v3};
use serde_json::Value;

use crate::building::vis::entity_of;
use crate::entity::Networkable;
use crate::entity::net_cached::{key_cached, of_prefab};
use crate::entity::player::Player;
use crate::physics::Physics;
use crate::truth::Prefabs;
use crate::truth::bones::{BoneTree, Node};
use crate::world::water_level_port::WaterInfo;

/// `NativeGrid` defaults (`new NativeGrid<T>(allocator)`).
const CELL: f32 = 32.0;
const WORLD: f32 = 8096.0;
/// `TestBurst`'s default `queryRadius`.
const QUERY_RADIUS: f32 = 100.0;

/// The [`key_cached`] slot of the prefabs with a volume.
#[derive(PartialEq)]
struct VolumePrefabs;

/// One grid entry (`WaterVolumeBurstData`).
#[derive(Debug)]
pub struct Volume {
    cell: (i32, i32),
    uid: u64,
    obb: Obb,
    natural: bool,
    interest: i32,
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
pub fn collect(world: &mut World) -> Vec<Volume> {
    let prefabs = key_cached(world, VolumePrefabs, |w| {
        let all = w.get_resource::<Prefabs>().into_iter().flat_map(Prefabs::iter);
        all.filter(|p| p.components.trigger("WaterVolume").is_some()).map(|p| p.id).collect::<Vec<u32>>()
    });
    let hosts: Vec<Entity> = prefabs.iter().flat_map(|&id| of_prefab(world, id)).collect();
    posed(world, &hosts)
}

/// `ents`' volumes in grid order.
pub fn posed(world: &mut World, ents: &[Entity]) -> Vec<Volume> {
    crate::truth::bones::tree(world);
    let mut out: Vec<Volume> = ents.iter().filter_map(|&e| volume(world, e, None)).collect();
    out.sort_by_key(|v| (v.cell, v.uid));
    out
}

/// `e`'s volume at its prefab pose, or at `moved`: its world pose now. Needs `bones::tree` loaded.
fn volume(world: &World, e: Entity, moved: Option<(Vec3, Quat)>) -> Option<Volume> {
    let net = world.get::<Networkable>(e)?;
    let rec = record(world, net.prefab_id)?;
    let name = rec.get("$path").and_then(Value::as_str).and_then(|p| p.rsplit('/').next()).unwrap_or_default();
    let (vp, vq) = moved.or_else(|| node(world, e, name))?;
    let wb = rec.get("WaterBounds")?;
    let (c, x) = (wb.get("center").and_then(f3)?, wb.get("extents").and_then(f3)?);
    let planes = rec
        .get("cutOffPlanes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| node(world, e, r.as_str()?.strip_prefix("Transform:")?))
        .map(|(p, q)| (p, q, rotate_managed(q, v3(0.0, 1.0, 0.0))))
        .collect();
    Some(Volume {
        cell: (cell(vp.x), cell(vp.z)),
        uid: net.id.0,
        obb: Obb::new(vp, Vec3::ONE, vq, Bounds { center: c, extents: x }),
        natural: rec.get("naturalSource").and_then(Value::as_bool).unwrap_or(false),
        interest: rec.get("interestLayers").and_then(Value::as_i64).and_then(|m| i32::try_from(m).ok()).unwrap_or(0),
        planes,
    })
}

fn record(world: &World, prefab: u32) -> Option<&Value> {
    world.get_resource::<Prefabs>()?.get(prefab)?.components.trigger("WaterVolume")
}

fn tree_node<'a>(world: &'a World, e: Entity, name: &str) -> Option<&'a Node> {
    world.get_resource::<BoneTree>()?.0.get(&world.get::<Networkable>(e)?.prefab_id)?.0.get(name)
}

/// The world pose of `e`'s prefab transform `name`.
fn node(world: &World, e: Entity, name: &str) -> Option<(Vec3, Quat)> {
    let n = tree_node(world, e, name)?;
    let (p, q) = crate::entity::bounds::world_frame(world, e);
    Some((p + rotate_managed(q, n.root.pos), rsf_unity::unity::mul(q, n.root.rot)))
}

/// The first [`live`] volume, in net id order, whose trigger touches `reach` and that passes `test`; for the entity of
/// net id `owner`, only one whose `interestLayers` took a collider of its own.
pub fn touched(
    world: &World,
    phys: &Physics,
    reach: &rsf_physics::Volume,
    owner: Option<u64>,
    test: impl Fn(&Volume) -> Option<WaterInfo>,
) -> Option<WaterInfo> {
    let mut refs = Vec::new();
    phys.world.trigger_overlap(reach, &QueryFilter::mask(1 << layer::TRIGGER).with_triggers(), &mut refs);
    let mut hosts: Vec<u64> = refs.into_iter().filter_map(|r| Some(phys.world.describe(r)?.1)).filter(|&o| o != 0).collect();
    hosts.sort_unstable();
    hosts.dedup();
    // the query world holds no player's collider
    let player = owner.and_then(|o| entity_of(world, o)).is_some_and(|e| world.get::<Player>(e).is_some());
    let entered = |v: &Volume| owner.is_none_or(|o| player || v.took(phys, o));
    hosts.into_iter().filter_map(|h| live(world, entity_of(world, h)?)).filter(entered).find_map(|v| test(&v))
}

impl Volume {
    fn took(&self, phys: &Physics, owner: u64) -> bool {
        let b = &self.obb;
        let volume = rsf_physics::Volume::Box(rsf_physics::Obb { center: b.position, rotation: b.rotation, half: b.extents });
        phys.world.overlap_owners(&volume, &QueryFilter::mask(self.interest)).contains(&owner)
    }
}

/// port: PaddlingPool.UpdatePoolFillAmount — a pool's volume as its fill level leaves it: its
/// `poolWaterVolume` parent raised (and turned upright); None while empty (`waterEnabled`). Any other
/// entity's: its prefab pose.
#[crate::probe::hit]
pub fn live(world: &World, e: Entity) -> Option<Volume> {
    let prefab = crate::deployable::ctx::prefab(world, e)?;
    record(world, prefab.id)?;
    if !prefab.is("PaddlingPool") {
        return volume(world, e, None);
    }
    let id = crate::io::node_id(world, e)?;
    let fill = rsf_io::pool::fill_level(&world.get_resource::<crate::io::IoState>()?.io, id);
    if fill <= 0.0 {
        return None;
    }
    let field = |n: &str| prefab.io.as_ref()?.get(n);
    let height = |n: &str| field(n).and_then(Value::as_f64).map(|v| v as f32);
    let (parent, child) = (tree_node(world, e, "WaterVolume")?.root, tree_node(world, e, "Volume")?.local?);
    let raised = v3(parent.pos.x, crate::math::mathf::lerp(height("minimumWaterHeight")?, height("maximumWaterHeight")?, fill), parent.pos.z);
    let (p, q) = crate::entity::bounds::world_frame(world, e);
    let upright = field("alignWaterUp").and_then(Value::as_bool).unwrap_or(false);
    let turn = if upright { Quat::IDENTITY } else { rsf_unity::unity::mul(q, parent.rot) };
    let at = p + rotate_managed(q, raised) + rotate_managed(turn, child.pos);
    volume(world, e, Some((at, rsf_unity::unity::mul(turn, child.rot))))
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
pub fn test(vols: &[Volume], pos: Vec3) -> Option<WaterInfo> {
    let ((x0, x1), (z0, z1)) = (span(pos.x), span(pos.z));
    let near = vols.iter().filter(|v| (x0..=x1).contains(&v.cell.0) && (z0..=z1).contains(&v.cell.1));
    near.filter(|v| v.obb.contains(pos)).find_map(|v| surface(v, pos, pos.y))
}

/// The three `WaterVolume.Test` overloads' result once the box holds the query: its water over
/// `center`, for a query whose lowest point is `low`.
fn surface(v: &Volume, center: Vec3, low: f32) -> Option<WaterInfo> {
    let bottom_cut = below_planes(v, center)?;
    let b = v.obb;
    // Plane(up, position).ClosestPointOnPlane: distance = -Dot(up, position)
    let d = -dot_managed(b.up, b.position);
    let on_plane = center - b.up * (dot_managed(b.up, center) + d);
    let top = (on_plane + b.up * b.extents.y).y;
    let bottom = (on_plane - b.up * b.extents.y).y.max(bottom_cut);
    Some(WaterInfo {
        is_valid: true,
        artifical_water: !v.natural,
        current_depth: (top - low).max(0.0),
        overall_depth: (top - bottom).max(0.0),
        surface_level: top,
        ..WaterInfo::default()
    })
}

/// port: WaterVolume.Test(Vector3,Vector3,Single,WaterInfo&) on a [`live`] volume.
#[crate::probe::hit]
pub fn test_along(v: &Volume, start: Vec3, end: Vec3, radius: f32) -> Option<WaterInfo> {
    if v.obb.distance(start) >= radius && v.obb.distance(end) >= radius {
        return None;
    }
    surface(v, rsf_unity::unity::scale_v(start + end, 0.5), start.y.min(end.y) - radius)
}

/// port: WaterVolume.Test(Vector3,WaterInfo&) on a [`live`] volume.
#[crate::probe::hit]
pub fn test_at(v: &Volume, pos: Vec3) -> Option<WaterInfo> {
    v.obb.contains(pos).then(|| surface(v, pos, pos.y)).flatten()
}

/// port: WaterVolume.Test(Bounds,WaterInfo&) on a [`live`] volume.
#[crate::probe::hit]
pub fn test_in(v: &Volume, b: &Bounds) -> Option<WaterInfo> {
    let (lo, hi) = (b.center - b.extents, b.center + b.extents);
    let c = v.obb.position;
    let nearest = v3(c.x.max(lo.x).min(hi.x), c.y.max(lo.y).min(hi.y), c.z.max(lo.z).min(hi.z));
    v.obb.contains(nearest).then(|| surface(v, b.center, lo.y)).flatten()
}
