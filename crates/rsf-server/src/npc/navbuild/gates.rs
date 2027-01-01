//! `RustNavDoorGates` on the collect side: which door colliders a tile build takes, the gate doors
//! reaching a tile (`CollectGateDoorsReaching`) and their bake volumes. Data: truth doornav.json
//! (tools/truth `DoorNavDump`); docs/server/AI.md § Tile builds.

use std::collections::HashMap;
use std::path::Path;

use bevy_ecs::prelude::*;
use rsf_nav::build::doors::{Gate, aperture_of, bake_volumes};
use rsf_nav::build::params::{Bounds, BuildVolume};
use rsf_nav::build::tile::Mat4;
use serde_json::Value;

use super::statics::Aabb;
use crate::entity::{Networkable, Transform};

/// Door-local centre match tolerance: `InitializeNavGate` measures leaves snapped closed, ours'
/// parts sit at the prefab's serialized pose (mm apart on door.hinged.industrial_a_c).
const TOL: f32 = 1e-2;

struct Prefab {
    gate: Option<Gate>,
    /// `navGateMovingColliders`' door-local bounds centres.
    moving: Vec<[f32; 3]>,
    /// `navGateLeafRegionLocal` when `HasNavSwingLeaf`.
    leaf_region: Option<Bounds>,
    npc_openable: bool,
    /// `navGateLeafReverseSlabStart`, and `canReverseOpen`.
    reverse_start: usize,
    can_reverse: bool,
}

/// A gate door's nav-gate state as `RustNavDoorGates` reads it off the `Door`.
pub struct DoorGeo {
    /// `TryGetNavDoorwayVolume`.
    pub aperture: Bounds,
    /// `TryGetNavLeafRegion` (Some iff `HasNavSwingLeaf`).
    pub leaf_region: Option<Bounds>,
    leaf_slabs: Vec<Bounds>,
    reverse_start: usize,
    can_reverse: bool,
}

impl DoorGeo {
    /// port: Door.GetNavLeafActiveSlabs
    #[crate::probe::hit]
    pub fn active_slabs(&self, reserved1: bool) -> &[Bounds] {
        let n = self.leaf_slabs.len();
        let start = self.reverse_start.min(n);
        if self.can_reverse && reserved1 && self.reverse_start < n { &self.leaf_slabs[start..] } else { &self.leaf_slabs[..start] }
    }

    /// port: RustNavDoorGates.BuildDoorWriteBounds
    #[crate::probe::hit]
    pub fn write_bounds(&self, m: &Mat4) -> Bounds {
        let mut b = transform(&self.aperture, m);
        if let Some(leaf) = &self.leaf_region {
            b.encapsulate(&transform(leaf, m));
        }
        expand(&mut b, 2.0);
        b
    }
}

#[derive(Default)]
pub struct DoorNav {
    prefabs: HashMap<u32, Prefab>,
    /// World doors' raw apertures as measured through their pose (ulps differ per instance).
    raw: Vec<([f32; 3], Bounds)>,
    /// World shape centres of the dumped world doors' non-source colliders: monument-nested doors'
    /// colliders sit in the monument's baked parts, not under a door entity.
    world_parts: Vec<[f32; 3]>,
}

fn f(v: &Value) -> Option<f32> {
    v.as_f64().map(|x| x as f32)
}

fn v3(v: &Value) -> Option<[f32; 3]> {
    Some([f(&v[0])?, f(&v[1])?, f(&v[2])?])
}

fn bounds(v: &Value) -> Option<Bounds> {
    Some(Bounds { center: v3(&v[0])?, extents: v3(&v[1])? })
}

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= TOL)
}

/// `rsf_deploy::doors::bounds::transform` on rsf-nav's column-major matrix.
fn transform(b: &Bounds, m: &Mat4) -> Bounds {
    use rsf_deploy::doors::bounds;
    let rows: bounds::Mat4 = std::array::from_fn(|r| std::array::from_fn(|c| m[c][r]));
    let t = bounds::transform(&bounds::Bounds { center: b.center, extents: b.extents }, &rows);
    Bounds { center: t.center, extents: t.extents }
}

pub(super) fn expand(b: &mut Bounds, amount: f32) {
    b.extents = b.extents.map(|e| e + amount * 0.5);
}

impl DoorNav {
    pub fn load(path: &Path) -> Option<Self> {
        let d: Value = serde_json::from_slice(&std::fs::read(path).ok()?).map_err(|e| tracing::warn!("doornav.json: {e}")).ok()?;
        let mut out = Self::default();
        for p in d["prefabs"].as_array()? {
            let Some(id) = p["prefabID"].as_u64() else { continue };
            let gate = (p["isNavGate"] == true).then(|| {
                let slabs = p["leafRestSlabs"].as_array().map(|a| a.iter().filter_map(bounds).collect()).unwrap_or_default();
                bounds(&p["apertureRaw"]).map(|raw| Gate { aperture_raw: raw, aperture: aperture_of(&raw), leaf_slabs: slabs })
            });
            let cs = p["colliders"].as_array().into_iter().flatten();
            let moving = cs.filter(|c| c["moving"] == true).filter_map(|c| v3(&c["localBounds"][0])).collect();
            let leaf_region = (p["hasNavSwingLeaf"] == true).then(|| bounds(&p["leafRegion"])).flatten();
            let npc_openable = p["isNpcOpenable"] == true;
            let reverse_start = p["leafReverseSlabStart"].as_u64().unwrap_or(0) as usize;
            let can_reverse = p["canReverseOpen"] == true;
            out.prefabs.insert(id as u32, Prefab { gate: gate.flatten(), moving, leaf_region, npc_openable, reverse_start, can_reverse });
        }
        for w in d["doors"].as_array()? {
            if let (true, Some(p), Some(b)) = (w["isNavGate"] == true, v3(&w["position"]), bounds(&w["apertureRaw"])) {
                out.raw.push((p, b));
            }
            out.world_parts.extend(world_parts(&out, &d, w).unwrap_or_default());
        }
        tracing::info!("navbuild: {} door prefabs, {} gates", out.prefabs.len(), out.prefabs.values().filter(|p| p.gate.is_some()).count());
        Some(out)
    }

    /// A map static collider (world shape centre `c`) that is a world door's non-source collider.
    pub fn is_world_door_part(&self, c: [f32; 3]) -> bool {
        self.world_parts.iter().any(|&p| close(p, c))
    }

    pub fn is_gate(&self, prefab: u32) -> bool {
        self.prefabs.get(&prefab).is_some_and(|p| p.gate.is_some())
    }

    /// Whether a door prefab's collider (door-local shape centre `local`) is a tile source
    /// (`DoInitialWorkOnMainThread`): not a gate's moving collider, nothing of an NPC-openable
    /// non-gate door. `openable`: the live `IsNpcOpenable` (None: the prefab's).
    pub fn is_source(&self, prefab: u32, local: [f32; 3], openable: Option<bool>) -> bool {
        let Some(p) = self.prefabs.get(&prefab) else { return true };
        match p.gate {
            Some(_) => !p.moving.iter().any(|&m| close(m, local)),
            None => !openable.unwrap_or(p.npc_openable),
        }
    }

    /// The door's gate state at `pos` (the world dump's measured raw aperture when it has one).
    fn gate(&self, prefab: u32, pos: [f32; 3]) -> Option<Gate> {
        let mut g = self.prefabs.get(&prefab)?.gate.clone()?;
        if let Some((_, raw)) = self.raw.iter().find(|(p, _)| close(*p, pos)) {
            g.aperture = aperture_of(raw);
            g.aperture_raw = *raw;
        }
        Some(g)
    }

    /// The gate door `prefab` at `pos`, as `RustNavDoorGates` sees it.
    pub fn geo(&self, prefab: u32, pos: [f32; 3]) -> Option<DoorGeo> {
        let p = self.prefabs.get(&prefab)?;
        let g = self.gate(prefab, pos)?;
        Some(DoorGeo { aperture: g.aperture, leaf_region: p.leaf_region, leaf_slabs: g.leaf_slabs, reverse_start: p.reverse_start, can_reverse: p.can_reverse })
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.TryGetDoorWriteBounds — `allDoors`' cache keeps what
    /// BuildDoorWriteBounds gives for the same matrix, so this builds each time; None = no doorway.
    #[crate::probe::hit]
    pub fn try_get_door_write_bounds(&self, prefab: u32, pos: [f32; 3], m: &Mat4) -> Option<Bounds> {
        Some(self.geo(prefab, pos)?.write_bounds(m))
    }
}

/// World door `w`'s colliders `is_source` rejects, as world centres (its row-major matrix).
fn world_parts(dn: &DoorNav, d: &Value, w: &Value) -> Option<Vec<[f32; 3]>> {
    let prefab = w["prefabID"].as_u64()? as u32;
    let m: Vec<f32> = w["localToWorld"].as_array()?.iter().filter_map(f).collect();
    let p = d["prefabs"].as_array()?.iter().find(|p| p["prefabID"].as_u64() == Some(u64::from(prefab)))?;
    let cs = p["colliders"].as_array()?.iter().filter(|c| c["trigger"] == false).filter_map(|c| v3(&c["localBounds"][0]));
    let rejected = cs.filter(|&l| !dn.is_source(prefab, l, None));
    Some(rejected.map(|l| std::array::from_fn(|r| m[r * 4] * l[0] + m[r * 4 + 1] * l[1] + m[r * 4 + 2] * l[2] + m[r * 4 + 3])).collect())
}

/// A gate door in a tile's set: its gate state and `localToWorldMatrix`.
#[derive(Clone)]
pub struct GateDoor {
    pub entity: Entity,
    pub gate: Gate,
    pub m: Mat4,
}

/// The gate door `e` (prefab `prefab`, pose `m`), if it is one.
pub fn gate_door(dn: &DoorNav, world: &World, e: Entity, prefab: u32, m: Mat4) -> Option<GateDoor> {
    let pos = world.get::<Transform>(e)?.position;
    Some(GateDoor { entity: e, gate: dn.gate(prefab, [pos.x, pos.y, pos.z])?, m })
}

/// A gate door as `doorGrid` holds it.
pub(super) struct GridDoor {
    cell: [i32; 2],
    pos: [f32; 3],
    write: Option<Bounds>,
    door: GateDoor,
}

/// The ground region a tile's doors are looked for in: `aabb` and 10 m round it.
struct Region(Bounds);

fn cell(x: f32) -> i32 {
    crate::math::mathf::floor_to_int(x / 32.0)
}

impl Region {
    fn of(aabb: &Aabb) -> Self {
        let mut b = Bounds::default();
        b.set_min_max(aabb.0, aabb.1);
        expand(&mut b, 10.0);
        Self(b)
    }

    fn has_cell(&self, c: [i32; 2]) -> bool {
        let (lo, hi) = (self.0.min(), self.0.max());
        (cell(lo[0])..=cell(hi[0])).contains(&c[0]) && (cell(lo[2])..=cell(hi[2])).contains(&c[1])
    }
}

#[derive(PartialEq)]
struct GateEntities;

/// The gate doors standing in a cell `within` takes, in `doorGrid` order (32 m cells, x-major; net id within a
/// cell, as `Register` runs at spawn).
pub(super) fn grid_doors(dn: &DoorNav, world: &mut World, pose: impl Fn(&World, Entity) -> Mat4, within: impl Fn([i32; 2]) -> bool) -> Vec<GridDoor> {
    if !dn.prefabs.values().any(|p| p.gate.is_some()) {
        return Vec::new();
    }
    let all: std::sync::Arc<Vec<(u64, Entity, u32)>> = crate::entity::net_cached::net_cached(world, GateEntities, |w| {
        let gates = crate::entity::net_cached::of_prefab_ids(w, |id| dn.is_gate(id));
        gates.into_iter().filter_map(|(id, e)| Some((id, e, w.get::<Networkable>(e)?.prefab_id))).collect()
    });
    type Found = ([i32; 2], u64, Entity, u32, [f32; 3]);
    let mut found: Vec<Found> = all
        .iter()
        .filter_map(|&(id, e, prefab)| {
            let t = world.get::<Transform>(e)?.position;
            let p = [t.x, t.y, t.z];
            Some(([cell(p[0]), cell(p[2])], id, e, prefab, p))
        })
        .filter(|f| within(f.0))
        .collect();
    found.sort_unstable_by_key(|x| (x.0, x.1));
    let door = |(cell, _, e, prefab, pos)| {
        let m = pose(world, e);
        Some(GridDoor { cell, pos, write: dn.try_get_door_write_bounds(prefab, pos, &m), door: gate_door(dn, world, e, prefab, m)? })
    };
    found.into_iter().filter_map(door).collect()
}

/// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.CollectGateDoorsReaching
/// Appends those of `doors` whose write bounds reach the tile `aabb` (+10) not yet in `set`.
#[crate::probe::hit]
pub(super) fn collect_reaching(doors: &[GridDoor], aabb: &Aabb, set: &mut Vec<GateDoor>) {
    let region = Region::of(aabb);
    let (lo, hi) = (region.0.min(), region.0.max());
    for d in doors.iter().filter(|d| region.has_cell(d.cell)) {
        // port: RustNavDoorGates.DoorReachTouches
        if set.iter().any(|g| g.entity == d.door.entity) || !(0..3).all(|i| d.pos[i] >= lo[i] - 6.0 && d.pos[i] <= hi[i] + 6.0) {
            continue;
        }
        if d.write.is_some_and(|b| b.intersects(&region.0)) {
            set.push(d.door.clone());
        }
    }
}

/// [`grid_doors`] for the one tile `aabb`.
pub(super) fn doors_near(dn: &DoorNav, world: &mut World, aabb: &Aabb, pose: impl Fn(&World, Entity) -> Mat4) -> Vec<GridDoor> {
    let region = Region::of(aabb);
    grid_doors(dn, world, pose, |c| region.has_cell(c))
}

/// The set's `GetBakeVolumes`: every door's leaf slabs, then every doorway.
pub fn volumes(set: &[GateDoor], agent_radius: f32) -> Vec<BuildVolume> {
    let all: Vec<(Vec<BuildVolume>, usize)> = set.iter().map(|g| bake_volumes(&g.gate, &g.m, agent_radius)).collect();
    let leaves = all.iter().flat_map(|(v, n)| v[..*n].iter().cloned());
    leaves.chain(all.iter().flat_map(|(v, n)| v[*n..].iter().cloned())).collect()
}
