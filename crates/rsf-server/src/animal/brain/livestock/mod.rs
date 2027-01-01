//! The livestock FSM host (`LivestockAnimalFSM`, rsf-ai `livestock_fsm`). Shadow mode
//! (`+rsf.livestock <records> +rsf.livestock.shadow <dir>`): each herd animal's FSM is restored
//! from the window's opening mark (restore.rs) and ticked every brain pass beside the replay's
//! herd pins, which still drive the bytes. It writes nothing to the world: its state lives in a
//! thread-local, draws come from a copy of the animal's recorded calls, the navmesh is its own
//! (`rsf.livestock.navmesh`), flag and RPC writes are dropped. The trace (trace.rs) lists its
//! state entries beside vanilla's and the unported leaves it reached.

mod animal_env;
mod base_env;
mod bodies;
mod bodies_prefab;
pub mod death;
mod defence;
mod env;
mod env_owner;
mod env_trust;
mod env_world;
mod fresh;
mod graze;
mod herd;
mod host;
pub mod hurt;
mod leaves;
mod live;
mod navtiles;
pub mod needs;
mod open;
pub mod prefab;
mod reactions;
mod records;
mod restore;
pub mod save_cache;
mod senses;
mod trace;
pub mod vector;

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_ecs::world::WorldId;
use rsf_ai::fsm::Fsm;
use rsf_ai::livestock::herd::Mate;
use rsf_nav::NavMesh;

pub use fresh::walks;
pub(super) use fresh::{attach as attach_fresh, attachable as fresh_attachable};
pub(super) use open::records_path;
use host::Ls;
use prefab::LsPrefab;
use trace::Trace;

use crate::entity::Networkable;
use crate::truth::Prefabs;
use crate::world::layers::TerrainLayers;

struct Animal {
    fsm: Fsm<Ls>,
    ls: Ls,
    /// `ls.unported` entries already traced.
    traced: usize,
    /// Its restoring mark's `Time.time`: no ticks before it.
    from: f64,
    /// Its `fsm_skip` frames (records.rs).
    skips: Vec<f32>,
    /// Its FSM drives it (live.rs): `rsf.livestock.live`'s restored herd, or fresh.rs's.
    live: bool,
    /// Its draws are the world's, lent per tick (fresh.rs, no recorded calls).
    world_rand: bool,
}

impl Animal {
    /// The mark is a recorded f32 `Time.time` (host.rs `nav_ready`).
    fn started(&self, now: f64) -> bool {
        now as f32 >= self.from as f32
    }

    /// `RunList`'s budget skip, as brain/queue.rs `runs` (the port), read-only; a skip
    /// anywhere since the last pass counts (ours' frames can be coarser than vanilla's).
    fn queued(&self, prev: f64, now: f64) -> bool {
        let reach = crate::clocks::grid::REACH.as_secs_f64();
        !self.skips.iter().map(|&t| f64::from(t)).any(|t| t > prev + reach && t <= now + reach)
    }
}

struct Shadow {
    nav: Option<NavMesh>,
    layers: Option<TerrainLayers>,
    /// `rsf.livestock.ai`'s prefabs for the senses when the world has no `Ai` (no `rsf.ai`).
    ai: Option<Arc<super::Ai>>,
    animals: Vec<Animal>,
    trace: Trace,
    /// The last pass's `Time.time`.
    prev: f64,
    /// `rsf.livestock.live` (live.rs).
    live: bool,
    /// `OvergrazedArea.GrazedCells` (a static), live only (graze.rs).
    grazed: rsf_ai::livestock::overgrazing::GrazedCells,
    /// `rsf.livestock.navtiles`: vanilla's recorded tile landings (navtiles.rs).
    tiles: navtiles::Tiles,
    /// The class records, the window's records and the prefabs' own values, for fresh.rs's later builds.
    prefabs: HashMap<String, Arc<LsPrefab>>,
    recs: records::Records,
    own: HashMap<u32, prefab::Own>,
}

thread_local! {
    // Gotcha: not a resource: a new one reorders bevy iteration and changes bytes
    static SHADOW: RefCell<Option<(WorldId, Shadow)>> = const { RefCell::new(None) };
}

fn class_of(world: &World, prefabs: &HashMap<String, Arc<LsPrefab>>, e: Entity) -> Option<Arc<LsPrefab>> {
    let p = world.resource::<Prefabs>().get(world.get::<Networkable>(e)?.prefab_id)?;
    prefabs.iter().find(|(c, _)| p.is(c)).map(|(_, f)| f.clone())
}

/// Startup (`brain::init`): load the records and restore every recorded herd animal; live, drop
/// their herd pins.
pub fn install(world: &mut World) {
    let Some(ids) = restore_all(world) else { return };
    save_cache::start(world.id(), &ids);
    live::drop_pins(world, &ids);
    for e in ids.iter().filter_map(|&id| env_owner::entity_of(world, id)).collect::<Vec<_>>() {
        // in net id order (open.rs)
        join_queue(world, e);
    }
}

/// A live animal's NPCNetworking position tick, then `LivestockAnimalFSM.InitShared`'s
/// `SetFsmActive`: defaultWorkQueue.
fn join_queue(world: &mut World, e: Entity) {
    if let Some(t) = crate::item_physics::net_position::animal_tick(world, e) {
        world.entity_mut(e).insert((t, crate::item_physics::net_position::LateTick));
    }
    super::queue::activate(world, e, false);
}

/// The SHADOW's install; `Some(ids)` of the animals it drives when live.
fn restore_all(world: &World) -> Option<Vec<u64>> {
    let (sh, ids) = open::open(world, false)?;
    SHADOW.with_borrow_mut(|s| *s = Some((world.id(), sh)));
    ids
}

/// One brain pass (`brain::frame`), before the work queues: the recorded navmesh tile landings;
/// shadow, tick every restored animal's FSM, its agent and montage (live: [`run_job`]).
pub fn frame(world: &mut World) {
    SHADOW.with_borrow_mut(|s| {
        let Some((id, sh)) = s.as_mut() else { return };
        if *id != world.id() {
            return;
        }
        let (now, dt) = (crate::clocks::vanilla::time(world), crate::determinism::start::delta(world));
        // ServerMgr.Update runs RustNavigation.Tick before FSMComponent.defaultWorkQueue.RunList
        if let Some(nav) = sh.nav.as_mut() {
            let n = sh.tiles.land(nav, now as f32);
            if n > 0 {
                tracing::debug!(target: "rsf_server::npc", "livestock navtiles t{now:.3}: {n} tile changes landed");
            }
        }
        let mut animals = std::mem::take(&mut sh.animals);
        let (mut mates, mut bodies): (Vec<Mate>, Vec<herd::Body>) = animals.iter_mut().map(|a| herd::snapshot(world, &mut a.ls)).unzip();
        // TODO(exact): vanilla's brain grid moves as each animal does; this is the pass's start
        let all = super::scan::animals(world);
        let grids = super::sight::Grids::of(world, &all);
        for i in 0..animals.len() {
            let a = &mut animals[i];
            if a.live || !a.started(now) {
                continue;
            }
            a.ls.herd.clone_from(&mates);
            a.ls.bodies.clone_from(&bodies);
            let own = sh.ai.clone();
            _ = tick(world, sh, &grids, a, now, dt, world.get_resource::<super::Ai>().or(own.as_deref()));
            (mates[i], bodies[i]) = herd::snapshot(world, &mut a.ls);
            let calls = std::mem::take(&mut a.ls.sensed_calls);
            sensed_calls(world, sh, &mut animals, calls, now, None);
        }
        // a live animal's queue reads the last pass (`ran_queue` moves it)
        if !animals.iter().any(|a| a.live) {
            sh.prev = now;
        }
        sh.animals = animals;
        sh.trace.flush();
    });
}

/// port: FSMComponent.TickFSMWorkQueue.RunJob — live livestock `e`'s turn in defaultWorkQueue
/// (`brain::frame`, `ai` lent out of the world): senses, FSM, NPCNetworking, then its writes and
/// its sense tick's mate calls. `None`: `e` is no live livestock; else whether its RunJob ran.
#[crate::probe::hit]
pub(super) fn run_job(world: &mut World, ai: &super::Ai, grids: &super::sight::Grids, e: Entity, now: f64) -> Option<bool> {
    SHADOW.with_borrow_mut(|s| {
        let (id, sh) = s.as_mut()?;
        if *id != world.id() {
            return None;
        }
        let i = sh.animals.iter().position(|a| a.ls.entity == e && a.live)?;
        let mut animals = std::mem::take(&mut sh.animals);
        // State_Dead has no way out and nothing to update
        let dead = animals[i].ls.cur == Some(animals[i].ls.handles.dead);
        let ran = (!dead && animals[i].started(now)).then(|| {
            // the herd as it stands at this turn: earlier turns this frame have moved
            let (mates, bodies): (Vec<Mate>, Vec<herd::Body>) = animals.iter_mut().map(|a| herd::snapshot(world, &mut a.ls)).unzip();
            let dt = crate::determinism::start::delta(world);
            let a = &mut animals[i];
            a.ls.herd = mates;
            a.ls.bodies = bodies;
            let queued = a.queued(sh.prev, now);
            let writes = fresh::with_world_rand(world, a, |world, a| tick(world, sh, grids, a, now, dt, Some(ai)));
            if let Some(w) = writes {
                live::apply(world, e, w);
            }
            let calls = std::mem::take(&mut a.ls.sensed_calls);
            sensed_calls(world, sh, &mut animals, calls, now, Some(ai));
            queued
        });
        sh.animals = animals;
        Some(ran.unwrap_or(true))
    })
}

/// port: Rust.Ai.Gen2.RootMotionPlayer.PlayServerTick — lockstep's invoke on live animal `e`:
/// its clip stepped by the frame's dt, a finished clip's `CancelInvoke` queued and its unpause's
/// `Warp` onto the navmesh placed. False: not hosted.
#[crate::probe::hit]
pub(super) fn run_montage(world: &mut World, e: Entity) -> bool {
    let dt = crate::determinism::start::delta(world);
    let ran = SHADOW.with_borrow_mut(|s| {
        let (id, sh) = s.as_mut()?;
        if *id != world.id() {
            return None;
        }
        let a = sh.animals.iter_mut().find(|a| a.ls.entity == e && a.live)?;
        a.ls.h.dt = dt;
        // TODO(exact): livestock clips play in place (prefab.rs), so no root-motion move lands
        a.ls.h.nav = sh.nav.take();
        let moved = a.ls.h.montage_tick();
        sh.nav = a.ls.h.nav.take();
        let pose = a.ls.h.parts.agent.as_ref().filter(|_| moved).map(|g| (g.position, g.rotation));
        Some((std::mem::take(&mut a.ls.h.montage_invokes), pose))
    });
    let Some((ops, pose)) = ran else { return false };
    super::montage::queue(world, e, &ops);
    if let Some(pose) = pose {
        super::place::place(world, e, pose);
    }
    true
}

/// The needs queue's `TickFrailty` (clocks) on brain `id` at `Time.time` `at`: its agent's
/// gait penalty and roam radius follow its age (restore.rs ran InitFrailty's).
pub fn tick_frailty(world: &World, id: u64, at: f32) {
    SHADOW.with_borrow_mut(|s| {
        let Some((_, sh)) = s.as_mut().filter(|(wid, _)| *wid == world.id()) else { return };
        let Some(a) = sh.animals.iter_mut().find(|a| a.ls.id == id) else { return };
        let now = a.ls.h.now;
        a.ls.h.now = f64::from(at);
        a.ls.begin(world);
        a.ls.tick_frailty();
        a.ls.end();
        a.ls.h.now = now;
    });
}

/// `f` on entity `e`'s livestock owner state (vector.rs field reads and writes); `None`: not hosted.
pub(super) fn with_owner<R>(world: &World, e: Entity, f: impl FnOnce(&mut rsf_ai::livestock::Livestock) -> R) -> Option<R> {
    SHADOW.with_borrow_mut(|s| {
        let (_, sh) = s.as_mut().filter(|(wid, _)| *wid == world.id())?;
        sh.animals.iter_mut().find(|a| a.ls.entity == e).map(|a| f(&mut a.ls.own))
    })
}

/// The live herd's pass done (`brain::frame`, after the work queues).
pub(super) fn ran_queue(world: &World, now: f64) {
    SHADOW.with_borrow_mut(|s| {
        if let Some((id, sh)) = s.as_mut()
            && *id == world.id()
            && sh.animals.iter().any(|a| a.live)
        {
            sh.prev = now;
        }
    });
}

/// `ai`: the senses' prefabs (the world's `Ai`, else the shadow's own).
fn tick(world: &World, sh: &mut Shadow, grids: &super::sight::Grids, a: &mut Animal, now: f64, dt: f32, ai: Option<&super::Ai>) -> Option<live::Writes> {
    let queued = a.queued(sh.prev, now);
    // before the sense tick: its OnPlayerSensed reads the frame's clock, world and familiarity
    lend(world, sh, a, now, dt);
    let ls = &mut a.ls;
    if let Some(ai) = ai {
        let pose = ls.h.parts.agent.as_ref().map_or(ls.h.pose, |g| (g.position, g.rotation));
        if queued {
            let was = ls.h.parts.senses.target;
            defence::sense(world, ai, grids, ls, pose);
            if ls.h.parts.senses.target != was {
                sh.trace.target(ls.id, ls.h.parts.senses.target, now);
            }
        }
        ls.h.target = super::sight::target_facts_read(world, ls.entity, ai, &ls.h.parts.senses, now);
        ls.h.target_mounted = super::host::mounted_of(world, ls.h.target.as_ref());
    }
    let mut net = None;
    if queued {
        a.fsm.tick(ls);
        let at = ls.h.parts.agent.as_ref().map_or(ls.h.pose, |g| (g.position, g.rotation));
        if let Some(ai) = ai {
            net = super::networking::inputs(world, ls.entity, ai, &mut ls.h.parts, at, now);
        }
    }
    let was = ls.h.parts.agent.as_ref().is_some_and(|g| g.following);
    let from = ls.h.parts.agent.as_ref().map(|g| (g.position, g.rotation));
    ls.h.agent_tick();
    if let Some(g) = ls.h.parts.agent.as_ref().filter(|g| from != Some((g.position, g.rotation))) {
        sh.trace.pose(ls.id, g, ls.h.dt, now);
    }
    if was && let Some(g) = ls.h.parts.agent.as_ref().filter(|g| !g.following) {
        sh.trace.arrived(ls.id, g.position, now);
    }
    // under lockstep PlayServerTick is the invoke list's (montage.rs, `run_montage`); the queue ops ride the writes
    if !world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>() {
        ls.h.montage_tick();
        ls.h.montage_invokes.clear();
    }
    let marks = if a.live && !graze::pinned(world, sh.live) { graze::tally(world, &mut sh.grazed, now, &mut ls.grazes) } else {
        ls.grazes.clear();
        Vec::new()
    };
    give_back(sh, a, net, marks, now)
}

/// An animal's OnPlayerSensed mate calls (defence.rs `MateCall`), each on its mate; live, their
/// writes land as a tick's do.
fn sensed_calls(world: &mut World, sh: &mut Shadow, animals: &mut [Animal], calls: Vec<defence::MateCall>, now: f64, ai: Option<&super::Ai>) {
    for c in calls {
        let Some(a) = animals.iter_mut().find(|a| a.ls.id == c.mate() && a.started(now)) else { continue };
        let dt = a.ls.h.dt;
        lend(world, sh, a, now, dt);
        let was = a.ls.h.parts.senses.target;
        defence::mate_call(world, ai.or(world.get_resource::<super::Ai>()).or(sh.ai.as_deref()), &mut a.ls, c);
        if a.ls.h.parts.senses.target != was {
            sh.trace.target(a.ls.id, a.ls.h.parts.senses.target, now);
        }
        if let Some(w) = give_back(sh, a, None, Vec::new(), now) {
            live::apply(world, a.ls.entity, w);
        }
    }
}

/// `ls`'s host gets the frame: clock, pinned needs, the shared navmesh and layers, the world.
fn lend(world: &World, sh: &mut Shadow, a: &mut Animal, now: f64, dt: f32) {
    let ls = &mut a.ls;
    ls.h.now = now;
    ls.h.dt = dt;
    ls.h.smooth_dt = world.resource::<crate::sim::SimTime>().smooth_delta();
    ls.own.needs = restore::needs_of(world, ls.entity);
    ls.h.last_attacked = super::host::last_attacked_of(world, ls.entity);
    if let Some(mut t) = ls.h.rand.0.get_resource_mut::<crate::sim::SimTime>() {
        *t = *world.resource::<crate::sim::SimTime>();
    }
    ls.h.nav = sh.nav.take();
    ls.h.layers = sh.layers.take();
    ls.fam = crate::livestock::familiarity::current(world, ls.entity);
    ls.own.acquaintances = ls.fam.mirror();
    if a.live {
        // the needs queue's RefreshHusbandryClocks sets it on the world between ticks
        let leadable = crate::base::flags::has(world, ls.entity, rsf_ai::livestock::flags::LEADABLE as i32);
        ls.flags = if leadable { ls.flags | rsf_ai::livestock::flags::LEADABLE } else { ls.flags & !rsf_ai::livestock::flags::LEADABLE };
    }
    ls.begin(world);
}

/// `lend` undone; its state entries and unported leaves traced; the host's writes returned when
/// live, else dropped.
fn give_back(sh: &mut Shadow, a: &mut Animal, net: Option<rsf_ai::networking::Inputs>, marks: Vec<rsf_ai::math::V3>, now: f64) -> Option<live::Writes> {
    let ls = &mut a.ls;
    ls.end();
    sh.nav = ls.h.nav.take();
    sh.layers = ls.h.layers.take();
    let writes = a.live.then(|| live::take(ls, net, marks));
    ls.h.montage_invokes.clear();
    ls.h.sends.clear();
    ls.h.flags.clear();
    ls.flag_changes.clear();
    ls.credits.clear();
    ls.adopted = None;
    ls.drinks.clear();
    for (n, t) in ls.entered.drain(..) {
        sh.trace.ours(ls.id, &n, t);
    }
    for u in &ls.unported[a.traced..] {
        sh.trace.unported(ls.id, u, now);
    }
    a.traced = ls.unported.len();
    writes
}

/// `f` on `e`'s animal between frames (an event: a hit), when its window has begun.
fn with_animal(world: &World, e: Entity, f: impl FnOnce(&mut Fsm<Ls>, &mut Ls, &mut Trace, Option<&super::Ai>)) {
    SHADOW.with_borrow_mut(|s| {
        let Some((id, sh)) = s.as_mut() else { return };
        if *id != world.id() {
            return;
        }
        let now = crate::clocks::vanilla::time(world);
        let mut animals = std::mem::take(&mut sh.animals);
        if let Some(a) = animals.iter_mut().find(|a| a.ls.entity == e && a.started(now)) {
            let dt = a.ls.h.dt;
            lend(world, sh, a, now, dt);
            f(&mut a.fsm, &mut a.ls, &mut sh.trace, world.get_resource::<super::Ai>().or(sh.ai.as_deref()));
            // TODO(exact): live, the hook's writes (Hurt's additive send) are dropped: it holds `&World`
            give_back(sh, a, None, Vec::new(), now);
        }
        sh.animals = animals;
    });
}
