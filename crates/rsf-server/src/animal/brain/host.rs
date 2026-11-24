//! One brain's tick. Its host owns, for the tick, the brain's parts, the shared navmesh, layers
//! and Random (taken out of the world, so the stored `Fsm<Host>` needs no borrow), answers the
//! guards (`fsm::Host`) and the bodies' leaves (env.rs), and queues the RPCs it sends.

use bevy_ecs::prelude::*;
use rsf_ai::agent::tick::Frame;
use rsf_ai::animal::{Kind, Leaf, basic, critter};
use rsf_ai::fsm::{self, Status, guards};
use rsf_ai::math;
use rsf_ai::senses::Facts;
use rsf_nav::NavMesh;

use super::{Ai, Brain, Excl, Graph, Parts};
use crate::combat::hurt::Combat;
use super::place::place;
use crate::entity::rpc::rpc_to_group;
use crate::entity::{Networkable, Transform};
use crate::rand::lend::{Lent, give_back_detached, lend_detached};
use crate::sim::SimTime;
use crate::truth::{Prefabs, StringPool};
use crate::world::layers::TerrainLayers;

pub struct Host {
    pub(super) parts: Parts,
    pub(super) nav: Option<NavMesh>,
    pub(super) layers: Option<TerrainLayers>,
    /// The world's draw resources for the tick (vanilla's `Random` sites).
    pub(super) rand: Lent,
    /// Every draw from this generator instead (vanilla's global stream, `restore::enter`).
    pub(super) forced: Option<crate::rand::UnityRandom>,
    pub(super) now: f64,
    pub(super) dt: f32,
    pub(super) health: f32,
    /// The owner's pose when it has no agent.
    pub(super) pose: ([f32; 3], [f32; 4]),
    /// The senses' target as the tick found it (its facts).
    pub(super) target: Option<Facts>,
    /// A bite with no delay (`ScheduleDamage` → `DoDamage` at once).
    pub(super) bite_now: bool,
    /// `StartRagdoll` with no delay.
    pub(super) ragdoll_now: bool,
    /// RPCs to the owner's group: (name, args).
    pub(super) sends: Vec<(&'static str, Vec<u8>)>,
    /// Networked flag changes (`SetFlag` with `SendNetworkUpdate`), in order.
    pub(super) flags: Vec<(i32, bool)>,
    /// A critter's `HasCloseConnections` when its check is due this tick (`critter::close_connections`).
    pub(super) close_connections: Option<bool>,
    /// `lastAttackedTime` (0 when never: vanilla's guard reads `> 0`).
    pub(super) last_attacked: f32,
}

/// The rand site of a namespaced `Rust.Ai.Gen2.Type.Method` (rand sites are `Type.Method`).
pub(super) fn site_name(s: &str) -> &str {
    s.strip_prefix("Rust.Ai.Gen2.").unwrap_or(s)
}

/// `BaseCombatEntity.lastAttackedTime` on vanilla's clock (0 = never attacked).
pub(super) fn last_attacked_of(world: &World, e: Entity) -> f32 {
    world.get::<crate::combat::hurt::LastAttacked>(e).map_or(0.0, |a| crate::clocks::vanilla::at(world, f64::from(a.0)) as f32)
}

/// The brain's `ServerPosition` and rotation: its agent's, else the transform's.
pub(super) fn pose_of(parts: &Parts, tf: &Transform) -> (math::V3, [f32; 4]) {
    let r = tf.rotation;
    let q = crate::math::unity::euler(rsf_physics::v3(r.x, r.y, r.z));
    parts.agent.as_ref().map_or(([tf.position.x, tf.position.y, tf.position.z], [q.x, q.y, q.z, q.w]), |a| (a.position, a.rotation))
}

fn health_fraction(world: &World, e: Entity) -> f32 {
    let health = world.get::<Combat>(e).map_or(0.0, |c| c.health);
    let max = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)?.start_health);
    max.filter(|&m| m > 0.0).map_or(1.0, |m| health / m)
}

/// `queued`: the senses + FSM tick run this frame (`super::queue`).
pub(super) fn tick(world: &mut World, e: Entity, ai: &mut Ai, grids: &super::sight::Grids, layers: &mut Option<TerrainLayers>, restore: Option<super::restore::Entry>, queued: bool) {
    // TODO(exact): the predator graphs' tick (predator.rs); only the bench gives them brains
    if world.get::<Brain>(e).is_some_and(|b| matches!(b.fsm, Graph::Predator(_))) {
        return;
    }
    let Some(mut brain) = world.entity_mut(e).take::<Brain>() else { return };
    let (Some(parts), Some(tf)) = (brain.parts.take(), world.get::<Transform>(e).cloned()) else { return };
    let (now, dt) = (crate::clocks::vanilla::time(world), world.resource::<SimTime>().delta);
    let mut parts = parts.into_inner();
    let pose = pose_of(&parts, &tf);
    if parts.ragdoll_at.is_some_and(|t| now >= t) {
        parts.ragdoll_at = None;
        brain.parts = Some(Excl(parts));
        world.entity_mut(e).insert(brain);
        return super::death::start_ragdoll(world, e);
    }
    if world.get::<Combat>(e).is_some_and(|c| c.dead) && brain.fsm.current() == Some(brain.handles.dead) {
        brain.parts = Some(Excl(parts));
        world.entity_mut(e).insert(brain);
        return;
    }
    if queued { super::sight::perceive(world, e, ai, grids, &mut parts, pose, now); }
    let target = super::sight::target_facts(world, e, ai, &parts.senses);
    let is_critter = parts.critter.is_some();
    let mut h = Host {
        parts,
        nav: ai.nav.take().map(Excl::into_inner),
        layers: layers.take(),
        rand: lend_detached(world),
        forced: None,
        now,
        dt,
        health: health_fraction(world, e),
        pose,
        target,
        bite_now: false,
        ragdoll_now: false,
        sends: Vec::new(),
        flags: Vec::new(),
        close_connections: None,
        last_attacked: last_attacked_of(world, e),
    };
    let Graph::Animal(fsm) = &mut brain.fsm else { unreachable!("a predator returns above") };
    if fsm.current.is_none() {
        match h.parts.critter.is_some() {
            true => critter::start(fsm, &mut h),
            false => basic::start(fsm, &mut h),
        }
    }
    if let Some(rec) = &restore {
        super::restore::enter(fsm, &mut h, rec);
    }
    let mut net = None;
    if queued {
        if is_critter { h.close_connections = super::critter::close_connections(world, fsm, h.pose.0, now as f32); }
        fsm.tick(&mut h);
        let at = h.parts.agent.as_ref().map_or(h.pose, |a| (a.position, a.rotation));
        net = super::networking::inputs(world, e, ai, &mut h.parts, at, now);
    }
    h.agent_tick();
    h.montage_tick();
    if let Some(p) = h.asleep_pose([tf.position.x, tf.position.y, tf.position.z])
        && let Some(a) = &mut h.parts.agent
    {
        a.position = p;
    }
    ai.nav = h.nav.take().map(Excl);
    *layers = h.layers.take();
    give_back_detached(world, h.rand);
    let pose = h.parts.agent.as_ref().map_or(h.pose, |a| (a.position, a.rotation));
    let moved = h.parts.agent.is_some();
    let sends = std::mem::take(&mut h.sends);
    let flags = std::mem::take(&mut h.flags);
    let bite =h.bite_now.then(|| h.target.as_ref().map(|f| f.id)).flatten().map(|t| (t, super::bite::params(&h.parts.prefab)));
    let ragdoll = h.ragdoll_now;
    brain.parts = Some(Excl(h.parts));
    world.entity_mut(e).insert(brain);
    if moved {
        place(world, e, pose);
    }
    for (flag, on) in flags {
        super::critter::set_networked_flag(world, e, flag, on);
    }
    for (name, args) in sends {
        let id = world.resource::<StringPool>().get(name);
        rpc_to_group(world, e, id, args);
    }
    if let Some((t, b)) = bite {
        super::bite::do_damage(world, e, t, &b, pose);
    }
    if ragdoll {
        super::death::start_ragdoll(world, e);
    }
    // TODO(exact): vanilla's agent moves after the whole FSM queue, so this send precedes `place`
    if let Some(i) = net {
        crate::npc::networking::tick(world, e, &i);
    }
}

impl Host {
    /// `RustNavMeshAgent.Tick` after the FSM's.
    pub(super) fn agent_tick(&mut self) {
        if let (Some(a), Some(nav)) = (&mut self.parts.agent, &self.nav) {
            a.tick(nav, Frame { dt: self.dt, smooth_dt: self.dt, time: self.now as f32 });
        }
    }

    /// `PlayServerTick`: the current clip's end stops it (unpausing the agent).
    pub(super) fn montage_tick(&mut self) {
        let Some(i) = self.parts.current else { return };
        let c = &mut self.parts.clips[i];
        c.m.tick(self.dt);
        if !c.m.playing {
            self.parts.current = None;
            self.unpause(i);
        }
    }

    pub(super) fn unpause(&mut self, clip: usize) {
        if self.parts.clips[clip].pauses {
            self.release_pause();
        }
    }

    /// port: Rust.Ai.Gen2.SenseComponent.FindTarget
    /// An untargetable target is cleared and forgotten.
    #[crate::probe::hit]
    pub(super) fn find_target(&mut self) -> Option<Facts> {
        let s = &mut self.parts.senses;
        if s.can_target(self.target.as_ref(), self.now) {
            return self.target.clone();
        }
        if let Some(t) = s.target {
            self.parts.sight.memory.remove(t);
        }
        s.clear_target();
        self.target = None;
        None
    }

    /// port: Rust.Ai.Gen2.Trans_TargetInRange.EvaluateInternal
    /// (`TimeToPredict` and `MaxHeightDifference` are 0 in BasicAnimalFsm.)
    #[crate::probe::hit]
    fn target_in_range(&mut self, range: f32, offset: [f32; 3]) -> bool {
        let Some(t) = self.find_target() else { return false };
        let (pos, rot) = self.parts.agent.as_ref().map_or(self.pose, |a| (a.position, a.rotation));
        let from = if offset != [0.0; 3] { math::add(pos, math::rotate(rot, offset)) } else { pos };
        math::distance(t.position, from) <= range
    }

    pub(super) fn guard(&mut self, leaf: &mut Leaf) -> bool {
        if let Some(r) = self.critter_guard(leaf) {
            return r;
        }
        match *leaf {
            Leaf::IsNavmeshReady => self.navmesh_ready(),
            Leaf::IsHealthBelow { fraction } => guards::is_health_below_percentage(self, fraction),
            Leaf::IsInWater { min_depth } => guards::is_in_water(self, min_depth),
            Leaf::HasTarget => guards::has_target(self),
            Leaf::IsAfraidOfTarget => guards::is_afraid_of_target(self),
            Leaf::TargetIsInSafeZone => guards::target_is_in_safe_zone(self),
            Leaf::IsTargetInWater => guards::is_target_in_water(self),
            Leaf::TargetInRange { range, offset } => self.target_in_range(range, offset),
            Leaf::HasStraightPathToTarget => guards::has_straight_path_to_target(self, false),
            Leaf::CanReachTarget => guards::can_reach_target(self),
            // critter_guard's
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

    fn value(&mut self, site: &'static str) -> f32 {
        match &mut self.forced {
            Some(g) => g.value(),
            None => crate::rand::value(&mut self.rand.0, site_name(site)),
        }
    }

    fn should_refresh_fast(&mut self) -> bool {
        let player = self.target.as_ref().is_some_and(Facts::non_npc_player);
        self.parts.senses.should_refresh_fast(self.parts.sight.has_player, player)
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
        if let Some(s) = self.critter_body(kind, method, prefab.states.get(name)) {
            return s;
        }
        let Some(rec) = prefab.states.get(name) else {
            // no captured State_Dead (its clips): the corpse at once, as without a clip
            if kind == Kind::Dead && method.ends_with(".OnStateEnter") {
                self.ragdoll_now = true;
            }
            return Status::NONE;
        };
        let mut bodies = std::mem::take(&mut self.parts.bodies);
        let s = bodies.run(self, rec, kind, name, method, dt);
        self.parts.bodies = bodies;
        s
    }
}
