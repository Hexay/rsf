//! Live Gen2 animals on ours' decision layer (rsf-ai): the BasicAnimalFsm graph, its state bodies
//! and the navmesh agent, for every animal whose class `+rsf.ai`'s prefab data covers and that no
//! replay puppets. Off by default: replays pin animals (`rsf.pins` `animals`). Per frame, as
//! vanilla: FSM tick, agent tick, then the montage clock. See docs/server/AI.md § Server.

mod bite;
mod convars;
mod death;
mod env;
mod host;
mod hurt;
mod npc_target;
mod restore;
mod sight;
mod trace;

pub use death::on_died;
pub use hurt::on_hurt;

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_ai::agent::Agent;
use rsf_ai::animal::basic::{self, BasicHandles};
use rsf_ai::animal::bodies::Bodies;
use rsf_ai::fsm::Fsm;
use rsf_ai::montage::Montage;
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
use crate::truth::Prefabs;

/// The brains' shared world: prefab data by class, the default navmesh. Their `Random` draws go
/// through `rand` sites (host.rs).
#[derive(Resource)]
pub struct Ai {
    pub prefabs: HashMap<String, Arc<Prefab>>,
    pub nav: Option<Excl<NavMesh>>,
}

/// A montage ours' player started: its clock and whether it paused the agent.
#[derive(Debug, Clone)]
pub(crate) struct Clip {
    pub m: Montage,
    pub pauses: bool,
}

/// What a brain keeps between ticks (its host's state).
pub(crate) struct Parts {
    pub prefab: Arc<Prefab>,
    pub bodies: Bodies,
    pub agent: Option<Agent>,
    pub senses: Senses,
    pub sight: Sight,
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
}

#[derive(Component)]
pub struct Brain {
    fsm: Fsm<Host>,
    handles: BasicHandles,
    parts: Option<Excl<Parts>>,
}

/// Startup: `rsf.ai`'s prefab data and `rsf.navmesh` + `rsf.rustnative`'s navmesh.
pub fn init(world: &mut World) {
    let cfg = world.resource::<crate::config::ServerConfig>().ai.clone();
    let Some(path) = cfg.prefabs else { return };
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => return tracing::warn!("rsf.ai {}: {e}", path.display()),
    };
    let prefabs: HashMap<String, Arc<Prefab>> = rsf_ai::prefab::load(&text).into_iter().map(|(c, p)| (c, Arc::new(p))).collect();
    let nav = match (cfg.rustnative, cfg.navmesh) {
        (Some(lib), Some(mesh)) => NavMesh::load(&lib, &mesh, 1).map_err(|e| tracing::warn!("rsf.navmesh: {e}")).ok(),
        _ => None,
    };
    tracing::info!("ai: {} animal classes, navmesh {}", prefabs.len(), nav.is_some());
    world.insert_resource(Ai { prefabs, nav: nav.map(Excl) });
    trace::install(world);
    restore::install(world);
}

/// Whether `+rsf.ai`'s prefab data covers animal `e`'s class.
pub fn covers(world: &World, e: Entity) -> bool {
    let (Some(ai), Some(n)) = (world.get_resource::<Ai>(), world.get::<Networkable>(e)) else { return false };
    world.resource::<Prefabs>().get(n.prefab_id).is_some_and(|p| ai.prefabs.keys().any(|c| p.is(c)))
}

/// The class prefab data of animal `e`, if it should get a brain.
fn prefab_of(world: &World, ai: &Ai, e: Entity) -> Option<Arc<Prefab>> {
    let n = world.get::<Networkable>(e)?;
    if crate::animal::puppet::is_puppet(world, n.id.0) || world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead) {
        return None;
    }
    class_of(world, ai, e)
}

/// The prefab data of animal `e`'s class, if `+rsf.ai` covers it.
fn class_of(world: &World, ai: &Ai, e: Entity) -> Option<Arc<Prefab>> {
    let p = world.resource::<Prefabs>().get(world.get::<Networkable>(e)?.prefab_id)?;
    ai.prefabs.iter().find(|(c, _)| p.is(c)).map(|(_, f)| f.clone())
}

/// `BasicAnimalFsm.InitShared` for every new animal of a known class.
fn attach(world: &mut World, ai: &mut Ai) {
    let fresh: Vec<Entity> = world.query_filtered::<Entity, (With<Networkable>, Without<Brain>)>().iter(world).collect();
    for e in fresh {
        if !crate::animal::is(world, e) {
            continue;
        }
        if world.resource::<crate::config::ServerConfig>().ai.live
            && let Some(uid) = world.get::<Networkable>(e).map(|n| n.id.0)
            && class_of(world, ai, e).is_some()
            && crate::animal::puppet::release(world, uid)
        {
            tracing::info!("rsf.ai.live: {uid} spawned in the window, its pins dropped");
        }
        let Some(prefab) = prefab_of(world, ai, e) else { continue };
        let Some(tf) = world.get::<Transform>(e).cloned() else { continue };
        let r = tf.rotation;
        let pose = (tf.position, crate::math::unity::euler(rsf_physics::v3(r.x, r.y, r.z)));
        let agent = match (&mut ai.nav, prefab.agent.clone()) {
            (Some(nav), Some(p)) => Some(Agent::new(nav.get_mut(), p, [pose.0.x, pose.0.y, pose.0.z], [pose.1.x, pose.1.y, pose.1.z, pose.1.w])),
            _ => None,
        };
        let (fsm, handles) = basic::build::<Host>(&prefab.basic);
        let sight = Sight { params: prefab.sight.clone(), ..Sight::default() };
        let parts = Parts { senses: prefab.senses.clone(), prefab, bodies: Bodies::default(), agent, sight, bite_at: None, death_hit: None, corpse: None, ragdoll_at: None, clips: Vec::new(), current: None };
        world.entity_mut(e).insert(Brain { fsm, handles, parts: Some(Excl(parts)) });
    }
}

/// The frame's brains: attach new animals, then tick each (`host::tick`).
pub fn frame(world: &mut World) {
    let Some(mut ai) = world.remove_resource::<Ai>() else { return };
    attach(world, &mut ai);
    let mut layers = world.remove_resource::<crate::world::layers::TerrainLayers>();
    let brains: Vec<Entity> = world.query_filtered::<Entity, With<Brain>>().iter(world).collect();
    let grids = sight::Grids::of(world);
    for e in brains {
        // draws keyed per animal, as RandTap tags vanilla's Gen2 calls
        let uid = world.get::<Networkable>(e).map(|n| n.id.0);
        let now = world.resource::<crate::sim::SimTime>().now.as_secs_f64();
        let rec = match uid.map_or(restore::Due::Run, |u| restore::take(world, u, now)) {
            restore::Due::Wait => {
                trace::record(world, e);
                continue;
            }
            restore::Due::Enter(r) => Some(*r),
            restore::Due::Run => None,
        };
        crate::rand::with_scope(world, uid, |w| host::tick(w, e, &mut ai, &grids, &mut layers, rec));
        trace::record(world, e);
    }
    trace::flush(world);
    if let Some(l) = layers {
        world.insert_resource(l);
    }
    world.insert_resource(ai);
}
