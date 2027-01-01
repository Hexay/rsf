//! Live Gen2 animals on ours' decision layer (rsf-ai): the BasicAnimalFsm graph, its state bodies
//! and the navmesh agent, for every animal whose class `+rsf.ai`'s prefab data covers and that no
//! replay puppets. Off by default: replays pin animals (`rsf.pins` `animals`). Per frame, as
//! vanilla: FSM tick, agent tick, then the montage clock. See docs/server/AI.md § Server.

mod agent_side;
pub mod agents;
mod animal_env_to;
mod bite;
pub mod boot_pose;
mod convars;
mod critter;
mod death;
pub(crate) mod detect;
mod encounter;
mod entry_pins;
pub mod env;
pub mod fire;
pub mod food;
mod frog;
pub(crate) mod gen2;
pub(crate) mod guard_env;
pub mod hazards;
mod host;
mod hurt;
pub(super) mod livestock;
mod montage;
mod nav_ready;
mod networking;
pub mod noise;
pub(crate) mod npc_target;
mod place;
mod predator;
mod predator_env;
mod predator_ground;
mod predator_inline;
mod predator_guards;
mod predator_hunt;
mod predator_hurt;
mod predator_invoke;
mod predator_kinds;
pub mod predator_prey;
mod predator_swim;
mod predator_tick;
pub mod queue;
mod restore;
mod restore_ticks;
pub mod scan;
pub(crate) mod sense_component;
pub mod sight;
mod tick;
mod trace;
pub(crate) mod vector;

pub use bite::land_due as land_due_bites;
pub use montage::{PLAY_SERVER_TICK, land_due as land_due_montages, run as run_montage};
pub use predator_invoke::{CLEAN_EXPIRED_FACTS, clean_expired_facts, is_method as is_predator_invoke, land_due as land_due_predator_invokes, run as run_predator_invoke};
pub use death::{on_died, start_ragdoll};
pub use hurt::components_hurt;
pub use livestock::needs as livestock_needs;
pub use livestock::prefab as livestock_prefab;
pub use livestock::save_cache as livestock_save_cache;
pub use livestock::tick_frailty as livestock_tick_frailty;
pub use livestock::vector as livestock_vector;
pub use livestock::walks as livestock_walks;
pub(crate) use nav_ready::BoundAgent;
pub use sense_component::{desired_swim_depth, find_target, get_eye_transform};

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_ai::agent::Agent;
use rsf_ai::animal::basic::{self, BasicHandles};
use rsf_ai::animal::bodies::Bodies;
use rsf_ai::animal::critter::{self as critter_fsm, CritterHandles};
use rsf_ai::fsm::{Fsm, StateId, TransId};
use rsf_ai::montage::Montage;
use rsf_ai::motion_curves::MotionCurves;
use rsf_ai::prefab::Prefab;
use rsf_ai::senses::Senses;
use rsf_ai::vision::Sight;
use rsf_nav::NavMesh;

pub use convars::AiConvars;
use host::Host;

/// Owned data reachable only through `&mut` (the navmesh and corridors are `Send`, not `Sync`).
pub struct Excl<T>(T);

// SAFETY: no `&self` access to the inner value exists, so sharing `&Excl` shares nothing.
unsafe impl<T: Send> Sync for Excl<T> {}

impl<T> Excl<T> {
    pub fn new(t: T) -> Self {
        Self(t)
    }

    pub fn get_mut(&mut self) -> &mut T {
        &mut self.0
    }

    pub fn into_inner(self) -> T {
        self.0
    }
}

use crate::entity::{Networkable, Transform};
use crate::npc::sci2;
use crate::truth::Prefabs;

/// The brains' shared world: prefab data by class, the default navmesh. Their `Random` draws go
/// through `rand` sites (host.rs).
#[derive(Resource, Default)]
pub struct Ai {
    pub prefabs: HashMap<String, Arc<Prefab>>,
    pub nav: Option<Excl<NavMesh>>,
    /// Each Gen2 prefab's `SenseComponent.team` name by prefab id (rsf-ai `prefab::teams`).
    pub teams: HashMap<u32, String>,
    /// Each corpse prefab's `HeadDispenser.SourceEntity` team by prefab id (rsf-ai `prefab::corpse_source_teams`).
    pub corpse_teams: HashMap<u32, String>,
    /// Each Gen2 prefab's `State_Dead.deathStatName` by prefab id (`life_stats::death_stats`).
    pub death_stats: HashMap<u32, String>,
    /// Each `ScientistNPC2` prefab's serialized fields by prefab id.
    pub scientists: HashMap<u32, sci2::fields::Fields>,
    /// The NPC food / fire / noise managers (hazards.rs).
    pub hazards: hazards::Managers,
}

/// A montage ours' player started: its clock and whether it paused the agent.
#[derive(Debug, Clone)]
pub(crate) struct Clip {
    pub m: Montage,
    pub pauses: bool,
    /// A `RootMotionData` play's state (its clock, which `m` mirrors: montage.rs `root_motion_tick`).
    pub rm: Option<Box<rsf_ai::root_motion::PlayServerState>>,
}

/// What a brain keeps between ticks (its host's state).
pub(crate) struct Parts {
    pub prefab: Arc<Prefab>,
    pub bodies: Bodies,
    pub agent: Option<Agent>,
    pub senses: Senses,
    pub sight: Sight,
    /// `SenseComponent`'s hearing / food / fire state.
    pub detect: rsf_ai::sense::detect::Detect,
    /// `NPCEncounterTimer`. Gotcha: `giveUpDurationSeconds` is the default 120 on every hosted
    /// class (truth gen2.json); Crocodile 60 and Tiger/Panther 300 once hosted.
    pub encounter: rsf_ai::encounter::Encounter,
    /// The bite's `DoDamage` invoke time.
    pub bite_at: Option<f64>,
    /// The killing hit's `attackNormal` (`DeathTrans`' payload).
    pub death_hit: Option<[f32; 3]>,
    /// The agent as `OnDied` dropped it (the death clip's speed and facing).
    pub corpse: Option<rsf_ai::life::state::Corpse>,
    /// `State_Dead`'s `StartRagdoll` invoke time.
    pub ragdoll_at: Option<f64>,
    pub clips: Vec<Clip>,
    /// `RootMotionPlayer.currentPlayState`.
    pub current: Option<usize>,
    /// A `CritterAnimalFSM` owner's own state.
    pub critter: Option<critter::Part>,
    /// A restored `WaitForNavMesh`'s pinned exit time ([`restore`]).
    pub nav_ready_at: Option<f64>,
    /// A replay's entries still to pin (entry_pins.rs).
    pub entry_pins: std::collections::VecDeque<entry_pins::Pin>,
}

/// The guards the host fires from outside the tick (`attacked`: BasicAnimalFsm only).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Handles {
    pub death: TransId,
    pub attacked: Option<TransId>,
    pub dead: StateId,
    /// `EncounterEndTrans` (`NPCEncounterTimer.onShouldGiveUp`'s listener; encounter.rs).
    pub encounter_end: Option<TransId>,
}

impl From<BasicHandles> for Handles {
    fn from(h: BasicHandles) -> Self {
        Self { death: h.death, attacked: Some(h.attacked), dead: h.dead, encounter_end: Some(h.encounter_end) }
    }
}

impl From<CritterHandles> for Handles {
    fn from(h: CritterHandles) -> Self {
        Self { death: h.death, attacked: None, dead: h.dead, encounter_end: None }
    }
}

/// The brain's FSM: an animal graph (BasicAnimalFsm, CritterAnimalFSM) or a predator's.
pub(crate) enum Graph {
    Animal(Fsm<Host>),
    Predator(Box<predator::Graph>),
}

impl Graph {
    fn current(&self) -> Option<StateId> {
        match self {
            Self::Animal(f) => f.current,
            Self::Predator(g) => g.fsm.current,
        }
    }

    fn current_name(&self) -> Option<&str> {
        match self {
            Self::Animal(f) => f.current_name(),
            Self::Predator(g) => g.fsm.current_name(),
        }
    }

    /// The last transition taken, described (`rsf.ai.trace`'s `via`).
    fn taken(&self) -> Option<String> {
        match self {
            Self::Animal(f) => f.taken.map(|t| f.describe(t)),
            Self::Predator(g) => g.fsm.taken.map(|t| g.fsm.describe(t)),
        }
    }
}

#[derive(Component)]
pub struct Brain {
    fsm: Graph,
    /// The graph's death trigger and dead state (`attacked`: BasicAnimalFsm only).
    handles: Handles,
    parts: Option<Excl<Parts>>,
}

impl Brain {
    fn is_critter(&self) -> bool {
        self.parts.as_ref().is_some_and(|p| p.0.prefab.critter.is_some())
    }
}

/// Startup: `rsf.ai`'s prefab data and `rsf.navmesh` + `rsf.rustnative`'s navmesh.
pub fn init(world: &mut World) {
    livestock::install(world);
    let cfg = world.resource::<crate::config::ServerConfig>().ai.clone();
    let Some(path) = cfg.prefabs.clone() else { return };
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => sea_init_records(&cfg) + &t,
        Err(e) => return tracing::warn!("rsf.ai {}: {e}", path.display()),
    };
    let curves = motion_curves(world);
    let prefabs: HashMap<String, Arc<Prefab>> = rsf_ai::prefab::load(&text).into_iter().map(|(c, p)| (c, Arc::new(Prefab { curves: curves.clone(), ..p }))).collect();
    let nav = crate::npc::navbuild::shared::of(world, None, None);
    tracing::info!("ai: {} animal classes, navmesh {}", prefabs.len(), nav.is_some());
    let (teams, corpse_teams) = (rsf_ai::prefab::teams(&text), rsf_ai::prefab::corpse_source_teams(&text));
    let truth = world.resource::<crate::config::ServerConfig>().truth.clone();
    let gen2 = std::fs::read_to_string(truth.join(rsf_ai::motion_curves::FILE)).unwrap_or_default();
    let (death_stats, scientists) = (super::life_stats::death_stats(&gen2), sci2::fields::load(&truth, &gen2));
    world.insert_resource(Ai { prefabs, nav: nav.map(Excl), teams, corpse_teams, death_stats, scientists, hazards: Default::default() });
    food::seed(world);
    fire::seed(world);
    trace::install(world);
    restore::install(world);
}

/// The swimmers' full `InitShared` records (their state fields) from the hosted-class file, put
/// before prefabs-<build>.jsonl's gen2.json stubs: `prefab::load` takes a class's first.
fn sea_init_records(cfg: &AiConvars) -> String {
    let Some(text) = livestock::records_path(cfg).and_then(|p| std::fs::read_to_string(p).ok()) else { return String::new() };
    let sea = ["\"fn\":\"Rust.Ai.Gen2.JellyfishFSM.InitShared\"", "\"fn\":\"Rust.Ai.Gen2.SeaTurtleFSM.InitShared\""];
    text.lines().filter(|l| sea.iter().any(|s| l.contains(s))).map(|l| format!("{l}\n")).collect()
}

/// Truth gen2.json's root-motion curves; without the file every curve evaluates to 0.
fn motion_curves(world: &World) -> Arc<MotionCurves> {
    let path = world.resource::<crate::config::ServerConfig>().truth.join(rsf_ai::motion_curves::FILE);
    let curves = MotionCurves::read(&path).unwrap_or_else(|e| {
        tracing::warn!("rsf.ai curves: {e}");
        MotionCurves::default()
    });
    if !curves.skipped.is_empty() {
        tracing::warn!("rsf.ai curves: unported weighting or wrap mode, left out: {:?}", curves.skipped);
    }
    Arc::new(curves)
}

/// Whether `+rsf.ai`'s prefab data covers animal `e`'s class.
pub fn covers(world: &World, e: Entity) -> bool {
    let (Some(ai), Some(n)) = (world.get_resource::<Ai>(), world.get::<Networkable>(e)) else { return false };
    world.resource::<Prefabs>().get(n.prefab_id).is_some_and(|p| ai.prefabs.keys().any(|c| p.is(c)))
}

/// Whether `+rsf.ai.live` replaces `e`'s replay pins with ours' brain: covered and not a critter
/// or swimmer (docs/server/ANIMALS.md § Pins).
pub fn drives_pinned(world: &World, e: Entity) -> bool {
    world.get_resource::<Ai>().and_then(|ai| class_of(world, ai, e)).is_some_and(|p| live_class(world, &p))
}

// TODO: trial switch while critters and swimmers are pinned; goes when they run live by default
// TODO(exact): a swimmer's window-start state (e.g. vanilla's Deactivate) isn't seeded, so a live one starts in Spawning
fn live_class(world: &World, p: &Prefab) -> bool {
    brained(world, p) && ((p.critter.is_none() && p.sea.is_none()) || std::env::var_os("RSF_LIVE_CRITTERS").is_some())
}

/// Whether class `p` gets ours' brain: every non-predator; a swimmer unless the world is a replay's
/// pinned one (see [`live_class`]); Wolf2 unless `rsf.wolf.live 0`; the crocodile under `rsf.croc.live`
/// where the map has a [`ShoreMap`] (without one it can't find the water).
///
/// [`ShoreMap`]: crate::vehicle::shore_drift::ShoreMap
fn brained(world: &World, p: &Prefab) -> bool {
    let ai = &world.resource::<crate::config::ServerConfig>().ai;
    let sea_live = crate::determinism::det(world) || !crate::populate::pinned::active(world) || std::env::var_os("RSF_LIVE_CRITTERS").is_some();
    let croc_live = ai.croc_live && world.contains_resource::<crate::vehicle::shore_drift::ShoreMap>();
    !predator::is_predator(p) || (p.sea.is_some() && sea_live) || (p.wolf.is_some() && !ai.wolf_off) || (p.croc.is_some() && croc_live)
}

/// The class prefab data of animal `e`, if it should get a brain.
fn prefab_of(world: &World, ai: &Ai, e: Entity) -> Option<Arc<Prefab>> {
    let n = world.get::<Networkable>(e)?;
    if crate::animal::puppet::is_puppet(world, n.id.0) || world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead) {
        return None;
    }
    class_of(world, ai, e).filter(|p| brained(world, p))
}

/// The prefab data of animal `e`'s class, if `+rsf.ai` covers it.
fn class_of(world: &World, ai: &Ai, e: Entity) -> Option<Arc<Prefab>> {
    let p = world.resource::<Prefabs>().get(world.get::<Networkable>(e)?.prefab_id)?;
    ai.prefabs.iter().find(|(c, _)| p.is(c)).map(|(_, f)| f.clone())
}

fn map<H: Into<Handles>>((f, h): (Fsm<Host>, H)) -> (Graph, Handles) {
    (Graph::Animal(f), h.into())
}

/// `BasicAnimalFsm.InitShared` / `CritterAnimalFSM.InitShared` for every new animal of a known
/// class.
fn attach(world: &mut World, ai: &mut Ai, animals: &[Entity]) {
    if !scan::attachable(world, ai, animals) {
        return;
    }
    // Gotcha: keep With<Networkable> a filter: a filter-only query walks archetypes by id, one reading &Networkable by hash
    // spawn order, as InitShared's SetFsmActive queues them: a live spawn's net id is its spawn order.
    // TODO(exact): a booted save spawns in file order; a live save's queue is the running vanilla's history
    let mut fresh: Vec<(u64, Entity)> = crate::entity::net_cached::with_query::<Entity, (With<Networkable>, Without<Brain>), _>(world, |q, w| {
        let prefabs = w.resource::<Prefabs>();
        q.iter(w).filter_map(|e| w.get::<Networkable>(e).filter(|n| prefabs.is_animal(n.prefab_id)).map(|n| (n.id.0, e))).collect()
    });
    fresh.sort_unstable();
    let fresh = fresh.into_iter().map(|(_, e)| e);
    for e in fresh {
        if world.resource::<crate::config::ServerConfig>().ai.live
            && let Some(uid) = world.get::<Networkable>(e).map(|n| n.id.0)
            && class_of(world, ai, e).is_some_and(|p| live_class(world, &p))
            && crate::animal::puppet::release(world, uid)
        {
            tracing::info!("rsf.ai.live: {uid} spawned in the window, its pins dropped");
        }
        if livestock::attach_fresh(world, e) {
            continue;
        }
        let Some(prefab) = prefab_of(world, ai, e) else { continue };
        let Some(tf) = world.get::<Transform>(e).cloned() else { continue };
        let r = crate::math::unity::euler(rsf_physics::v3(tf.rotation.x, tf.rotation.y, tf.rotation.z));
        give_brain(world, ai, e, prefab, [tf.position.x, tf.position.y, tf.position.z], [r.x, r.y, r.z, r.w]);
    }
}

/// `BasicAnimalFsm` / `CritterAnimalFSM` / a predator FSM's `InitShared` for animal `e` of class `prefab`,
/// its agent bound at `at`/`rot`.
fn give_brain(world: &mut World, ai: &mut Ai, e: Entity, prefab: Arc<Prefab>, at: [f32; 3], rot: [f32; 4]) {
    // SwimmingNPCFSM.workQueue is the critters'; a swimmer moves by ServerSwim (MovesOnNavmesh false).
    // Its RustNavMeshAgent is still bound: NPCNetworking.Tick reads its desiredSwimDepth
    let sea = prefab.sea.is_some();
    let mut agent = match (&mut ai.nav, prefab.agent.clone()) {
        (Some(nav), Some(p)) => Some(Agent::new(nav.get_mut(), p, at, rot)),
        _ => None,
    };
    if let Some(a) = &mut agent {
        (a.ext.swim_speed, a.ext.swim_sprint_speed) = prefab.swim_speeds;
    }
    // a critter's bind moves only its nav position: Deactivate pauses it before any agent tick
    // writes the transform, which keeps the save's pose until Unpause's Warp (npc42 capture:
    // rabbit 2690 next y 6.533 vs transform 6.469 from f0 to its death)
    // (a live crocodile's OnEnable synced it already: boot_pose.rs)
    if let Some(a) = &mut agent
        && (prefab.critter.is_some() || (a.p.can_swim && world.contains_resource::<crate::rand::shared::Shared>()))
    {
        a.hold_at(at);
    }
    let now = crate::clocks::vanilla::time(world);
    let ((fsm, handles), part) = match &prefab.critter {
        Some(c) => {
            // TimeSinceLastInterest = 0 at InitShared; a saved critter's ran at vanilla's load, whose Time.time no
            // capture records: TODO(exact) ~0, so its first 60 s interest timeout has passed by any window
            let born = if world.get::<crate::entity::saved::Restored>(e).is_some() { 0.0 } else { now as f32 };
            let mind = critter_fsm::Mind { location: None, last_interest: born };
            let (mut fsm, handles) = critter_fsm::build::<Host>(c);
            rsf_ai::animal::critter_fsm::init_no_players(&mut fsm, now as f32);
            let part = critter::Part { mind, hearing: critter_fsm::Hearing::server_init(now as f32), frog: frog::attach(world, e), ..Default::default() };
            (map((fsm, handles)), Some(part))
        }
        None => match predator::build(&prefab) {
            Some(mut g) => {
                if sea {
                    rsf_ai::predator::sea::init_no_players(&mut g.fsm, now as f32);
                }
                // TODO(exact): TigerFSM's EncounterEndTrans (no tiger graph on the server)
                let encounter_end = g.wolf.map(|w| w.encounter_end).or(g.croc.map(|c| c.encounter_end));
                let h = Handles { death: g.death, attacked: None, dead: g.dead, encounter_end };
                ((Graph::Predator(Box::new(g)), h), None)
            }
            None => (map(basic::build::<Host>(&prefab.basic)), None),
        },
    };
    let mut sight = Sight { params: prefab.sight.clone(), ..Sight::default() };
    sight.allies.init_shared(now);
    let parts = Parts { senses: prefab.senses.clone(), detect: prefab.detect.clone(), encounter: Default::default(), prefab, bodies: Bodies::default(), agent, sight, bite_at: None, death_hit: None, corpse: None, ragdoll_at: None, clips: Vec::new(), current: None, critter: part, nav_ready_at: None, entry_pins: Default::default() };
    let brain = Brain { fsm, handles, parts: Some(Excl(parts)) };
    let critter = brain.is_critter() || sea;
    match crate::item_physics::net_position::animal_tick(world, e) {
        Some(t) => _ = world.entity_mut(e).insert((brain, t, crate::item_physics::net_position::LateTick)),
        None => _ = world.entity_mut(e).insert(brain),
    }
    queue::activate(world, e, critter);
    queue::enable_agent(world, e);
}

/// Brain `e`'s parts lent to `f` with the world and `Ai` (the brain's own tick holds them
/// otherwise). `None`: no brain, or no `Ai`.
pub(crate) fn with_parts<R>(world: &mut World, e: Entity, f: impl FnOnce(&World, &Ai, &mut Parts) -> R) -> Option<R> {
    if !world.contains_resource::<Ai>() {
        return None;
    }
    let mut parts = world.get_mut::<Brain>(e)?.parts.take()?;
    let r = world.resource_scope::<Ai, _>(|w, ai| f(w, &ai, parts.get_mut()));
    if let Some(mut b) = world.get_mut::<Brain>(e) {
        b.parts = Some(parts);
    }
    Some(r)
}

/// `f` with a lent-out `ai` back in the world: a brain's hit lands while it holds `ai` (a tick's
/// bite, an invoke's `DoDamage`), and the target brain's `on_hurt` needs it to react.
pub(crate) fn with_ai<R>(world: &mut World, ai: &mut Ai, f: impl FnOnce(&mut World) -> R) -> R {
    world.insert_resource(std::mem::take(ai));
    let r = f(world);
    *ai = world.remove_resource::<Ai>().unwrap_or_default();
    r
}

/// The vanilla time of the last brain pass; while a pass holds `Ai`, its managers (hazards.rs).
#[derive(Resource)]
struct Pass {
    at: f64,
    hazards: Option<hazards::Managers>,
    queues: queue::Queues,
}

fn pass_mut(world: &mut World) -> Mut<'_, Pass> {
    if !world.contains_resource::<Pass>() {
        world.insert_resource(Pass { at: f64::NEG_INFINITY, hazards: None, queues: Default::default() });
    }
    world.resource_mut::<Pass>()
}

/// The det boot's held pins (`Draws::start_pass`) as the draws' pins for the start frame's work
/// queues (`on`), whether there were any; then (`!on`) dropped, as the InitState after them does.
fn start_pass_pins(world: &mut World, on: bool) -> bool {
    let Some(mut d) = world.get_resource_mut::<crate::rand::Draws>() else { return false };
    if !on {
        d.sites.clear();
        return true;
    }
    if d.start_pass.is_empty() {
        return false;
    }
    d.sites = std::mem::take(&mut d.start_pass);
    true
}

/// A scientist's turn, the pass's terrain layers back in the world for it.
fn scientist_job(world: &mut World, ai: &mut Ai, grids: &sight::Grids, layers: &mut Option<crate::world::layers::TerrainLayers>, e: Entity, now: f64) -> Option<bool> {
    if !sci2::is_brained(world, e) {
        return None;
    }
    if let Some(l) = layers.take() {
        world.insert_resource(l);
    }
    let ran = sci2::run_job(world, ai, grids, e, now);
    *layers = world.remove_resource();
    ran
}

/// The frame's brains: attach new animals, then tick each (`tick::tick`); their agents follow in
/// [`agents::frame`].
pub fn frame(world: &mut World) {
    let now = crate::clocks::vanilla::time(world);
    // one pass per vanilla instant: a frame ours splits, or the replay's held opening, repeats it
    if world.get_resource::<Pass>().is_some_and(|p| p.at >= now) {
        return;
    }
    pass_mut(world).at = now;
    hazards::tick(world);
    livestock::frame(world);
    let mark = queue::queued(world);
    let Some(mut ai) = world.remove_resource::<Ai>() else {
        let mut none = Ai::default();
        sci2::attach_new(world, &none);
        let grids = sight::Grids::of(world, &[]);
        queue::run_list(world, false, |w, e| sci2::run_job(w, &mut none, &grids, e, now).unwrap_or(true));
        return;
    };
    let lent = hazards::lend(world, &mut ai);
    let animals = scan::animals(world);
    attach(world, &mut ai, &animals);
    sci2::attach_new(world, &ai);
    queue::sort_new(world, mark);
    sci2::apply_wakes(world);
    let mut layers = world.remove_resource::<crate::world::layers::TerrainLayers>();
    let grids = sight::Grids::of(world, &animals);
    let start_pass = start_pass_pins(world, true);
    // ServerMgr.Update: defaultWorkQueue.RunList, then critterWorkQueue.RunList
    for critter in [false, true] {
        queue::run_list(world, critter, |world, e| {
            // draws keyed per animal, as RandTap tags vanilla's Gen2 calls
            let uid = world.get::<Networkable>(e).map(|n| n.id.0);
            if world.get::<Brain>(e).is_none()
                && let Some(ran) = livestock::run_job(world, &ai, &grids, e, now).or_else(|| scientist_job(world, &mut ai, &grids, &mut layers, e, now))
            {
                return ran;
            }
            let rec = match uid.map_or(restore::Due::Run, |u| restore::take(world, u, now)) {
                restore::Due::Wait => {
                    trace::record(world, e);
                    return true;
                }
                restore::Due::Enter(r) => Some(*r),
                restore::Due::Run => None,
            };
            let queued = uid.is_none_or(|u| queue::runs(world, u, now));
            if crate::rand::with_scope(world, uid, |w| tick::tick(w, e, &mut ai, &grids, &mut layers, rec, queued)) {
                queue::agent_due(world, e);
            } else {
                trace::record(world, e);
            }
            queued
        });
    }
    livestock::ran_queue(world, now);
    if start_pass {
        start_pass_pins(world, false);
    }
    if let Some(l) = layers {
        world.insert_resource(l);
    }
    hazards::take_back(world, &mut ai, lent);
    world.insert_resource(ai);
    hazards::late(world);
}
