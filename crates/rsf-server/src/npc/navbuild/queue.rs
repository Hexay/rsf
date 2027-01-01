//! `BackgroundTileBuilder`'s queue on the sim thread: `RebuildTilesInBounds` requests become tile
//! collects (a re-request cancels the pending one and queues last), each collect builds at once
//! and lands on the next `TickOnMainThread`, or at the boot save's gate lift
//! (`rsf.navtiles.gate`). Vanilla's worker threads and ms budgets are wall-clock; ours lands every
//! result one frame after its collect, or at its request under `rsf.navtiles.sync`/lockstep (det).

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_nav::NavMesh;
use rsf_nav::build::params::{Bounds, Grid};
use rsf_nav::build::tile::{Fail, Knobs};
use rsf_vehicle::shore::Shore;

use super::MapInputs;
use crate::vehicle::shore_drift::ShoreMap;

/// `RustNav.maxShoreDistance`.
const MAX_SHORE_DISTANCE: f32 = 100.0;
use super::bake::{Bake, Parts};
use super::check::Check;
use super::indnav::{IndMesh, IndNav, IndNavs, NavTile, PrefabNav};
use super::{collect, worker};
use crate::animal::brain::Excl;

/// `RustNavigation.RebuildTilesInBounds` calls not yet turned into tiles (hooks run before the
/// builder exists: the save's entities load first).
#[derive(Resource, Default)]
pub struct NavRequests(pub Vec<Bounds>);

struct Built {
    tile: NavTile,
    due: u64,
    result: Result<Vec<u8>, Fail>,
}

/// What a tick landed: the tiles added, in landing order, and the independent navmeshes whose
/// tiles stand for ones landed before the det start save.
#[derive(Default)]
pub struct Landed {
    pub added: Vec<NavTile>,
    pub boot: Vec<usize>,
}

#[derive(Resource)]
pub struct TileBuilder {
    inputs: Arc<MapInputs>,
    grid: Grid,
    ind: IndNavs,
    queue: Vec<NavTile>,
    /// Pinned boot landings' det frames (`IndNavs::boot_pinned`).
    due: std::collections::HashMap<NavTile, u64>,
    /// Boot tiles landed before the det start save: only their native mesh sees them.
    silent: std::collections::HashSet<NavTile>,
    built: Vec<Built>,
    gate: Option<u64>,
    knobs: Knobs,
    bake: Option<Excl<Bake>>,
    /// `rsf.navtiles.sync`.
    pub sync: bool,
    pub check: Option<Check>,
}

impl TileBuilder {
    /// `TerrainMeta.HeightMap.res`.
    pub fn height_res(&self) -> usize {
        self.inputs.terrain.height_res
    }

    /// Queues every independent navmesh's boot build (`IndependantNavmesh.Rebuild`); with a gate
    /// and `pin`, the pinned ones at their frames and the rest silently on the first tick.
    pub fn new(inputs: Arc<MapInputs>, grid: Grid, ind: IndNavs, gate: Option<u64>, sync: bool, check: Option<Check>, pin: Option<Vec<(NavTile, u64)>>) -> Self {
        let mut due = std::collections::HashMap::new();
        let mut silent = std::collections::HashSet::new();
        let queue = match (gate, pin) {
            (Some(_), Some(pin)) => {
                let mut q: Vec<NavTile> = pin.into_iter().filter(|&(t, f)| !due.contains_key(&t) && due.insert(t, f).is_none()).map(|p| p.0).collect();
                silent.extend(ind.rebuild_all().into_iter().filter(|t| !due.contains_key(t)));
                q.extend(ind.rebuild_all().into_iter().filter(|t| silent.contains(t)));
                q
            }
            _ => ind.rebuild_all(),
        };
        Self { inputs, grid, ind, queue, due, silent, built: Vec::new(), gate, knobs: Knobs::default(), bake: None, sync, check }
    }

    /// The registry's native meshes (`IndNavs::meshes`).
    pub fn ind_meshes(&self, lib: Option<&std::path::Path>) -> Vec<IndMesh> {
        self.ind.meshes(lib)
    }

    /// A runtime registration (`runtime::add`): its tiles queue row by row unless built now.
    pub fn add(&mut self, n: IndNav, queue: bool) -> usize {
        let i = self.ind.0.len();
        if queue {
            self.queue.extend(n.tiles(i));
        }
        self.ind.0.push(n);
        i
    }

    /// `RemoveNavmesh`: pending builds of navmesh `i` dropped.
    pub fn remove(&mut self, i: usize) {
        self.ind.0[i].removed = true;
        self.queue.retain(|t| t.0 != Some(i));
        self.built.retain(|b| b.tile.0 != Some(i));
    }

    /// The registered navmesh centred on `at`.
    pub fn centred_on(&self, at: [f32; 3]) -> Option<usize> {
        self.ind.0.iter().position(|n| !n.removed && n.grid.p.bounds.center == at)
    }

    /// Entity prefab `prefab`'s `IndependantNavmesh`.
    pub fn prefab_nav(&self, prefab: u32) -> Option<&PrefabNav> {
        self.ind.1.get(&prefab)
    }

    /// Whether a request builds and lands at once: synchronous and past the save gate.
    pub fn synchronous_at(&self, frame: u64) -> bool {
        self.sync && !self.is_default_navmesh_save_gated(frame)
    }

    /// port: Rust.Ai.Gen2.Nav.BackgroundTileBuilder.IsDefaultNavmeshSaveGated — the boot save
    /// (`IsNavmeshSaveInFlight`) runs until frame `gate`.
    #[crate::probe::hit]
    fn is_default_navmesh_save_gated(&self, frame: u64) -> bool {
        self.gate.is_some_and(|g| frame < g)
    }

    /// port: Rust.Ai.Gen2.Nav.BackgroundTileBuilder.EnqueueOnMainThread
    /// Cancels `t`'s pending build; a tile out at sea fails at once, else it queues last.
    #[crate::probe::hit]
    pub fn enqueue(&mut self, nav: &mut NavMesh, t: NavTile, shore: Option<&Shore>, frame: u64) {
        self.queue.retain(|&q| q != t);
        self.built.retain(|b| b.tile != t);
        self.silent.remove(&t);
        let (None, t) = t else { return self.queue.push(t) };
        if shore.is_some_and(|s| self.far_from_shore(s, t)) {
            nav.remove_tile(t[0], t[1]);
            if let Some(b) = &mut self.bake {
                b.get_mut().drop_tile(nav, t);
            }
            if let Some(c) = &mut self.check {
                c.land(t, frame, None);
            }
            return;
        }
        match &mut self.bake {
            Some(b) => b.get_mut().request(t),
            None => self.queue.push((None, t)),
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.IsTileFarFromShore
    /// The default navmesh culls (`cullTilesFarFromShore`), `nav.maxShoreDistance` 100.
    #[crate::probe::hit]
    fn far_from_shore(&self, shore: &Shore, t: [i32; 2]) -> bool {
        let b = self.grid.expand(self.grid.tile_bounds(t[0], t[1]));
        let d = shore.coarse_distance(b.center);
        if !d.is_finite() {
            return false;
        }
        let r = (f64::from(b.extents[0]).powi(2) + f64::from(b.extents[2]).powi(2)).sqrt() as f32;
        d - r > MAX_SHORE_DISTANCE && !self.inputs.statics.in_tunnel(&(b.min(), b.max()))
    }

    /// The default navmesh's grid (`None`) or independent `i`'s.
    pub fn grid(&self, nav: Option<usize>) -> &Grid {
        nav.map_or(&self.grid, |i| &self.ind.0[i].grid)
    }

    /// Lands the due results: AddTile, or FailTile for a failed build. Appends the added tiles.
    fn land(&mut self, nav: &mut NavMesh, ind: &mut [IndMesh], frame: u64, landed: &mut Landed) {
        // the det start save gates the default navmesh only (npcw7: rigs/lab land at f0–10)
        let gated = self.is_default_navmesh_save_gated(frame);
        let (due, rest): (Vec<Built>, Vec<Built>) =
            std::mem::take(&mut self.built).into_iter().partition(|b| b.due <= frame && (b.tile.0.is_some() || !gated));
        self.built = rest;
        for b in due {
            let (None, [tx, ty]) = b.tile else {
                let ok = b.tile.0.and_then(|i| ind.get_mut(i)).is_some_and(|m| m.land(b.tile.1, b.result.as_deref().ok()));
                if self.silent.remove(&b.tile) {
                    landed.boot.extend(b.tile.0.filter(|i| !landed.boot.contains(i)));
                    continue;
                }
                tracing::debug!(target: "rsf_server::navbuild", "navbuild ind land f{frame} {:?} ok {} native {ok} {:?}", b.tile, b.result.is_ok(), b.result.as_ref().err());
                if b.result.is_ok() {
                    landed.added.push(b.tile);
                }
                continue;
            };
            let ok = match &b.result {
                Ok(data) => nav.add_tile(tx, ty, data) && {
                    landed.added.push(b.tile);
                    true
                },
                Err(_) => {
                    nav.remove_tile(tx, ty);
                    false
                }
            };
            if let Some(c) = &mut self.check {
                c.land([tx, ty], frame, b.result.as_deref().ok().filter(|_| ok));
            }
        }
    }

    fn build(&self, world: &mut World, live: &[collect::Live], nav: &NavMesh, lib: &rsf_physics::library::ColliderLibrary, (n, t): NavTile) -> Result<Vec<u8>, Fail> {
        let grid = self.grid(n);
        let b = grid.expand(grid.tile_bounds(t[0], t[1]));
        let force_hi = n.is_some_and(|i| self.ind.0[i].force_hi_res);
        let aabb = (b.min(), b.max());
        let statics = self.inputs.memo.statics(&aabb, || self.inputs.statics_touching(lib, &aabb)).to_vec();
        let got = collect::collect(world, live.iter(), &self.inputs, lib, &aabb, force_hi).over(statics, &self.inputs, &aabb);
        let deep = crate::deep_sea_terrain::layer_at(world, self.inputs.terrain.height_res);
        worker::build(nav, grid, &self.inputs, lib, &deep, self.knobs, t, &got)
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavigation.RebuildDefaultNavmesh
    /// A map nobody baked: every tile of `nav`, and each asked for later, is built in the background.
    /// TODO(exact): saved as `<save>.navmesh` and loaded from there (`RustNavigation.Save`/`Load`).
    #[crate::probe::hit]
    pub fn bake(&mut self, world: &mut World, nav: &NavMesh) {
        let Some(phys) = world.get_resource::<crate::physics::Physics>().cloned() else { return };
        let shore = world.get_resource::<ShoreMap>().map(|s| &s.0);
        let [nx, ny] = self.grid.p.tile_num;
        let all = (0..ny).flat_map(|y| (0..nx).map(move |x| [x, y]));
        let tiles = all.filter(|&t| !shore.is_some_and(|s| self.far_from_shore(s, t))).collect();
        let deep = crate::deep_sea_terrain::layer_at(world, self.inputs.terrain.height_res);
        let ctx = worker::Ctx { nav: nav.share(), grid: Grid::new(self.grid.p), inputs: self.inputs.clone(), lib: phys.library.clone(), deep };
        self.bake = Some(Excl::new(Bake::start(ctx, tiles)));
    }
}

/// port: Rust.Ai.Gen2.Nav.BackgroundTileBuilder.TickOnMainThread
/// Lands due results, then collects and builds every queued tile. `frame` is the det frame.
#[crate::probe::hit]
pub fn tick(world: &mut World, nav: &mut NavMesh, ind: &mut [IndMesh], frame: u64) -> Landed {
    let mut landed = Landed::default();
    let Some(mut b) = world.remove_resource::<TileBuilder>() else { return landed };
    b.land(nav, ind, frame, &mut landed);
    let requests = world.get_resource_mut::<NavRequests>().map(|mut r| std::mem::take(&mut r.0)).unwrap_or_default();
    let shore = world.get_resource::<ShoreMap>().map(|s| &s.0);
    for r in requests {
        for t in b.ind.tiles_in(&r) {
            b.enqueue(nav, t, shore, frame);
        }
        let ts = b.grid.tiles_in(r);
        tracing::debug!(target: "rsf_server::navbuild", "navbuild tiles f{frame} {:?}..{:?} for {:?}..{:?}", ts.first(), ts.last(), r.min(), r.max());
        for t in ts {
            b.enqueue(nav, (None, t), shore, frame);
        }
    }
    if b.bake.is_some()
        && let Some(phys) = world.get_resource::<crate::physics::Physics>().cloned()
        && let Some(bake) = &mut b.bake
    {
        let parts = Parts { grid: &b.grid, inputs: &b.inputs, lib: &phys.library };
        landed.added.extend(bake.get_mut().tick(world, nav, &parts).into_iter().map(|t| (None, t)));
    }
    if let Some(phys) = world.get_resource::<crate::physics::Physics>().cloned().filter(|_| !b.queue.is_empty()) {
        b.knobs.frame = frame as i64;
        let live = collect::live(world, &b.inputs, &phys.library);
        for t in std::mem::take(&mut b.queue) {
            let result = b.build(world, &live, nav, &phys.library, t);
            let due = b.due.remove(&t).unwrap_or(frame);
            b.built.push(Built { tile: t, due, result });
        }
    }
    b.land(nav, ind, frame, &mut landed);
    world.insert_resource(b);
    landed
}

/// The synchronous `RustNavmesh` constructor: builds and lands navmesh `i`'s tiles now. The tiles added.
pub fn build_now(world: &mut World, nav: &NavMesh, ind: &mut [IndMesh], i: usize) -> Vec<NavTile> {
    let mut added = Vec::new();
    let (Some(b), Some(phys)) = (world.remove_resource::<TileBuilder>(), world.get_resource::<crate::physics::Physics>().cloned()) else { return added };
    let live = collect::live(world, &b.inputs, &phys.library);
    for t in b.ind.0[i].tiles(i).collect::<Vec<_>>() {
        let result = b.build(world, &live, nav, &phys.library, t);
        if ind[i].land(t.1, result.as_deref().ok()) && result.is_ok() {
            added.push(t);
        }
    }
    world.insert_resource(b);
    added
}

/// port: Rust.Ai.Gen2.Nav.RustNavigation.RebuildTilesInBounds
/// Queues `bounds` for the builder (no-op without live NPC navigation).
#[crate::probe::hit]
pub fn rebuild_tiles_in_bounds(world: &mut bevy_ecs::world::DeferredWorld, bounds: Bounds) {
    if let Some(mut r) = world.get_resource_mut::<NavRequests>() {
        r.0.push(bounds);
    }
}
