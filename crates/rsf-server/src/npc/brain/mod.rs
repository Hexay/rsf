//! Live Gen1 NPC brains (`crates/rsf-npc`: ScientistBrain, ScarecrowBrain) behind `+rsf.npc.live 1`;
//! off by default, so replays keep puppeting NPCs (`rsf.pins` `npcs`). Every scenario/spawn-group
//! NPC whose prefab truth `npcs.json` covers gets a brain at its first frame (`InitializeAI`),
//! thinks each frame its rate allows (`AIThinkManager` with no budget), and moves through its
//! `BaseNavigator` over rsf-ai's agent on rsf-nav. See docs/server/NPCS.md § Live brains.

mod agent;
mod aim;
mod arms;
pub mod data;
pub mod dump;
pub mod dwelling;
pub mod events_api;
mod host;
mod nav;
pub mod overrides;
mod points;
mod sense;
mod shoot;
mod strike;
mod think;
mod throw;
mod zones;

pub use strike::{STRIKE, strike};
pub use think::{SERVER_THINK, load_balanced, server_think};

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_ai::agent::Agent;
use rsf_ai::math::V3;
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
pub(crate) use host::Live;

#[derive(Resource)]
pub struct NpcAi {
    pub data: NpcData,
    pub nav: Option<Excl<NavMesh>>,
    pub used: std::collections::HashMap<u64, (u64, f32)>,
    /// Each zone's picker state (`data::Zone::picker`), indexed as `data.zones`.
    pub zones: Vec<rsf_npc::zone::Zone>,
}

/// The brain's class (`HumanNPC.Brain` = ScientistBrain, `ScarecrowNPC.Brain` = ScarecrowBrain).
pub(crate) enum Kind {
    Scientist(Brain<Scientist>),
    Scarecrow(Brain<Scarecrow>),
}

/// `BaseNavigator`'s facing override.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) enum Facing {
    #[default]
    None,
    Entity(u64),
    Direction(V3),
}

/// The NPC's engine half the host answers from: senses, navigator, agent, fire timeline.
pub(crate) struct Body {
    pub class: Arc<NpcClass>,
    pub senses: Senses,
    pub navigator: Navigator,
    pub agent: Option<Agent>,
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
    pub braking: bool,
    /// `BaseAIBrain.lastMovementTickTime` (realtime).
    pub last_move_tick: f32,
    /// `HumanNPC.cachedInfoZone` / `nextZoneSearchTime`.
    pub info_zone: Option<usize>,
    pub next_zone_search: f32,
    pub thrower: rsf_npc::thrown::Thrower,
    /// `DoThrow`'s coroutine: (thrown weapon, target, due).
    pub throwing: Option<(u64, u64, f32)>,
    /// `modelState.aiming`.
    pub aiming: bool,
}

#[derive(Component)]
pub struct NpcBrain {
    kind: Kind,
    body: Option<Excl<Body>>,
}

/// Startup with `rsf.npc.live`: npcs.json (`rsf.npcs`, else the truth dir's), the designs beside
/// `rsf.rustnative`'s install, the navmesh.
pub fn init(world: &mut World) {
    let cfg = world.resource::<crate::config::ServerConfig>();
    if !cfg.ai.npc_live {
        return;
    }
    let npcs = cfg.ai.npcs.clone().unwrap_or_else(|| cfg.truth.join("npcs.json"));
    let ai = cfg.ai.clone();
    let Some(designs) = ai.npc_designs.clone().or_else(|| data::designs_dir(ai.rustnative.as_deref())) else {
        return tracing::warn!("rsf.npc.live: no cfg/ai (set rsf.rustnative or rsf.npc.designs)");
    };
    let data = match data::load(&npcs, &designs) {
        Ok(d) => d,
        Err(e) => return tracing::warn!("rsf.npc.live: {e}"),
    };
    let nav = match (ai.rustnative, ai.navmesh) {
        (Some(lib), Some(mesh)) => NavMesh::load(&lib, &mesh, 1).map_err(|e| tracing::warn!("rsf.navmesh: {e}")).ok(),
        _ => None,
    };
    tracing::info!("npc ai: {} brain prefabs, {} zones, navmesh {}", data.classes.len(), data.zones.len(), nav.is_some());
    let zones = data.zones.iter().enumerate().map(|(i, z)| z.picker(i)).collect();
    world.insert_resource(NpcAi { data, nav: nav.map(Excl::new), used: Default::default(), zones });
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
        let agent = match (&mut ai.nav, class.prefab.agent.clone()) {
            (Some(nav), Some(p)) => Some(Agent::new(nav.get_mut(), p, home, [q.x, q.y, q.z, q.w])),
            _ => None,
        };
        // the agent component's OnEnable (TrySyncWorldPosWithNavPos) runs at instantiation
        if let Some(a) = agent.as_ref().filter(|a| a.p.update_position)
            && let Some(mut t) = world.get_mut::<Transform>(e)
        {
            t.position = crate::math::Vec3::new(a.position[0], a.position[1], a.position[2]);
            crate::entity::colliders::move_colliders(world, e);
        }
        let now = crate::determinism::start::time(world);
        let delay = overrides::tick_start_delay(world, e, class.prefab.movement_tick_start_delay);
        let body = Body {
            senses: Senses { p: class.prefab.senses, ..Default::default() },
            navigator: class.prefab.navigator.clone(),
            agent,
            agent_on: false,
            path: None,
            fire: arms::fire_of(world, e),
            trigger_held: false,
            next_move: world.get_resource::<crate::entity::invoke_handler::InvokeHandler>().is_none().then_some(now + delay),
            facing: Facing::None,
            braking: false,
            last_move_tick: crate::sim::real_time(world, now),
            info_zone: None,
            next_zone_search: 0.0,
            thrower: Default::default(),
            throwing: None,
            aiming: false,
            class: class.clone(),
        };
        let core = Core { owner: id, design: class.design.clone(), think_rate: 0.25, can_be_blinded: class.prefab.can_be_blinded, heal_below_health_fraction: class.prefab.heal_below, heal_chance: class.prefab.heal_chance, ..Default::default() };
        let kind = if class.prefab.ty == "ScarecrowNPC" { Kind::Scarecrow(Brain { core, bodies: Scarecrow::default() }) } else { Kind::Scientist(Brain { core, bodies: Scientist::default() }) };
        let mut brain = NpcBrain { kind, body: Some(Excl::new(body)) };
        with_host(world, e, ai, &mut brain, |kind, h| match kind {
            Kind::Scientist(b) => load_design(b, h),
            Kind::Scarecrow(b) => load_design(b, h),
        });
        world.entity_mut(e).insert((brain, crate::entity::attack::LockstepAttackClock));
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
    let NpcAi { data, nav, used, zones } = ai;
    let before = dump::state_key(&brain.kind);
    let mut h = Live { w: world, e, uid: id, b: &mut body, nav: nav.as_mut().map(|n| n.get_mut() as &NavMesh), data, used, zones };
    let r = f(&mut brain.kind, &mut h);
    brain.body = Some(Excl::new(body));
    dump::trace_switch(world, e, id, before, &brain.kind);
    Some(r)
}

/// The frame's brains: attach new NPCs, think the due ones, step the agents.
pub fn frame(world: &mut World) {
    let Some(mut ai) = world.remove_resource::<NpcAi>() else { return };
    attach(world, &mut ai);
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
    let Some(mut ai) = world.remove_resource::<NpcAi>() else { return };
    if let Some(mut brain) = world.entity_mut(e).take::<NpcBrain>() {
        with_host(world, e, &mut ai, &mut brain, |_, h| h.do_movement_tick());
        world.entity_mut(e).insert(brain);
    }
    world.insert_resource(ai);
}

/// `HumanNPC.Hurt`'s tail: `Brain.Senses.Memory.SetKnown(initiator, this, null)` (not itself).
pub fn on_hurt(world: &mut World, e: Entity, initiator: Option<Entity>) {
    let Some(by) = initiator.filter(|&a| a != e).and_then(|a| uid(world, a)) else { return };
    let Some(mut ai) = world.remove_resource::<NpcAi>() else { return };
    if let Some(mut brain) = world.entity_mut(e).take::<NpcBrain>() {
        with_host(world, e, &mut ai, &mut brain, |_, h| {
            let mut s = std::mem::take(&mut h.b.senses);
            s.set_known_with(by, h, false);
            h.b.senses = s;
        });
        world.entity_mut(e).insert(brain);
    }
    world.insert_resource(ai);
}

/// The brain's current state and container (dumps, traces).
pub fn state_of(world: &World, e: Entity) -> Option<(i32, i32)> {
    world.get::<NpcBrain>(e).map(|b| dump::state_key(&b.kind))
}
