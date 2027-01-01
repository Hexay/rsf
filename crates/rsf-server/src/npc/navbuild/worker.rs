//! `BackgroundTileBuilder`'s worker threads (`RustNavTileBuilder-<i>`): collected tiles in, Detour tile
//! bytes out.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, SyncSender, TrySendError, channel, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};

use rsf_nav::NavMesh;
use rsf_nav::build::params::Grid;
use rsf_nav::build::tile::{Fail, Knobs, MeshData, Shape, Source};
use rsf_physics::library::ColliderLibrary;

use super::MapInputs;
use super::collect::Collected;
use super::statics::{Kind, Mesh};

/// `RustNav.numThreads`.
const NUM_THREADS: usize = 4;
/// Collected tiles waiting for a worker; the collecting stops there (vanilla's queue has no bound).
const WAITING: usize = 64;

/// What a tile build reads besides its own sources; none of it changes while workers run.
pub struct Ctx {
    pub nav: NavMesh,
    pub grid: Grid,
    pub inputs: Arc<MapInputs>,
    pub lib: Arc<ColliderLibrary>,
    pub deep: Arc<Vec<i16>>,
}

pub struct Job {
    pub seq: u64,
    pub tile: [i32; 2],
    /// The entities' part; the map's is the worker's to find.
    pub got: Collected,
}

pub struct Done {
    pub seq: u64,
    pub tile: [i32; 2],
    pub result: Result<Vec<u8>, Fail>,
}

/// Tile `t` of `grid` from what was collected for it (`DoWorkFromBackgroundThread`).
#[allow(clippy::too_many_arguments)]
pub fn build(nav: &NavMesh, grid: &Grid, inputs: &MapInputs, lib: &ColliderLibrary, deep: &[i16], knobs: Knobs, t: [i32; 2], got: &Collected) -> Result<Vec<u8>, Fail> {
    let meshes: Vec<Option<Mesh<'_>>> = got
        .items
        .iter()
        .map(|i| match i.kind {
            Kind::Mesh(m) => lib.meshes().get(m as usize).map(|m| Mesh(m)),
            Kind::Box(_) => None,
        })
        .collect();
    let sources: Vec<Source<'_>> = got
        .items
        .iter()
        .zip(&meshes)
        .filter_map(|(i, m)| {
            let shape = match (i.kind, m) {
                (Kind::Box(size), _) => Shape::Box { size },
                (Kind::Mesh(_), Some(m)) => Shape::Mesh(m as &dyn MeshData),
                _ => return None,
            };
            Some(Source { shape, transform: i.m, force_unwalkable: i.unwalkable })
        })
        .collect();
    let params = if got.hi_res { grid.p.params_hi } else { grid.p.params };
    let volumes = super::gates::volumes(&got.gates, params.agent_radius);
    let terrain = inputs.terrain.terrain(Some(deep));
    nav.build_tile(grid, &params, t[0], t[1], Some(&terrain), &sources, &volumes, knobs)
}

/// The threads' ends of the two queues; dropping it ends them.
pub struct Workers {
    jobs: SyncSender<Job>,
    done: Receiver<Done>,
}

impl Workers {
    pub fn start(ctx: Ctx) -> Self {
        let (jobs, todo) = sync_channel(WAITING);
        let (tx, done) = channel();
        let (ctx, todo) = (Arc::new(ctx), Arc::new(Mutex::new(todo)));
        let spare = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1));
        for i in 0..NUM_THREADS.min(spare.max(1)) {
            let (ctx, todo, tx) = (ctx.clone(), todo.clone(), tx.clone());
            let spawned = std::thread::Builder::new().name(format!("RustNavTile-{i}")).spawn(move || run(&ctx, &todo, &tx));
            if let Err(e) = spawned {
                tracing::error!("navbuild worker: {e}");
            }
        }
        Self { jobs, done }
    }

    /// Hands `job` over, or back when enough are waiting.
    pub fn give(&self, job: Job) -> Option<Job> {
        match self.jobs.try_send(job) {
            Ok(()) => None,
            Err(TrySendError::Full(j) | TrySendError::Disconnected(j)) => Some(j),
        }
    }

    pub fn take(&self) -> Option<Done> {
        self.done.try_recv().ok()
    }
}

fn run(ctx: &Ctx, todo: &Mutex<Receiver<Job>>, tx: &Sender<Done>) {
    yield_to_the_sim();
    loop {
        let job = todo.lock().unwrap_or_else(PoisonError::into_inner).recv();
        let Ok(Job { seq, tile, got }) = job else { return };
        let built = catch_unwind(AssertUnwindSafe(|| {
            let b = ctx.grid.expand(ctx.grid.tile_bounds(tile[0], tile[1]));
            let aabb = (b.min(), b.max());
            let got = got.over(ctx.inputs.statics_touching(&ctx.lib, &aabb), &ctx.inputs, &aabb);
            build(&ctx.nav, &ctx.grid, &ctx.inputs, &ctx.lib, &ctx.deep, Knobs::default(), tile, &got)
        }));
        let result = built.unwrap_or_else(|_| {
            tracing::error!("navbuild: tile {tile:?} panicked");
            Err(Fail::Panicked)
        });
        if tx.send(Done { seq, tile, result }).is_err() {
            return;
        }
    }
}

/// Lowers the calling thread's priority (Linux keeps a nice value per thread).
fn yield_to_the_sim() {
    #[cfg(target_os = "linux")]
    {
        unsafe extern "C" {
            fn setpriority(which: i32, who: u32, prio: i32) -> i32;
        }
        // SAFETY: libc's setpriority(PRIO_PROCESS, 0 = this thread, 10); a refusal changes nothing.
        unsafe { setpriority(0, 0, 10) };
    }
}
