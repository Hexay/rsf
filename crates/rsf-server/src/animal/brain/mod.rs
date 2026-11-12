//! Live Gen2 animals on ours' decision layer (rsf-ai): the BasicAnimalFsm graph, its state bodies
//! and the navmesh agent, for every animal whose class `+rsf.ai`'s prefab data covers and that no
//! replay puppets. Off by default: replays pin animals (`rsf.pins` `animals`). Per frame, as
//! vanilla: FSM tick, agent tick, then the montage clock. See docs/server/AI.md § Server.

mod convars;
mod env;
mod host;

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_ai::agent::Agent;
use rsf_ai::animal::basic::{self, BasicHandles};
use rsf_ai::animal::bodies::Bodies;
use rsf_ai::fsm::Fsm;
use rsf_ai::montage::Montage;
use rsf_ai::prefab::Prefab;
use rsf_ai::rng::UnityRandom;
use rsf_ai::senses::Senses;
use rsf_nav::NavMesh;

pub use convars::AiConvars;
use host::Host;

/// Owned data reachable only through `&mut` (the navmesh and corridors are `Send`, not `Sync`).
pub struct Excl<T>(T);

// SAFETY: no `&self` access to the inner value exists, so sharing `&Excl` shares nothing.
unsafe impl<T: Send> Sync for Excl<T> {}

impl<T> Excl<T> {
    pub fn get_mut(&mut self) -> &mut T {
        &mut self.0
    }

    pub fn into_inner(self) -> T {
        self.0
    }
}

use crate::entity::{Networkable, Transform};
use crate::truth::Prefabs;

/// The brains' shared world: prefab data by class, the default navmesh, `UnityEngine.Random`.
#[derive(Resource)]
pub struct Ai {
    pub prefabs: HashMap<String, Arc<Prefab>>,
    pub nav: Option<Excl<NavMesh>>,
    /// TODO: route through `rand` sites (draw logs, lockstep) instead of one stream.
    pub rng: UnityRandom,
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
    pub clips: Vec<Clip>,
    /// `RootMotionPlayer.currentPlayState`.
    pub current: Option<usize>,
}

#[derive(Component)]
pub struct Brain {
    fsm: Fsm<Host>,
    #[allow(dead_code)]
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
    let seed = world.get_resource::<crate::world::WorldInfo>().map_or(0, |w| w.seed);
    tracing::info!("ai: {} animal classes, navmesh {}", prefabs.len(), nav.is_some());
    world.insert_resource(Ai { prefabs, nav: nav.map(Excl), rng: UnityRandom { s: [seed, 0x6c07_8965, 0x5d58_8b65, 0x2c7b_5c6b] } });
}

/// The class prefab data of animal `e`, if it should get a brain.
fn prefab_of(world: &World, ai: &Ai, e: Entity) -> Option<Arc<Prefab>> {
    let n = world.get::<Networkable>(e)?;
    if crate::animal::puppet::is_puppet(world, n.id.0) || world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead) {
        return None;
    }
    let p = world.resource::<Prefabs>().get(n.prefab_id)?;
    ai.prefabs.iter().find(|(c, _)| p.is(c)).map(|(_, f)| f.clone())
}

/// `BasicAnimalFsm.InitShared` for every new animal of a known class.
fn attach(world: &mut World, ai: &mut Ai) {
    let fresh: Vec<Entity> = world.query_filtered::<Entity, (With<Networkable>, Without<Brain>)>().iter(world).collect();
    for e in fresh {
        if !crate::animal::is(world, e) {
            continue;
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
        let parts = Parts { prefab, bodies: Bodies::default(), agent, senses: Senses::default(), clips: Vec::new(), current: None };
        world.entity_mut(e).insert(Brain { fsm, handles, parts: Some(Excl(parts)) });
    }
}

/// The frame's brains: attach new animals, then tick each (`host::tick`).
pub fn frame(world: &mut World) {
    let Some(mut ai) = world.remove_resource::<Ai>() else { return };
    attach(world, &mut ai);
    let mut layers = world.remove_resource::<crate::world::layers::TerrainLayers>();
    let brains: Vec<Entity> = world.query_filtered::<Entity, With<Brain>>().iter(world).collect();
    for e in brains {
        host::tick(world, e, &mut ai, &mut layers);
    }
    if let Some(l) = layers {
        world.insert_resource(l);
    }
    world.insert_resource(ai);
}
