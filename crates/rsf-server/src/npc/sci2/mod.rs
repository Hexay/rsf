//! Live `ScientistNPC2` (Scientist2FSM, rsf-ai `scientist`): the oil rigs' scientists on their
//! rigs' independent navmeshes. With `+rsf.npc.live 1` each gets a brain at its first frame; per
//! frame tick.rs runs it: senses and FSM at its turn in the animals' `defaultWorkQueue`
//! (`animal::brain::queue`), its agent in the agent pass, its gun last. See docs/server/AI.md
//! § Scientist2.

mod backpack;
mod cover;
pub mod doors;
pub mod fields;
mod gun;
mod host;
mod patrol_env;
mod poses;
mod push;
mod senses;
mod target;
mod tick;
pub mod zones;

pub use poses::Sci2Poses;
pub(crate) use senses::on_hurt;
pub use tick::guns;
pub(crate) use tick::{run_job, step_agent};

use bevy_ecs::prelude::*;
use rsf_ai::agent::{Agent, Params};
use rsf_ai::blackboard::Blackboard;
use rsf_ai::fsm::Fsm;
use rsf_ai::scientist::dogfight::DogFight;
use rsf_ai::scientist::flank::Flank;
use rsf_ai::scientist::graph::{self, Handles};
use rsf_ai::scientist::grenade::Grenade;
use rsf_ai::scientist::hide::Hide;
use rsf_ai::scientist::patrol::Patrol;
use rsf_ai::scientist::peek::Peek;
use rsf_ai::scientist::rush::Rush;
use rsf_ai::scientist::search::Search;
use rsf_ai::scientist::surprised::Surprised;
use rsf_ai::sense::detect::Detect;
use rsf_ai::senses::Senses;
use rsf_ai::vision::Sight;
use rsf_nav::NavMesh;

use crate::animal::brain::gen2::Gen2;
use crate::animal::brain::{Ai, Excl, queue};
use crate::base::flags::{RESERVED5, has};
use crate::entity::{Networkable, Transform};
use crate::npc::brain::NpcAi;
use crate::npc::navbuild::indnav::Navs;
use fields::Fields;
use host::Host;

/// What a brain keeps between ticks.
pub(crate) struct Parts {
    pub agent: Option<Agent>,
    /// The bound independent navmesh (`None` = the default).
    pub bound: Option<usize>,
    pub patrol: Patrol,
    pub dog_fight: DogFight,
    pub surprised: Surprised,
    pub hide: Hide,
    pub peek: Peek,
    pub rush: Rush,
    /// Search's and SearchPastLKP's: both forget it on exit.
    pub search: Search,
    pub flank: Flank,
    /// `_infoZone` (`NpcAi::data`'s index), once asked for.
    pub info_zone: Option<usize>,
    /// `SenseComponent`: targeting, sight and memory, hearing.
    pub senses: Senses,
    pub sight: Sight,
    pub detect: Detect,
    pub zone: zones::Kept,
    pub blackboard: Blackboard,
    pub grenade: Grenade,
    /// The heavy's.
    pub backpack: Option<backpack::Backpack>,
    /// `NpcShootingComponent`.
    pub gun: gun::Gun,
}

#[derive(Component)]
pub struct Sci2Brain {
    fsm: Fsm<Host>,
    handles: Handles,
    parts: Option<Excl<Parts>>,
    /// `NpcSleepingComponent` asleep: `componentsToSleep` (the FSM, shooting, the agent) off.
    sleeping: bool,
}

#[crate::probe::hit]
/// port: Rust.Ai.Gen2.NpcSleepingComponent.SetSleeping — the flag and `limitNetworking` (asleep:
/// into Limbo; awake: back to its grid group), the FSM and the agent off or back at their lists'
/// tails. TODO: the rest of the agent's OnDisable/OnEnable, the FSM's `_lastTickTime` reset.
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
        queue::disable_agent(world, e);
    } else {
        queue::activate(world, e, false);
        queue::enable_agent(world, e);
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

/// port: Rust.Ai.Gen2.Scientist2FSM.InitShared
/// The graph (the shotgun's and the heavy's own), and the agent bound where the body stands (`BindNavmeshAt`).
#[crate::probe::hit]
fn attach(world: &mut World, ai: &Ai, npc: &mut NpcAi) {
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
        let navs = Navs::new(&mut npc.nav, &mut npc.ind);
        let bound = navs.bind_at(p);
        let agent = navs.mesh(bound).map(|n| Agent::new_in(n, agent_params(), p, q, navs.space(bound)));
        let (uid, prefab) = world.get::<Networkable>(e).map_or((0, 0), |n| (n.id.0, n.prefab_id));
        tracing::debug!(target: "rsf_server::npc", "sci2 attach {uid} at {p:?}: bound {bound:?}, agent {}", agent.is_some());
        poses::spawned(world, uid, p);
        crate::npc::brain::agent::sync_spawn_pose(world, e, agent.as_ref());
        let fields = ai.scientists.get(&prefab).cloned().unwrap_or_default();
        let zone = zones::Kept::init_shared(world, &npc.data.npc_zones, e);
        let mut brain = init_shared(world, e, agent, bound, zone, fields);
        queue::activate(world, e, false);
        queue::enable_agent(world, e);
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

/// `SenseComponent.EyePosition` of scientist `e` standing at `at`.
pub(crate) fn eye_position(world: &World, e: Entity, at: [f32; 3]) -> [f32; 3] {
    rsf_ai::vision::sight::eye_position(true, has(world, e, RESERVED5), at, at)
}

/// The brain as InitShared leaves it: the graph, patrol speed, `SenseComponent.InitShared`, its zone.
fn init_shared(world: &World, e: Entity, agent: Option<Agent>, bound: Option<usize>, zone: zones::Kept, f: Fields) -> Sci2Brain {
    let (fsm, handles) = graph::build::<Host>(f.class);
    let patrol = Patrol { speed: 1, ..Patrol::default() };
    let mut sight = Sight { params: f.sight, ..Sight::default() };
    sight.allies.init_shared(crate::clocks::vanilla::time(world));
    let gun = gun::Gun::new(world, e, f.shooting);
    let parts = Parts { agent, bound, patrol, dog_fight: DogFight::default(), surprised: f.surprised, hide: f.hide, peek: f.peek, rush: f.rush, search: f.search, flank: f.flank, info_zone: None, senses: f.senses, sight, detect: f.detect, zone, blackboard: Blackboard::default(), grenade: f.grenade, backpack: f.backpack, gun };
    Sci2Brain { fsm, handles, parts: Some(Excl::new(parts)), sleeping: false }
}

/// The vector bench's scientist brain (`crate::vector::gen2`): [`init_shared`] with the agent on
/// the bench's navmesh at the body's position and `rotation` (the pre's recorded one); `false` =
/// not a scientist.
pub(crate) fn bench_attach(world: &mut World, e: Entity, nav: Option<&NavMesh>, rotation: [f32; 4]) -> bool {
    let Some((p, _)) = pose(world, e).filter(|_| is_sci2(world, e)) else { return false };
    let agent = nav.map(|n| Agent::new(n, agent_params(), p, rotation));
    let brain = init_shared(world, e, agent, None, zones::Kept::default(), Fields::default());
    world.entity_mut(e).insert(brain);
    true
}

pub fn is_brained(world: &World, e: Entity) -> bool {
    world.get::<Sci2Brain>(e).is_some()
}

/// Scientist `e`'s `BlackboardComponent`.
pub(crate) fn blackboard(world: &mut World, e: Entity) -> Option<&mut Blackboard> {
    let parts = world.get_mut::<Sci2Brain>(e)?.into_inner().parts.as_mut()?;
    Some(&mut parts.get_mut().blackboard)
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

/// Brains for the frame's new scientists; `ai` is out of the world for the pass.
pub(crate) fn attach_new(world: &mut World, ai: &Ai) {
    if !world.resource::<crate::config::ServerConfig>().ai.npc_live {
        return;
    }
    let Some(mut npc) = world.remove_resource::<NpcAi>() else { return };
    attach(world, ai, &mut npc);
    world.insert_resource(npc);
}
