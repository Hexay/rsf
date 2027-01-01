//! Live `ScientistNPC2` (Scientist2FSM, rsf-ai `scientist`): the oil rigs' scientists on their
//! rigs' independent navmeshes. With `+rsf.npc.live 1` each gets a brain at its first frame; per
//! frame, at its turn in the animals' `defaultWorkQueue` (`animal::brain::queue`), the FSM tick then
//! its agent (`RustNavMeshAgent.Tick`), then the body. See docs/server/AI.md § Scientist2.

pub mod doors;
mod host;
mod poses;
pub mod zones;

pub use poses::Sci2Poses;

use bevy_ecs::prelude::*;
use rsf_ai::agent::{Agent, Params};
use rsf_ai::fsm::Fsm;
use rsf_ai::scientist::graph::{self, Handles};
use rsf_ai::scientist::patrol::Patrol;
use rsf_ai::senses::Senses;
use rsf_ai::vision::Sight;
use rsf_nav::NavMesh;

use crate::animal::brain::gen2::Gen2;
use crate::animal::brain::{Ai, Excl, queue};
use crate::entity::{Networkable, Transform};
use crate::npc::brain::NpcAi;
use crate::npc::navbuild::indnav::Navs;
use host::Host;

/// What a brain keeps between ticks.
pub(crate) struct Parts {
    pub agent: Option<Agent>,
    /// The bound independent navmesh (`None` = the default).
    pub bound: Option<usize>,
    pub patrol: Patrol,
    /// `ClientAnim.IsRelaxed` (TODO: networked anim flags).
    pub relaxed: bool,
    /// `SenseComponent`, as InitShared leaves it (its Tick isn't ported for scientists).
    pub senses: Senses,
    pub sight: Sight,
    pub zone: zones::Kept,
}

#[derive(Component)]
pub struct Sci2Brain {
    fsm: Fsm<Host>,
    #[allow(dead_code)]
    handles: Handles,
    parts: Option<Excl<Parts>>,
    /// `NpcSleepingComponent` asleep: `componentsToSleep` (the FSM, shooting, the agent) off.
    sleeping: bool,
}

#[crate::probe::hit]
/// port: Rust.Ai.Gen2.NpcSleepingComponent.SetSleeping — the flag and `limitNetworking` (asleep:
/// into Limbo; awake: back to its grid group), the FSM off or back at its queue's tail.
/// TODO: the agent's OnDisable/OnEnable, the FSM's `_lastTickTime` reset.
fn set_sleeping(world: &mut World, e: Entity, brain: &mut Sci2Brain, on: bool) {
    use crate::entity::groups::switch_group;
    use crate::entity::network::send_network_group_change;
    use crate::entity::saved::LimitNetworking;
    if brain.sleeping == on {
        return;
    }
    brain.sleeping = on;
    if on {
        queue::deactivate(world, e);
    } else {
        queue::activate(world, e, false);
    }
    let group = if on {
        world.entity_mut(e).insert(LimitNetworking);
        crate::entity::visibility::LIMBO_GROUP
    } else {
        world.entity_mut(e).remove::<LimitNetworking>();
        crate::entity::regroup::grid_group(world, e)
    };
    if switch_group(world, e, group) {
        send_network_group_change(world, e);
    }
}

/// scientist2.prefab's `RustNavMeshAgent` (capture deepsea-npc32, scientist-slim.jsonl agent
/// ticks). `_desiredSpeed` is unmeasured: Patrol's enter
/// writes it before the first tick.
pub fn agent_params() -> Params {
    Params {
        speeds: [1.7, 1.7, 2.8, 5.5, 5.5, 5.5],
        acceleration: 10.0,
        deceleration: 2.0,
        emergency_deceleration: 10.0,
        angular_speed: 120.0,
        max_turn_radius: 2.0,
        base_offset: 0.0,
        desired_speed: 0.0,
        can_steer: false,
        let_unity_move: false,
        agent_type_radius: 0.5,
        can_swim: false,
        can_open_doors: true,
        minimum_gait: 0,
        stopping_distance: 0.25,
        update_position: true,
        update_rotation: true,
        npc_doors_open_for_entity: false,
        // gen2.json Scientist2.prefab
        desired_swim_depth: 0.7,
    }
}

fn is_sci2(world: &World, e: Entity) -> bool {
    let Some(n) = world.get::<Networkable>(e) else { return false };
    world.resource::<crate::truth::Prefabs>().get(n.prefab_id).is_some_and(|p| p.is("ScientistNPC2"))
}

#[derive(PartialEq)]
struct ScientistsKey;

/// Every networked `ScientistNPC2`.
fn scientists(world: &mut World) -> std::sync::Arc<Vec<(u64, Entity)>> {
    crate::entity::net_cached::net_cached(world, ScientistsKey, |w| crate::entity::net_cached::of_prefabs(w, |p| p.is("ScientistNPC2")))
}

/// Alive, placed and without a brain.
fn attachable(world: &World, e: Entity) -> bool {
    !is_brained(world, e) && world.get::<Transform>(e).is_some() && !world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead)
}

/// The bound navmesh, moved out of `ai` for a tick (`put_nav` returns it).
fn take_nav(ai: &mut NpcAi, bound: Option<usize>) -> Option<NavMesh> {
    match bound {
        Some(i) => ai.ind.get_mut(i)?.nav.take().map(Excl::into_inner),
        None => ai.nav.take().map(Excl::into_inner),
    }
}

fn put_nav(ai: &mut NpcAi, bound: Option<usize>, nav: Option<NavMesh>) {
    let slot = match bound {
        Some(i) => match ai.ind.get_mut(i) {
            Some(m) => &mut m.nav,
            None => return,
        },
        None => &mut ai.nav,
    };
    if let Some(n) = nav {
        *slot = Some(Excl::new(n));
    }
}

/// port: Rust.Ai.Gen2.Scientist2FSM.InitShared
/// The graph, and the agent bound where the body stands (`BindNavmeshAt`).
#[crate::probe::hit]
fn attach(world: &mut World, ai: &mut NpcAi) {
    let all = scientists(world);
    if !all.iter().any(|&(_, e)| attachable(world, e)) {
        return;
    }
    // the query's own order: `all` may be older than an entity's last move between tables
    let fresh: Vec<Entity> = world.query_filtered::<Entity, (With<Networkable>, Without<Sci2Brain>)>().iter(world).collect();
    for e in fresh {
        if !is_sci2(world, e) || !attachable(world, e) {
            continue;
        }
        let Some((p, q)) = pose(world, e) else { continue };
        let navs = Navs::new(&mut ai.nav, &mut ai.ind);
        let bound = navs.bind_at(p);
        let agent = navs.mesh(bound).map(|n| Agent::new_in(n, agent_params(), p, q, navs.space(bound)));
        let uid = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
        tracing::debug!(target: "rsf_server::npc", "sci2 attach {uid} at {p:?}: bound {bound:?}, agent {}", agent.is_some());
        poses::spawned(world, uid, p);
        crate::npc::brain::agent::sync_spawn_pose(world, e, agent.as_ref());
        let mut brain = init_shared(world, agent, bound, zones::Kept::init_shared(world, &ai.data.npc_zones, e));
        queue::activate(world, e, false);
        if crate::npc::entity_zones::register(world, e, p) {
            set_sleeping(world, e, &mut brain, true);
        }
        world.entity_mut(e).insert(brain);
    }
}

fn pose(world: &World, e: Entity) -> Option<([f32; 3], [f32; 4])> {
    let tf = world.get::<Transform>(e)?;
    let r = tf.rotation;
    let q = crate::math::unity::euler(rsf_physics::v3(r.x, r.y, r.z));
    Some(([tf.position.x, tf.position.y, tf.position.z], [q.x, q.y, q.z, q.w]))
}

/// The brain as InitShared leaves it: the graph, patrol speed, `SenseComponent.InitShared`, its zone.
fn init_shared(world: &World, agent: Option<Agent>, bound: Option<usize>, zone: zones::Kept) -> Sci2Brain {
    let (fsm, handles) = graph::build::<Host>();
    let patrol = Patrol { speed: 1, ..Patrol::default() };
    // TODO(exact): Scientist2's serialized sense fields (gen2.json: team, timeToForgetSightings, vision) aren't in data/ai
    let mut sight = Sight::default();
    sight.allies.init_shared(crate::clocks::vanilla::time(world));
    let parts = Parts { agent, bound, patrol, relaxed: false, senses: Senses::default(), sight, zone };
    Sci2Brain { fsm, handles, parts: Some(Excl::new(parts)), sleeping: false }
}

/// The vector bench's scientist brain (`crate::vector::gen2`): [`init_shared`] with the agent on
/// the bench's navmesh at the body's position and `rotation` (the pre's recorded one); `false` =
/// not a scientist.
pub(crate) fn bench_attach(world: &mut World, e: Entity, nav: Option<&NavMesh>, rotation: [f32; 4]) -> bool {
    let Some((p, _)) = pose(world, e).filter(|_| is_sci2(world, e)) else { return false };
    let agent = nav.map(|n| Agent::new(n, agent_params(), p, rotation));
    let brain = init_shared(world, agent, None, zones::Kept::default());
    world.entity_mut(e).insert(brain);
    true
}

pub fn is_brained(world: &World, e: Entity) -> bool {
    world.get::<Sci2Brain>(e).is_some()
}

/// Scientist `e`'s Gen2 components lent to `f` (see `animal::brain::gen2`).
pub(crate) fn with_gen2<R>(world: &mut World, e: Entity, f: impl FnOnce(&World, &Ai, Gen2) -> R) -> Option<R> {
    if !world.contains_resource::<Ai>() {
        return None;
    }
    let mut parts = world.get_mut::<Sci2Brain>(e)?.parts.take()?;
    let r = world.resource_scope::<Ai, _>(|w, ai| {
        let p = parts.get_mut();
        f(w, &ai, Gen2 { senses: &mut p.senses, sight: &mut p.sight, agent: &mut p.agent })
    });
    if let Some(mut b) = world.get_mut::<Sci2Brain>(e) {
        b.parts = Some(parts);
    }
    Some(r)
}

/// The wakes' transitions applied to their scientists.
pub(crate) fn apply_wakes(world: &mut World) {
    for (e, wake) in crate::npc::entity_zones::tick(world) {
        let Some(mut brain) = world.get_entity_mut(e).ok().and_then(|mut m| m.take::<Sci2Brain>()) else { continue };
        set_sleeping(world, e, &mut brain, !wake);
        world.entity_mut(e).insert(brain);
    }
    poses::record_sleeping(world);
}

/// Brains for the frame's new scientists.
pub(crate) fn attach_new(world: &mut World) {
    if !world.resource::<crate::config::ServerConfig>().ai.npc_live {
        return;
    }
    let Some(mut ai) = world.remove_resource::<NpcAi>() else { return };
    attach(world, &mut ai);
    world.insert_resource(ai);
}

/// port: FSMComponent.TickFSMWorkQueue.RunJob — scientist `e`'s turn in defaultWorkQueue
/// (`animal::brain::frame`), then its agent's tick. `None`: no scientist; else whether its RunJob ran.
// TODO(exact): vanilla's agents tick after both FSM queues and the swimmers (TickEnabledComponents)
#[crate::probe::hit]
pub(crate) fn run_job(world: &mut World, e: Entity, now: f64) -> Option<bool> {
    if !is_brained(world, e) || !world.contains_resource::<NpcAi>() {
        return None;
    }
    let uid = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    let queued = queue::runs(world, uid, now);
    if world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead) {
        return Some(queued);
    }
    let mut brain = world.entity_mut(e).take::<Sci2Brain>()?;
    let parts = brain.parts.take().map(Excl::into_inner)?;
    let mut ai = world.remove_resource::<NpcAi>()?;
    let bound = parts.bound;
    let nav = take_nav(&mut ai, bound);
    let mut h = Host::new(world, e, parts, nav);
    let mut net = None;
    if queued {
        if brain.fsm.current.is_none() {
            graph::start(&mut brain.fsm, &mut h);
        }
        brain.fsm.tick(&mut h);
        // TODO(exact): the scientist's SenseComponent never ticks yet, so no target: its eye looks along the body
        net = h.parts.agent.as_ref().map(|a| rsf_ai::networking::Inputs {
            eye_rotation: rsf_ai::vision::sight::eye_transform(a.position, a.position, a.rotation, None, a.override_dir.is_some(), false).1,
            desired_swim_depth: a.ext.desired_swim_depth,
            has_target: false,
        });
    }
    let moved = h.agent_tick();
    let (parts, nav) = h.finish(world);
    let can_open = parts.agent.as_ref().filter(|_| moved).map(|a| a.p.can_open_doors);
    put_nav(&mut ai, bound, nav);
    brain.parts = Some(Excl::new(parts));
    world.entity_mut(e).insert(brain);
    world.insert_resource(ai);
    if let Some(can_open) = can_open {
        doors::try_open_doors(world, e, can_open);
    }
    if let Some(i) = net {
        crate::npc::networking::tick(world, e, &i);
    }
    poses::record(world, e, uid);
    Some(queued)
}
