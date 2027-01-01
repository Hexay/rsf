//! Live Gen1 NPC brains (`crates/rsf-npc`: ScientistBrain, ScarecrowBrain) behind `+rsf.npc.live 1`;
//! off by default, so replays keep puppeting NPCs (`rsf.pins` `npcs`). Every scenario/spawn-group
//! NPC whose prefab truth `npcs.json` covers gets a brain at its first frame (`InitializeAI`),
//! thinks each frame its rate allows (`AIThinkManager` with no budget), and moves through its
//! `BaseNavigator` over rsf-ai's agent on rsf-nav. See docs/server/NPCS.md § Live brains.

pub(crate) mod agent;
mod aim;
mod arms;
mod body;
mod claims;
pub mod data;
pub mod dump;
pub mod dwelling;
pub mod events_api;
mod grid;
mod host;
mod nav;
pub mod navtiles;
pub mod overrides;
mod points;
mod sense;
mod sleep;
pub mod spawner_nav;
mod strike;
mod think;
mod throw;
pub(crate) mod vector;
pub(crate) mod wake_trigger;
pub mod world_zones;
mod zones;

pub use arms::{TRIGGER_DOWN, trigger_down};
pub use body::on_parent_changing;
pub use claims::{CLEAR_USED, clear_used, point_exists, point_type};
pub use sleep::{zone_exists_at, zone_index_sleeping, zone_sleeping_at};
pub use zones::for_point as zone_for_point;
pub use strike::{STRIKE, server_use as melee_server_use, strike};
pub use think::{SERVER_THINK, load_balanced, server_think};

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_ai::agent::Agent;
use rsf_nav::NavMesh;
use rsf_npc::brain::{Bodies, Brain, Core};
use rsf_npc::nav::Npc;
use rsf_npc::navigator::Navigator;
use rsf_npc::scarecrow::Scarecrow;
use rsf_npc::scientist::Scientist;
use rsf_npc::senses::Senses;
use rsf_npc::weapons::Fire;

use crate::animal::brain::Excl;
use crate::entity::{Networkable, Transform};
use data::{NpcClass, NpcData};
pub(crate) use aim::Facing;
pub(crate) use host::Live;

#[derive(Resource)]
pub struct NpcAi {
    pub data: NpcData,
    pub nav: Option<Excl<NavMesh>>,
    /// Independent navmeshes' native meshes (`navbuild::indnav`).
    pub ind: Vec<crate::npc::navbuild::indnav::IndMesh>,
    pub used: claims::Claims,
    /// Each zone's picker state (`data::Zone::picker`), indexed as `data.zones`.
    pub zones: Vec<rsf_npc::zone::Zone>,
}

/// The brain's class (`HumanNPC.Brain` = ScientistBrain, `ScarecrowNPC.Brain` = ScarecrowBrain).
pub(crate) enum Kind {
    Scientist(Brain<Scientist>),
    Scarecrow(Brain<Scarecrow>),
}

/// The NPC's engine half the host answers from: senses, navigator, agent, fire timeline.
pub(crate) struct Body {
    pub class: Arc<NpcClass>,
    pub senses: Senses,
    pub navigator: Navigator,
    pub agent: Option<Agent>,
    /// `RustNavMeshAgent.boundNavmesh`: an independent navmesh's index, `None` = the default.
    pub bound: Option<usize>,
    /// `Agent.enabled`.
    pub agent_on: bool,
    /// `CalculatePath`'s result, for `Agent.SetPath`.
    pub path: Option<rsf_ai::agent::NavPath>,
    pub fire: Fire,
    /// `IsInvoking(TriggerDown)`.
    pub trigger_held: bool,
    /// The movement tick's next due time when no lockstep invoke handler runs it.
    pub next_move: Option<f32>,
    pub facing: Facing,
    /// `BaseAIBrain.lastMovementTickTime` (realtime).
    pub last_move_tick: f32,
    /// `HumanNPC.cachedInfoZone` / `nextZoneSearchTime`.
    pub info_zone: Option<usize>,
    pub next_zone_search: f32,
    pub thrower: rsf_npc::thrown::Thrower,
    /// `DoThrow`'s coroutine: (thrown weapon, target, due).
    pub throwing: Option<(u64, u64, f32)>,
    pub eyes: aim::Eyes,
    /// Its anchored NPCSpawner's `VirtualInfoZone` / `AStarGraph` and the entity they ride.
    pub spawner: Option<(Entity, Arc<spawner_nav::SpawnerNav>)>,
}

#[derive(Component)]
pub struct NpcBrain {
    kind: Kind,
    body: Option<Excl<Body>>,
}

/// The world's zones, none without a map.
fn world_zones(world: &World) -> Vec<data::Zone> {
    let (Some(info), Some(prefabs)) = (world.get_resource::<crate::world::WorldInfo>(), world.get_resource::<crate::truth::Prefabs>()) else { return Vec::new() };
    world_zones::build(&info.prefabs, &prefabs.monument_zones, wake_trigger::setup_ai_ran(world))
}

pub(crate) fn npc_zones(world: &World) -> Vec<rsf_ai::sense::zone::NpcZone> {
    let (Some(info), Some(prefabs)) = (world.get_resource::<crate::world::WorldInfo>(), world.get_resource::<crate::truth::Prefabs>()) else { return Vec::new() };
    crate::npc::sci2::zones::build(&info.prefabs, &prefabs.npc_zones)
}

/// Startup with `rsf.npc.live`, before the save loads: npcs.json (`rsf.npcs`, else the truth dir's), the
/// designs beside `rsf.rustnative`'s install and the world's zones, which saved dwellings add their points to.
pub fn load(world: &mut World) {
    let cfg = world.resource::<crate::config::ServerConfig>();
    if !cfg.ai.npc_live {
        return;
    }
    let npcs = cfg.ai.npcs.clone().unwrap_or_else(|| cfg.truth.join("npcs.json"));
    let ai = cfg.ai.clone();
    let Some(designs) = ai.npc_designs.clone().or_else(|| data::designs_dir(ai.rustnative.as_deref())) else {
        return tracing::warn!("rsf.npc.live: no cfg/ai (set rsf.rustnative or rsf.npc.designs)");
    };
    let data = match data::load(&npcs, &designs, world_zones(world)) {
        Ok(d) => data::NpcData { npc_zones: npc_zones(world).into(), ..d },
        Err(e) => return tracing::warn!("rsf.npc.live: {e}"),
    };
    let zones = data.zones.iter().enumerate().map(|(i, z)| z.picker(i)).collect();
    world.insert_resource(NpcAi { data, nav: None, ind: Vec::new(), used: Default::default(), zones });
}

/// Startup after the save: the navmesh and the zones' sleep for what [`load`] read.
pub fn init(world: &mut World) {
    let Some(mut npc) = world.remove_resource::<NpcAi>() else { return };
    let ai = world.resource::<crate::config::ServerConfig>().ai.clone();
    let nav = match (ai.rustnative.clone(), ai.navmesh.clone()) {
        (Some(lib), Some(mesh)) => crate::npc::navbuild::shared::open(world, &lib, &mesh).map_err(|e| tracing::warn!("rsf.navmesh: {e}")).ok(),
        _ => None,
    };
    npc.ind = crate::npc::navbuild::start(world, nav.as_ref(), &ai);
    let data = &npc.data;
    tracing::info!("npc ai: {} brain prefabs, {} zones, {} npc zones, navmesh {}", data.classes.len(), data.zones.len(), data.npc_zones.len(), nav.is_some());
    npc.nav = nav.map(Excl::new);
    world.insert_resource(sleep::ZoneSleep::new(&npc.data.zones));
    world.insert_resource(npc);
    crate::npc::navbuild::runtime::restored(world);
}

fn uid(world: &World, e: Entity) -> Option<u64> {
    world.get::<Networkable>(e).map(|n| n.id.0)
}

/// port: BaseAIBrain.InitializeAI
/// For every NPC of a covered prefab no replay puppets: senses, home, design, default state
/// (before `PathFinder` is set), then `StartMovementTick`.
#[crate::probe::hit]
fn attach(world: &mut World, ai: &mut NpcAi) {
    let fresh: Vec<Entity> = world.query_filtered::<Entity, (With<super::Npc>, Without<NpcBrain>)>().iter(world).collect();
    for e in fresh {
        let (Some(id), Some(n)) = (uid(world, e), world.get::<Networkable>(e)) else { continue };
        let Some(class) = ai.data.classes.get(&n.prefab_id).cloned() else { continue };
        if crate::animal::puppet::release(world, id) {
            tracing::info!("rsf.npc.live: {id}'s pins dropped");
        }
        if world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead) {
            continue;
        }
        let Some(tf) = world.get::<Transform>(e).cloned() else { continue };
        let home = [tf.position.x, tf.position.y, tf.position.z];
        let q = crate::math::unity::euler(rsf_physics::v3(tf.rotation.x, tf.rotation.y, tf.rotation.z));
        let (bound, mut agent) = agent::spawn(&mut ai.nav, &mut ai.ind, &class.prefab, home, [q.x, q.y, q.z, q.w]);
        overrides::agent_type(world, e, &mut agent);
        if world.entity_mut(e).take::<agent::EnableSynced>().is_none() { agent::sync_spawn_pose(world, e, agent.as_ref()) }
        let now = crate::determinism::start::time(world);
        let delay = overrides::tick_start_delay(world, e, class.prefab.movement_tick_start_delay);
        let body = Body {
            senses: Senses { p: overrides::senses(world, e, class.prefab.senses), ..Default::default() },
            navigator: class.prefab.navigator.clone(),
            agent,
            bound,
            agent_on: false,
            path: None,
            fire: arms::fire_of(world, e),
            trigger_held: false,
            next_move: world.get_resource::<crate::entity::invoke_handler::InvokeHandler>().is_none().then_some(now + delay),
            facing: Facing::None,
            last_move_tick: crate::sim::real_time(world, now),
            info_zone: None,
            next_zone_search: 0.0,
            thrower: Default::default(),
            throwing: None,
            eyes: aim::Eyes::of(world, e),
            spawner: spawner_nav::of(world, e),
            class: class.clone(),
        };
        let core = Core { owner: id, design: class.design.clone(), think_rate: 0.25, can_be_blinded: class.prefab.can_be_blinded, heal_below_health_fraction: class.prefab.heal_below, heal_chance: class.prefab.heal_chance, disabled: overrides::disabled(world, e), ..Default::default() };
        let kind = if class.prefab.ty == "ScarecrowNPC" { Kind::Scarecrow(Brain { core, bodies: Scarecrow::default() }) } else { Kind::Scientist(Brain { core, bodies: Scientist::default() }) };
        let mut brain = NpcBrain { kind, body: Some(Excl::new(body)) };
        with_host(world, e, ai, &mut brain, |kind, h| {
            match kind {
                Kind::Scientist(b) => load_design(b, h),
                Kind::Scarecrow(b) => load_design(b, h),
            }
            sleep::register(kind, h);
        });
        world.entity_mut(e).insert(brain);
        crate::entity::invoke_handler::invoke_randomized(world, e, TICK_MOVEMENT, delay, 0.1, 0.010_000_001);
    }
}

pub const TICK_MOVEMENT: &str = "BaseAIBrain.TickMovement";

/// port: BaseAIBrain.LoadAIDesign
/// (`Events.Memory.Position.Set(position, 4)` first, as InitializeAI.)
#[crate::probe::hit]
fn load_design<B: Bodies>(b: &mut Brain<B>, h: &mut dyn Npc) {
    let home = h.position(b.core.owner);
    let rt = h.realtime();
    b.core.memory.position.set(home, 4, rt);
    let design = std::mem::take(&mut b.core.design);
    b.load_design(design, h);
    b.core.path_finder = true;
}

/// Runs `f` with the brain's host over `world` (the body taken out of the component for it).
fn with_host<R>(world: &mut World, e: Entity, ai: &mut NpcAi, brain: &mut NpcBrain, f: impl FnOnce(&mut Kind, &mut Live) -> R) -> Option<R> {
    let mut body = brain.body.take()?.into_inner();
    let id = uid(world, e)?;
    body::follow_parent(world, e);
    // the navigator reads these live (BaseNavigator.SetDestination / Think)
    body.navigator.cv.move_ = crate::npc::ai_move(world);
    body.navigator.cv.navthink = crate::conn::convars::flag(world, "ai.navthink", true);
    let NpcAi { data, nav, ind, used, zones } = ai;
    let before = dump::state_key(&brain.kind);
    let navs = crate::npc::navbuild::indnav::Navs::new(nav, ind);
    let owner = crate::determinism::census_pairs::owner_id(world, e, id);
    let r = crate::rand::shared::with_owner(world, owner, |w| f(&mut brain.kind, &mut Live { w, e, uid: id, nav: navs.mesh(body.bound), navs, b: &mut body, data, used, zones }));
    brain.body = Some(Excl::new(body));
    dump::trace_switch(world, e, id, before, &brain.kind);
    Some(r)
}

/// The frame's brains: attach new NPCs, think the due ones, step the agents.
pub fn frame(world: &mut World) {
    let Some(mut ai) = world.remove_resource::<NpcAi>() else { return };
    attach(world, &mut ai);
    sleep::frame(world, &mut ai);
    let human_tick = think::human_queue_frame(world);
    // AIThinkManager's queue order: ascending net id every frame (capture npcw2)
    let mut brains: Vec<(u64, Entity)> =
        world.query_filtered::<(Entity, &crate::entity::Networkable), With<NpcBrain>>().iter(world).map(|(e, n)| (n.id.0, e)).collect();
    brains.sort_unstable_by_key(|b| b.0);
    // Unity moves NavMeshAgents (PreUpdate.AIUpdate) before ServerMgr.Update's think queue
    each_alive(world, &mut ai, &brains, |_, h| h.agent_frame());
    each_alive(world, &mut ai, &brains, |kind, h| {
        let t = h.now();
        match kind {
            Kind::Scientist(b) if human_tick && b.should_server_think(t) => b.do_think(h),
            Kind::Scarecrow(b) if human_tick && b.should_server_think(t) => b.do_think(h),
            _ => {}
        }
        arms::trigger_repeat(h);
        throw::due(h);
        if let Some(due) = h.b.next_move.filter(|&d| t >= d) {
            h.b.next_move = Some(due + 0.1);
            h.do_movement_tick();
        }
    });
    world.insert_resource(ai);
}

fn each_alive(world: &mut World, ai: &mut NpcAi, brains: &[(u64, Entity)], mut f: impl FnMut(&mut Kind, &mut Live)) {
    for &(_, e) in brains {
        if world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead) {
            continue;
        }
        let Some(mut brain) = world.entity_mut(e).take::<NpcBrain>() else { continue };
        with_host(world, e, ai, &mut brain, &mut f);
        world.entity_mut(e).insert(brain);
    }
}

/// Brains for NPCs the frame's invokes spawned (spawn groups' SpawnInitial): vanilla's
/// InitializeAI runs the same frame, after the spawns.
pub fn attach_spawned(world: &mut World) {
    let Some(mut ai) = world.remove_resource::<NpcAi>() else { return };
    attach(world, &mut ai);
    world.insert_resource(ai);
}

/// `BaseAIBrain.TickMovement` (its invoke): `DoMovementTick` → `Navigator.Think`.
pub fn tick_movement(world: &mut World, e: Entity) {
    with_brain(world, e, |h| h.do_movement_tick());
}

/// `HumanNPC.Hurt`'s tail: `Brain.Senses.Memory.SetKnown(initiator, this, null)` (not itself).
pub fn on_hurt(world: &mut World, e: Entity, initiator: Option<Entity>) {
    let Some(by) = initiator.filter(|&a| a != e).and_then(|a| uid(world, a)) else { return };
    with_brain(world, e, |h| {
        let mut s = std::mem::take(&mut h.b.senses);
        s.set_known_with(by, h, false);
        h.b.senses = s;
    });
}

fn with_brain(world: &mut World, e: Entity, f: impl FnOnce(&mut Live)) {
    let Some(mut ai) = world.remove_resource::<NpcAi>() else { return };
    if let Some(mut brain) = world.entity_mut(e).take::<NpcBrain>() {
        with_host(world, e, &mut ai, &mut brain, |_, h| f(h));
        world.entity_mut(e).insert(brain);
    }
    world.insert_resource(ai);
}
