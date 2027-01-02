//! Tiles built by the workers while the server runs: those asked for on a live server, and on a map nobody baked
//! the whole default navmesh, row by row (`RustNavigation.RebuildDefaultNavmesh`). The sim thread only lists the
//! entities for them (`around`) and lands them in the order they were asked for, whatever order the workers finish in.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy_ecs::prelude::*;
use rsf_nav::NavMesh;
use rsf_nav::build::params::{Bounds, BuildParams, Grid, Payload};
use rsf_nav::build::tile::Fail;

use super::around::Around;
use super::indnav::{IndMesh, IndNavs, NavTile};
use super::progress::Progress;
use super::worker::{Ctx, Done, Job, Workers};

/// `RustNav.addTileBudgetMs`: what a tick may spend on the bake.
const ADD_TILE_BUDGET: Duration = Duration::from_millis(2);
/// `RustNav.collectBudgetMs`, out of it.
const COLLECT_BUDGET: Duration = Duration::from_millis(1);
/// How far the building may run ahead of the landing, in tiles.
const AHEAD: u64 = 4096;

/// `RustNavigation.BuildParams`/`BuildParamsHiRes` (the scene's, as every saved navmesh holds them) over
/// `DefaultNavmeshBounds` of a `size` m world.
pub fn default_payload(size: f32) -> Payload {
    let params = BuildParams {
        cell_size: f32::from_bits(0x3eaa_aaab),
        cell_height: f32::from_bits(0x3eaa_aaaa),
        agent_height: 2.0,
        agent_radius: 0.5,
        agent_max_climb: 0.75,
        agent_max_slope: 50.0,
        tile_size: 32.0,
        partition_type: 0,
        max_nodes: 2048,
        min_region_size_meters: 5.76,
        filter_low_hanging_obstacles: 1,
        filter_ledge_spans: 1,
        filter_walkable_low_height_spans: 1,
        build_detail_mesh: 1,
    };
    let params_hi = BuildParams {
        cell_size: f32::from_bits(0x3daa_aaab),
        cell_height: f32::from_bits(0x3daa_aaac),
        agent_height: 1.7,
        agent_radius: 0.25,
        agent_max_climb: 0.505,
        tile_size: 128.0,
        min_region_size_meters: 1.5,
        ..params
    };
    let n = rsf_unity::mathf::ceil_to_int(size / (params.tile_size * params.cell_size));
    let e = size * 0.5;
    Payload { version: 6, params, params_hi, bounds: Bounds { center: [0.0; 3], extents: [e, 500.0, e] }, tile_num: [n, n] }
}

/// What the queue lends the bake for a tick.
pub struct Parts<'a> {
    pub grid: &'a Grid,
    pub ind: &'a IndNavs,
    pub inputs: &'a super::MapInputs,
    pub lib: &'a rsf_physics::library::ColliderLibrary,
}

impl Parts<'_> {
    /// The default navmesh's grid (`None`) or independent `nav`'s.
    pub fn grid_of(&self, nav: Option<usize>) -> &Grid {
        nav.map_or(self.grid, |i| &self.ind.0[i].grid)
    }
}

/// A tile in line, and how often it had been asked for again or cancelled by then: its place counts while that
/// still holds. Taking an old place out of the line would cost a walk of the whole line for each tile.
type Waiting = (NavTile, u32);

#[derive(Default)]
struct Asked {
    times: u32,
    /// The job that counts (`tileCancellations`); `None`: not handed out yet.
    job: Option<u64>,
}

pub struct Bake {
    workers: Workers,
    /// The tiles `around` serves: at first the map's, later those asked for again before it was begun.
    order: VecDeque<Waiting>,
    /// Begun in the tick after its tiles are known; the workers share it once it is complete.
    around: Option<Arc<Around>>,
    whole_map: bool,
    /// Tiles asked for again since.
    again: VecDeque<Waiting>,
    /// The tiles asked for again or cancelled.
    asked: HashMap<NavTile, Asked>,
    /// The map's tiles not built once yet (`wasBuiltOnce`): the last one's landing makes the navmesh built.
    missing: HashSet<NavTile>,
    held: Option<Job>,
    next: u64,
    landing: u64,
    parked: BTreeMap<u64, Done>,
    progress: Progress,
    awake: bool,
}

impl Bake {
    /// Without `tiles` the navmesh is a loaded one, and only what is asked for later gets built.
    pub fn start(ctx: Ctx, tiles: Vec<NavTile>) -> Self {
        if !tiles.is_empty() {
            tracing::info!("navbuild: building the map's navmesh in the background, {} tiles", tiles.len());
        }
        let missing: HashSet<NavTile> = tiles.iter().copied().filter(|t| t.0.is_none()).collect();
        ctx.nav.set_built(missing.is_empty());
        Self {
            awake: tiles.is_empty(),
            missing,
            workers: Workers::start(ctx),
            progress: Progress::new(tiles.len()),
            order: tiles.into_iter().map(|t| (t, 0)).collect(),
            around: None,
            whole_map: true,
            again: VecDeque::new(),
            asked: HashMap::new(),
            held: None,
            next: 0,
            landing: 0,
            parked: BTreeMap::new(),
        }
    }

    /// Whether every tile asked for has landed.
    pub fn is_built(&self) -> bool {
        self.order.is_empty() && self.again.is_empty() && self.held.is_none() && self.landing == self.next
    }

    /// Cancels `t`'s pending build and queues it last.
    pub fn request(&mut self, t: NavTile) {
        let times = self.cancel(t);
        self.again.push_back((t, times));
    }

    /// Cancels `t`'s pending build: it has failed.
    pub fn drop_tile(&mut self, nav: &NavMesh, t: NavTile) {
        self.cancel(t);
        self.mark_built(nav, t);
    }

    /// `RustNavmesh.MarkTileAsBuilt`'s `numBuiltTiles` (the versions are `NavMesh::bump`'s).
    fn mark_built(&mut self, nav: &NavMesh, t: NavTile) {
        if self.missing.remove(&t) && self.missing.is_empty() {
            nav.set_built(true);
        }
    }

    fn cancel(&mut self, t: NavTile) -> u32 {
        let a = self.asked.entry(t).or_default();
        *a = Asked { times: a.times + 1, job: None };
        a.times
    }

    fn counts(&self, &(t, times): &Waiting) -> bool {
        self.asked.get(&t).map_or(0, |a| a.times) == times
    }

    /// Lands what is finished, then lists and hands out more, both within the tick's budget. The tiles added.
    pub fn tick(&mut self, world: &mut World, nav: &mut NavMesh, ind: &mut [IndMesh], parts: &Parts<'_>) -> Vec<NavTile> {
        // BootstrapBuildNavMesh's WaitUntil
        self.awake |= crate::npc::ai_move(world);
        if !self.awake {
            return Vec::new();
        }
        let t = Instant::now();
        let more = !(self.order.is_empty() && self.again.is_empty());
        let added = self.land(nav, ind, if more { ADD_TILE_BUDGET - COLLECT_BUDGET } else { ADD_TILE_BUDGET });
        let landing = t.elapsed();
        self.hand_out(world, parts);
        self.progress.tick([landing, t.elapsed() - landing], added.len());
        self.progress.report(self.next, self.landing, self.parked.len(), self.is_built());
        added
    }

    /// Lands results in order until the next one, at the cost per byte of those before it, would pass
    /// `budget` (vanilla looks only after each).
    fn land(&mut self, nav: &mut NavMesh, ind: &mut [IndMesh], budget: Duration) -> Vec<NavTile> {
        while let Some(d) = self.workers.take() {
            self.parked.insert(d.seq, d);
        }
        let (t, mut bytes, mut added) = (Instant::now(), 0usize, Vec::new());
        while let Some(d) = self.parked.first_entry().filter(|e| *e.key() == self.landing) {
            let len = d.get().result.as_ref().map_or(0, Vec::len);
            if bytes > 0 && t.elapsed().mul_f64((bytes + len) as f64 / bytes as f64) > budget {
                break;
            }
            let Done { seq, tile, result } = d.remove();
            self.landing += 1;
            if self.asked.get(&tile).is_some_and(|a| a.job != Some(seq)) {
                continue;
            }
            bytes += len;
            if land(nav, ind, tile, &result) {
                added.push(tile);
            }
            self.mark_built(nav, tile);
        }
        added
    }

    /// `TickOnMainThread`'s second half: the entities' list goes on, then tiles go to the workers.
    fn hand_out(&mut self, world: &mut World, parts: &Parts<'_>) {
        let t = Instant::now();
        while t.elapsed() < COLLECT_BUDGET && self.next - self.landing < AHEAD {
            if let Some(job) = self.held.take() {
                self.held = self.workers.give(job);
                if self.held.is_some() {
                    return;
                }
            } else if let Some(&first) = self.order.front() {
                let tile = first.0;
                let removed = tile.0.is_some_and(|i| parts.ind.0[i].removed);
                if removed || !self.counts(&first) {
                    self.order.pop_front();
                    continue;
                }
                if self.around.is_none() {
                    let tiles: Option<Vec<NavTile>> = (!self.whole_map).then(|| self.order.iter().filter(|w| self.counts(w)).map(|w| w.0).collect());
                    self.around = Some(Arc::new(Around::begin(world, parts, tiles.as_deref())));
                }
                let Some(around) = &mut self.around else { return };
                // no longer ours alone: complete and in use
                if Arc::get_mut(around).is_none_or(|a| a.go_on(world, parts)) {
                    let around = around.clone();
                    self.order.pop_front();
                    self.held = Some(self.job(tile, parts, around));
                }
            } else if self.again.is_empty() {
                self.around = None;
                return;
            } else {
                self.order = std::mem::take(&mut self.again);
                (self.around, self.whole_map) = (None, false);
            }
        }
    }

    fn job(&mut self, tile: NavTile, parts: &Parts<'_>, around: Arc<Around>) -> Job {
        let seq = self.next;
        self.next += 1;
        if let Some(a) = self.asked.get_mut(&tile) {
            a.job = Some(seq);
        }
        let force_hi = tile.0.is_some_and(|i| parts.ind.0[i].force_hi_res);
        Job { seq, tile, grid: *parts.grid_of(tile.0), force_hi, around }
    }
}

/// `AddTile`, or `FailTile` for a failed build. Whether the tile is there now.
fn land(nav: &mut NavMesh, ind: &mut [IndMesh], (n, [tx, ty]): NavTile, result: &Result<Vec<u8>, Fail>) -> bool {
    if let Some(i) = n {
        return ind.get_mut(i).is_some_and(|m| m.land([tx, ty], result.as_deref().ok())) && result.is_ok();
    }
    match result {
        Ok(data) => nav.add_tile(tx, ty, data),
        Err(_) => {
            nav.remove_tile(tx, ty);
            false
        }
    }
}
