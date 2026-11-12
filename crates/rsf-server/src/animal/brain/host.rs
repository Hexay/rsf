//! One brain's tick. Its host owns, for the tick, the brain's parts, the shared navmesh, layers
//! and Random (taken out of the world, so the stored `Fsm<Host>` needs no borrow), answers the
//! guards (`fsm::Host`) and the bodies' leaves (env.rs), and queues the RPCs it sends.

use bevy_ecs::prelude::*;
use rsf_ai::agent::tick::Frame;
use rsf_ai::animal::{Kind, Leaf, basic};
use rsf_ai::fsm::{self, Status};
use rsf_ai::rng::UnityRandom;
use rsf_nav::NavMesh;

use super::{Ai, Brain, Excl, Parts};
use crate::combat::hurt::Combat;
use crate::entity::groups::switch_group;
use crate::entity::network::{send_network_group_change, send_network_update_position};
use crate::entity::regroup::grid_group;
use crate::entity::rpc::rpc_to_group;
use crate::entity::{Networkable, Transform, colliders};
use crate::math::Vec3;
use crate::sim::SimTime;
use crate::truth::{Prefabs, StringPool};
use crate::world::layers::TerrainLayers;

pub struct Host {
    pub(super) parts: Parts,
    pub(super) nav: Option<NavMesh>,
    pub(super) layers: Option<TerrainLayers>,
    pub(super) rng: UnityRandom,
    pub(super) now: f64,
    pub(super) dt: f32,
    pub(super) health: f32,
    /// The owner's pose when it has no agent.
    pub(super) pose: ([f32; 3], [f32; 4]),
    /// RPCs to the owner's group: (name, args).
    pub(super) sends: Vec<(&'static str, Vec<u8>)>,
}

fn health_fraction(world: &World, e: Entity) -> f32 {
    let health = world.get::<Combat>(e).map_or(0.0, |c| c.health);
    let max = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)?.start_health);
    max.filter(|&m| m > 0.0).map_or(1.0, |m| health / m)
}

pub(super) fn tick(world: &mut World, e: Entity, ai: &mut Ai, layers: &mut Option<TerrainLayers>) {
    if world.get::<Combat>(e).is_some_and(|c| c.dead) {
        return;
    }
    let Some(mut brain) = world.entity_mut(e).take::<Brain>() else { return };
    let (Some(parts), Some(tf)) = (brain.parts.take(), world.get::<Transform>(e).cloned()) else { return };
    let t = world.resource::<SimTime>();
    let (now, dt) = (t.now.as_secs_f64(), t.delta);
    let r = tf.rotation;
    let q = crate::math::unity::euler(rsf_physics::v3(r.x, r.y, r.z));
    let mut h = Host {
        parts: parts.into_inner(),
        nav: ai.nav.take().map(Excl::into_inner),
        layers: layers.take(),
        rng: ai.rng,
        now,
        dt,
        health: health_fraction(world, e),
        pose: ([tf.position.x, tf.position.y, tf.position.z], [q.x, q.y, q.z, q.w]),
        sends: Vec::new(),
    };
    if brain.fsm.current.is_none() {
        basic::start(&mut brain.fsm, &mut h);
    }
    brain.fsm.tick(&mut h);
    h.agent_tick();
    h.montage_tick();
    ai.nav = h.nav.take().map(Excl);
    *layers = h.layers.take();
    ai.rng = h.rng;
    let pose = h.parts.agent.as_ref().map(|a| (a.position, a.rotation));
    let sends = std::mem::take(&mut h.sends);
    brain.parts = Some(Excl(h.parts));
    world.entity_mut(e).insert(brain);
    if let Some(p) = pose {
        place(world, e, p);
    }
    for (name, args) in sends {
        let id = world.resource::<StringPool>().get(name);
        rpc_to_group(world, e, id, args);
    }
}

/// The agent moved the owner: transform, colliders, its grid group, `SendNetworkUpdate_Position`.
fn place(world: &mut World, e: Entity, (p, q): ([f32; 3], [f32; 4])) {
    let pos = Vec3::new(p[0], p[1], p[2]);
    let r = crate::math::unity::euler_angles(rsf_physics::quat(q[0], q[1], q[2], q[3]));
    let rot = Vec3::new(r.x, r.y, r.z);
    let Some(mut tf) = world.get_mut::<Transform>(e) else { return };
    if tf.position == pos && tf.rotation == rot {
        return;
    }
    tf.position = pos;
    tf.rotation = rot;
    colliders::move_colliders(world, e);
    let group = grid_group(world, e);
    let was = world.get::<Networkable>(e).and_then(|n| n.group);
    if was != Some(group) && switch_group(world, e, group) && was.is_some() {
        send_network_group_change(world, e);
    }
    send_network_update_position(world, e);
}

impl Host {
    /// `RustNavMeshAgent.Tick` after the FSM's.
    fn agent_tick(&mut self) {
        if let (Some(a), Some(nav)) = (&mut self.parts.agent, &self.nav) {
            a.tick(nav, Frame { dt: self.dt, smooth_dt: self.dt, time: self.now as f32 });
        }
    }

    /// `PlayServerTick`: the current clip's end stops it (unpausing the agent).
    fn montage_tick(&mut self) {
        let Some(i) = self.parts.current else { return };
        let c = &mut self.parts.clips[i];
        c.m.tick(self.dt);
        if !c.m.playing {
            self.parts.current = None;
            self.unpause(i);
        }
    }

    pub(super) fn unpause(&mut self, clip: usize) {
        if self.parts.clips[clip].pauses
            && let (Some(a), Some(nav)) = (&mut self.parts.agent, &self.nav)
        {
            a.unpause(nav);
        }
    }

    /// The guards ours can answer on the server; the sense guards see no target until perception
    /// (`SenseComponent` vision) is ported.
    fn guard(&mut self, leaf: &Leaf) -> bool {
        match *leaf {
            Leaf::IsNavmeshReady => match (&mut self.parts.agent, &self.nav) {
                (Some(a), Some(nav)) => a.is_on_navmesh(nav),
                _ => false,
            },
            Leaf::IsHealthBelow { fraction } => self.health < fraction,
            Leaf::IsInWater { min_depth } => {
                let p = self.parts.agent.as_ref().map_or(self.pose.0, |a| a.position);
                self.depth(p) >= if min_depth > 0.0 { min_depth } else { 0.3 }
            }
            _ => false,
        }
    }
}

impl fsm::Host for Host {
    type State = Kind;
    type Leaf = Leaf;
    type Payload = ();

    fn now(&self) -> f64 {
        self.now
    }

    fn value(&mut self, _site: &'static str) -> f32 {
        self.rng.value()
    }

    fn should_refresh_fast(&mut self) -> bool {
        false
    }

    fn enter(&mut self, name: &str, s: &mut Kind, _p: &()) -> Status {
        self.body(name, *s, ".OnStateEnter", 0.0)
    }

    fn update(&mut self, name: &str, s: &mut Kind, dt: f32) -> Status {
        self.body(name, *s, ".OnStateUpdate", dt)
    }

    fn exit(&mut self, name: &str, s: &mut Kind) {
        self.body(name, *s, ".OnStateExit", 0.0);
    }

    fn eval(&mut self, leaf: &mut Leaf, _p: &mut ()) -> bool {
        self.guard(leaf)
    }

    fn leaf_class(leaf: &Leaf) -> &'static str {
        leaf.class()
    }
}

impl Host {
    fn body(&mut self, name: &str, kind: Kind, method: &str, dt: f32) -> Status {
        let prefab = self.parts.prefab.clone();
        let Some(rec) = prefab.states.get(name) else { return Status::NONE };
        let mut bodies = std::mem::take(&mut self.parts.bodies);
        let s = bodies.run(self, rec, kind, name, method, dt);
        self.parts.bodies = bodies;
        s
    }
}
