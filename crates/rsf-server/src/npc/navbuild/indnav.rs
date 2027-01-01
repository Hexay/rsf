//! `IndependantNavmesh` registry: the scene's independent navmeshes (oil rigs, underwater labs,
//! mission dungeons) from truth `indnav.json` (tools/truth IndNavDump), each a `RustNavmesh` tile
//! grid over `GetBounds()` with the default navmesh's build params (docs/server/AI.md
//! § Independent navmeshes). Missing file = none (vanilla's `AnyRegistered` false).

use crate::animal::brain::Excl;
use rsf_ai::agent::space::NavSpace;
use rsf_nav::NavMesh;
use rsf_nav::build::params::{Bounds, BuildParams, Grid, Payload};
use rsf_physics::{Vec3, quat, v3};
use serde::Deserialize;

/// A tile of the default navmesh (`None`) or of independent navmesh `i`.
pub type NavTile = (Option<usize>, [i32; 2]);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Live {
    root: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    entity: Option<serde_json::Value>,
    position: [f32; 3],
    rotation: [f32; 4],
    size: [f32; 3],
    can_move: bool,
    force_hi_res: bool,
    active: bool,
}

/// An entity prefab's `IndependantNavmesh` in root space (indnav.json `prefabs`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrefabNav {
    #[serde(rename = "prefabID")]
    pub prefab_id: u32,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub size: [f32; 3],
    pub can_move: bool,
    pub build_on_enable: bool,
    pub force_hi_res: bool,
}

#[derive(Debug, Deserialize)]
pub struct File {
    live: Vec<Live>,
    #[serde(default)]
    prefabs: Vec<PrefabNav>,
}

/// One registered independent navmesh.
#[derive(Debug, Clone)]
pub struct IndNav {
    /// `debugName` (the transform's root name).
    pub name: String,
    pub grid: Grid,
    pub can_move: bool,
    pub force_hi_res: bool,
    /// `RemoveNavmesh` ran (its slot stays: indices are shared with `IndMesh`).
    pub removed: bool,
    /// `canMove`: nav space at the build pose (ours never move after it).
    pub space: Option<NavSpace>,
}

impl IndNav {
    /// A navmesh over `GetBounds()` at `pos`/`rot` with the default's `payload`.
    pub fn new(name: String, pos: Vec3, rot: [f32; 4], size: [f32; 3], can_move: bool, force_hi_res: bool, payload: &Payload) -> Self {
        let bounds = get_bounds(pos, size, rot);
        let p = Payload { bounds, tile_num: tile_num(&bounds, &payload.params), ..*payload };
        let space = can_move.then(|| super::space::at_build(pos, rot)).flatten();
        IndNav { name, grid: Grid::new(p), can_move, force_hi_res, removed: false, space }
    }

    /// Its native half (`CreateEmptyNavMesh`); without `rsf.rustnative` not valid.
    pub fn mesh(&self, lib: Option<&std::path::Path>) -> IndMesh {
        let nav = lib.and_then(|l| NavMesh::empty(l, self.grid.p).map_err(|e| tracing::warn!("navbuild {}: {e}", self.name)).ok());
        let [nx, ny] = self.grid.p.tile_num;
        IndMesh { nav: nav.map(Excl::new), bounds: self.grid.p.bounds, tiles: (nx * ny) as usize, built: Default::default(), space: self.space }
    }

    /// Every tile, row by row (`RustNavmesh`'s constructor enqueue).
    pub fn tiles(&self, i: usize) -> impl Iterator<Item = NavTile> {
        let [nx, ny] = self.grid.p.tile_num;
        (0..ny).flat_map(move |y| (0..nx).map(move |x| (Some(i), [x, y])))
    }
}

/// `IndependantNavmesh.navmeshLookup` (registration order = the dump's path order, then runtime
/// `AddNavmesh`), and the entity prefabs' navmeshes by prefab id.
#[derive(Debug, Default)]
pub struct IndNavs(pub Vec<IndNav>, pub std::collections::HashMap<u32, PrefabNav>);

/// An independent navmesh's native half, indexed as `IndNavs` (held by `NpcAi` with the default).
pub struct IndMesh {
    pub nav: Option<Excl<NavMesh>>,
    bounds: Bounds,
    tiles: usize,
    /// `Tile.wasBuiltOnce` (AddTile or FailTile).
    built: std::collections::HashSet<[i32; 2]>,
    /// `IndependantNavmesh.Transform*`'s nav space (`canMove` only).
    pub space: Option<NavSpace>,
}

impl IndMesh {
    /// `GetBounds()` while the navmesh is valid.
    pub fn region(&self) -> Option<Bounds> {
        self.nav.is_some().then_some(self.bounds)
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.IsBuilt
    #[crate::probe::hit]
    pub fn is_built(&self) -> bool {
        self.nav.is_some() && self.built.len() == self.tiles
    }

    /// AddTile (`Some` data) or FailTile (removes the tile); false when the add failed.
    pub fn land(&mut self, t: [i32; 2], data: Option<&[u8]>) -> bool {
        let Some(nav) = self.nav.as_mut().map(Excl::get_mut) else { return false };
        let ok = match data {
            Some(d) => nav.add_tile(t[0], t[1], d),
            None => {
                nav.remove_tile(t[0], t[1]);
                true
            }
        };
        self.built.insert(t);
        ok
    }
}

/// port: Rust.Ai.Gen2.Nav.IndependantNavmesh.FindNavmeshAtPosition
/// The first valid navmesh whose `GetBounds()` holds `p` (registration order, as `in_bounds`).
#[crate::probe::hit]
pub fn find_at(meshes: &mut [IndMesh], p: [f32; 3]) -> Option<&mut IndMesh> {
    find_index(meshes, p).map(|i| &mut meshes[i])
}

/// [`find_at`]'s index into `meshes`.
pub fn find_index(meshes: &[IndMesh], p: [f32; 3]) -> Option<usize> {
    meshes.iter().position(|m| m.region().is_some_and(|b| b.contains(p)))
}

/// The navmeshes an agent can bind, borrowed for a brain tick: the default and each independent
/// one (`bounds`, its mesh, `IsBuilt`).
pub struct Navs<'a> {
    pub default: Option<&'a NavMesh>,
    ind: Vec<(&'a Bounds, Option<&'a NavMesh>, bool, Option<NavSpace>)>,
}

impl<'a> Navs<'a> {
    pub fn new(default: &'a mut Option<Excl<NavMesh>>, ind: &'a mut [IndMesh]) -> Self {
        let ind = ind
            .iter_mut()
            .map(|m| {
                let built = m.is_built();
                (&m.bounds, m.nav.as_mut().map(|n| &*n.get_mut()), built, m.space)
            })
            .collect();
        Navs { default: default.as_mut().map(|n| &*n.get_mut()), ind }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.BindNavmeshAt
    /// The independent navmesh holding `p` (`FindNavmeshAtPosition`) when built
    /// (`HasValidIndependantNavmesh`), else the default (ours is always built).
    #[crate::probe::hit]
    pub fn bind_at(&self, p: [f32; 3]) -> Option<usize> {
        let at = self.ind.iter().position(|(b, nav, ..)| nav.is_some() && b.contains(p));
        tracing::debug!(target: "rsf_server::npc", "npc bind {p:?}: independent {at:?} built {:?}", at.map(|i| self.ind[i].2));
        at.filter(|&i| self.ind[i].2)
    }

    /// The bound navmesh: independent `bound`, else the default.
    pub fn mesh(&self, bound: Option<usize>) -> Option<&'a NavMesh> {
        match bound {
            Some(i) => self.ind.get(i)?.1,
            None => self.default,
        }
    }

    /// The bound navmesh's nav space (moving independents only).
    pub fn space(&self, bound: Option<usize>) -> Option<NavSpace> {
        bound.and_then(|i| self.ind.get(i)?.3)
    }
}

impl IndNavs {
    /// port: Rust.Ai.Gen2.Nav.IndependantNavmesh.Rebuild
    /// Every navmesh's tiles, row by row (`RustNavmesh`'s constructor enqueue). Its
    /// `ReassertInBounds` ran before the det start save, as `ReassertAll`.
    #[crate::probe::hit]
    pub fn rebuild_all(&self) -> Vec<NavTile> {
        self.0.iter().enumerate().flat_map(|(i, n)| n.tiles(i)).collect()
    }

    /// Pin: the boot tiles a det capture landed before `gate`, at their det frame (wall-clock
    /// timing, AI.md § Independent navmeshes); the rest landed before its start save.
    pub fn boot_pinned(&self, landings: &[(String, [i32; 2], u64)], gate: u64) -> Vec<(NavTile, u64)> {
        let index = |n: &str| self.0.iter().position(|x| x.name == n);
        landings.iter().filter(|l| l.2 < gate).filter_map(|(n, t, f)| Some(((Some(index(n)?), *t), *f))).collect()
    }

    /// port: Rust.Ai.Gen2.Nav.IndependantNavmesh.RebuildTilesInBounds
    /// The tiles of every static navmesh under `b` (moving ones log and skip).
    #[crate::probe::hit]
    pub fn tiles_in(&self, b: &Bounds) -> Vec<NavTile> {
        let navs = self.in_bounds(b).into_iter().filter(|&i| !self.0[i].can_move);
        navs.flat_map(|i| self.0[i].grid.tiles_in(*b).into_iter().map(move |t| (Some(i), t))).collect()
    }

    /// port: Rust.Ai.Gen2.Nav.IndependantNavmesh.Rebuild
    /// Each navmesh's native `RustNavmesh` (`CreateEmptyNavMesh` over `GetBounds()`, lo-res
    /// params); without `rsf.rustnative` none is valid.
    /// Moving ones build in world space at `buildTimeTransform` too (`space`).
    #[crate::probe::hit]
    pub fn meshes(&self, lib: Option<&std::path::Path>) -> Vec<IndMesh> {
        self.0.iter().map(|n| n.mesh(lib)).collect()
    }

    /// port: Rust.Ai.Gen2.Nav.IndependantNavmesh.FindNavmeshesInBounds
    /// TODO: `SparseGridWithBounds.FindAll`'s hash-set order; ours is registration order.
    #[crate::probe::hit]
    pub fn in_bounds(&self, b: &Bounds) -> Vec<usize> {
        (0..self.0.len()).filter(|&i| !self.0[i].removed && self.0[i].grid.p.bounds.intersects(b)).collect()
    }
}

impl File {
    /// None when missing or unreadable.
    pub fn read(path: &std::path::Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).map_err(|e| tracing::warn!("navbuild: {} unreadable: {e}", path.display())).ok()
    }

    /// Its map monuments' prefab paths and navmesh sizes (one sits on its monument's root).
    pub fn monuments(&self) -> impl Iterator<Item = (&str, [f32; 3])> {
        self.live.iter().filter(|l| l.active && l.entity.is_none() && l.path == l.root).map(|l| (l.root.as_str(), l.size))
    }

    /// Its `prefabs`, and the navmeshes a live entity's root got from its `MonumentNavMesh` (mine dungeons).
    pub fn prefabs(self) -> std::collections::HashMap<u32, PrefabNav> {
        let added = self.live.iter().filter(|l| l.active && l.path == l.root).filter_map(|l| {
            let prefab_id = l.entity.as_ref()?.get("prefabID")?.as_u64()?.try_into().ok()?;
            Some(PrefabNav { prefab_id, position: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], size: l.size, can_move: l.can_move, build_on_enable: false, force_hi_res: l.force_hi_res })
        });
        added.chain(self.prefabs).map(|p| (p.prefab_id, p)).collect()
    }
}

/// The world's indnav truth file's (`path`) active navmeshes over the default's `payload`; none when unreadable.
pub fn load(path: &std::path::Path, payload: &Payload) -> IndNavs {
    let Some(file) = File::read(path) else { return IndNavs::default() };
    let navs = file.live.iter().filter(|l| l.active);
    let navs = navs.map(|l| IndNav::new(l.root.clone(), v3(l.position[0], l.position[1], l.position[2]), l.rotation, l.size, l.can_move, l.force_hi_res, payload));
    IndNavs(navs.collect(), file.prefabs())
}

fn encapsulate(b: &mut Bounds, p: Vec3) {
    let (lo, hi) = (b.min(), b.max());
    b.set_min_max([lo[0].min(p.x), lo[1].min(p.y), lo[2].min(p.z)], [hi[0].max(p.x), hi[1].max(p.y), hi[2].max(p.z)]);
}

/// port: Rust.Ai.Gen2.Nav.IndependantNavmesh.GetBounds — `new OBB(position, size, rotation).ToBounds()`.
#[crate::probe::hit]
fn get_bounds(pos: Vec3, size: [f32; 3], rot: [f32; 4]) -> Bounds {
    let q = quat(rot[0], rot[1], rot[2], rot[3]);
    let (r, u, f) = (q.rotate(v3(1.0, 0.0, 0.0)), q.rotate(v3(0.0, 1.0, 0.0)), q.rotate(v3(0.0, 0.0, 1.0)));
    let (vr, vu, vf) = (r * (size[0] * 0.5), u * (size[1] * 0.5), f * (size[2] * 0.5));
    let mut b = Bounds { center: [pos.x, pos.y, pos.z], extents: [0.0; 3] };
    for su in [1.0, -1.0] {
        for sr in [1.0, -1.0] {
            for sf in [1.0, -1.0] {
                encapsulate(&mut b, pos + vu * su + vr * sr + vf * sf);
            }
        }
    }
    b
}

/// port: Rust.Ai.Gen2.Nav.RustNavmesh.rcCalcTileNum
#[crate::probe::hit]
fn tile_num(b: &Bounds, p: &BuildParams) -> [i32; 2] {
    let (lo, hi) = (b.min(), b.max());
    let cells = |a: f32, z: f32| crate::math::cast::f32_i32((z - a) / p.cell_size + 0.5);
    let tiles = |n: i32| crate::math::cast::f32_i32((n as f32 + p.tile_size - 1.0) / p.tile_size);
    [tiles(cells(lo[0], hi[0])), tiles(cells(lo[2], hi[2]))]
}
