//! The default navmesh of a map nobody baked (`RustNavigation.RebuildDefaultNavmesh`): every tile, row by
//! row, collected on the sim thread and built by the workers while the server runs. The tiles land in
//! the order they were asked for, whatever order the workers finish in.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::{Duration, Instant};

use bevy_ecs::prelude::*;
use rsf_nav::NavMesh;
use rsf_nav::build::params::{Bounds, BuildParams, Grid, Payload};
use rsf_nav::build::tile::Fail;

use super::cells::Cells;
use super::collect::{self, Live};
use super::worker::{Ctx, Done, Job, Workers};

/// `RustNav.addTileBudgetMs`: what a tick may spend on the bake.
const ADD_TILE_BUDGET: Duration = Duration::from_millis(2);
/// `RustNav.collectBudgetMs`, out of it.
const COLLECT_BUDGET: Duration = Duration::from_millis(1);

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

/// The entities a collect looks through, listed over as many ticks as it takes: one that changes
/// meanwhile asks for its tiles again, and those wait for the next list.
#[derive(Default)]
struct Around {
    todo: std::vec::IntoIter<(u64, Entity, u32)>,
    live: Vec<Live>,
    cells: Cells,
}

impl Around {
    fn begin(world: &mut World) -> Self {
        Self { todo: collect::ids(world).into_iter(), ..Default::default() }
    }

    /// Lists some more; whether the list is complete.
    fn go_on(&mut self, world: &World, parts: &Parts<'_>) -> bool {
        for id in self.todo.by_ref().take(4) {
            let Some(mut l) = collect::live_one(world, parts.inputs, parts.lib, id) else { continue };
            if let Some(b) = l.measure(world, parts.lib) {
                self.cells.push(Some(b));
                self.live.push(l);
            }
        }
        self.todo.len() == 0
    }
}

/// What the queue lends the bake for a tick.
pub struct Parts<'a> {
    pub grid: &'a Grid,
    pub inputs: &'a super::MapInputs,
    pub lib: &'a rsf_physics::library::ColliderLibrary,
}

pub struct Bake {
    workers: Workers,
    /// The tiles `around` serves: at first the map's, later those asked for again before it was begun.
    order: VecDeque<[i32; 2]>,
    around: Around,
    /// Tiles asked for again since.
    again: VecDeque<[i32; 2]>,
    /// The request that counts for a tile asked for again (`tileCancellations`); `None`: not collected yet.
    latest: HashMap<[i32; 2], Option<u64>>,
    held: Option<Job>,
    next: u64,
    landing: u64,
    parked: BTreeMap<u64, Done>,
    began: Instant,
    /// The longest landing and collecting of a tick.
    worst: [Duration; 2],
    added: usize,
    told: bool,
    awake: bool,
}

impl Bake {
    pub fn start(world: &mut World, ctx: Ctx, tiles: Vec<[i32; 2]>) -> Self {
        tracing::info!("navbuild: building the map's navmesh in the background, {} tiles", tiles.len());
        Self {
            workers: Workers::start(ctx),
            order: tiles.into(),
            around: Around::begin(world),
            again: VecDeque::new(),
            latest: HashMap::new(),
            held: None,
            next: 0,
            landing: 0,
            parked: BTreeMap::new(),
            began: Instant::now(),
            worst: [Duration::ZERO; 2],
            added: 0,
            told: false,
            awake: false,
        }
    }

    /// Whether every tile asked for has landed.
    pub fn is_built(&self) -> bool {
        self.order.is_empty() && self.again.is_empty() && self.held.is_none() && self.landing == self.next
    }

    /// Cancels `t`'s pending build and queues it last.
    pub fn request(&mut self, t: [i32; 2]) {
        self.drop_tile(t);
        self.again.push_back(t);
    }

    /// Cancels `t`'s pending build.
    pub fn drop_tile(&mut self, t: [i32; 2]) {
        if self.latest.insert(t, None).is_none_or(|l| l.is_none()) {
            self.again.retain(|q| *q != t);
            self.order.retain(|q| *q != t);
        }
    }

    /// Lands what is finished, then collects more, both within the tick's budget. The tiles added.
    pub fn tick(&mut self, world: &mut World, nav: &mut NavMesh, parts: &Parts<'_>) -> Vec<[i32; 2]> {
        // BootstrapBuildNavMesh's WaitUntil
        self.awake |= crate::npc::ai_move(world);
        if !self.awake {
            return Vec::new();
        }
        let t = Instant::now();
        let more =!(self.order.is_empty() && self.again.is_empty());
        let added = self.land(nav, if more { ADD_TILE_BUDGET - COLLECT_BUDGET } else { ADD_TILE_BUDGET });
        let landing = t.elapsed();
        self.collect(world, parts);
        self.added += added.len();
        self.worst = [self.worst[0].max(landing), self.worst[1].max(t.elapsed() - landing)];
        if self.is_built() && !self.told {
            self.told = true;
            let [land, collect] = self.worst.map(|d| d.as_secs_f64() * 1e3);
            tracing::info!("navbuild: the map's navmesh is built: {} tiles in {:.1} s, worst tick {land:.2} ms landing, {collect:.2} ms collecting", self.added, self.began.elapsed().as_secs_f64());
        }
        added
    }

    /// Lands results in order until the next one, at the cost per byte of those before it, would pass
    /// `budget` (vanilla looks only after each).
    fn land(&mut self, nav: &mut NavMesh, budget: Duration) -> Vec<[i32; 2]> {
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
            if self.latest.get(&tile).is_some_and(|l| *l != Some(seq)) {
                continue;
            }
            bytes += len;
            if land(nav, tile, &result) {
                added.push(tile);
            }
        }
        added
    }

    /// `TickOnMainThread`'s second half.
    fn collect(&mut self, world: &mut World, parts: &Parts<'_>) {
        let t = Instant::now();
        while t.elapsed() < COLLECT_BUDGET {
            if let Some(job) = self.held.take() {
                self.held = self.workers.give(job);
                if self.held.is_some() {
                    return;
                }
            } else if let Some(&tile) = self.order.front() {
                if self.around.go_on(world, parts) {
                    self.order.pop_front();
                    self.held = Some(self.job(world, parts, tile));
                }
            } else if self.again.is_empty() {
                return;
            } else {
                self.order = std::mem::take(&mut self.again);
                self.around = Around::begin(world);
            }
        }
    }

    fn job(&mut self, world: &mut World, parts: &Parts<'_>, tile: [i32; 2]) -> Job {
        let (seq, around) = (self.next, &self.around);
        self.next += 1;
        if let Some(l) = self.latest.get_mut(&tile) {
            *l = Some(seq);
        }
        let b = parts.grid.expand(parts.grid.tile_bounds(tile[0], tile[1]));
        let aabb = (b.min(), b.max());
        let live = around.cells.near(&aabb).into_iter().filter_map(|i| around.live.get(i as usize));
        let got = collect::collect(world, live, parts.inputs, parts.lib, &aabb, false);
        Job { seq, tile, got }
    }
}

/// `AddTile`, or `FailTile` for a failed build. Whether the tile is there now.
fn land(nav: &mut NavMesh, [tx, ty]: [i32; 2], result: &Result<Vec<u8>, Fail>) -> bool {
    match result {
        Ok(data) => nav.add_tile(tx, ty, data),
        Err(_) => {
            nav.remove_tile(tx, ty);
            false
        }
    }
}
