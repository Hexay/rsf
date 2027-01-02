//! One scientist's tick. The host owns the world and `Ai` for the tick (moved out and back, so the
//! stored `Fsm<Host>` needs no borrow), the brain's parts and its bound navmesh; it answers the
//! guards (`fsm::Host`), the patrol bodies (patrol_env.rs) and the fight's (target.rs).

use bevy_ecs::prelude::*;
use rsf_ai::agent::Agent;
use rsf_ai::fsm::navready::AgentType;
use rsf_ai::fsm::{self, Status};
use rsf_ai::math::V3;
use rsf_ai::scientist::flank::Flank;
use rsf_ai::scientist::grenade::{self, Grenade};
use rsf_ai::scientist::peek::Peek;
use rsf_ai::scientist::rush::Rush;
use rsf_ai::scientist::{patrol, stay};
use rsf_ai::scientist::target::{self, Payload};
use rsf_ai::scientist::{Kind, Leaf};
use rsf_nav::NavMesh;

use super::Parts;
use crate::animal::brain::Ai;
use crate::entity::groups::switch_group;
use crate::entity::network::{send_network_group_change, send_network_update_position};
use crate::entity::regroup::grid_group;
use crate::entity::{Networkable, Transform, colliders};
use crate::npc::brain::NpcAi;

pub struct Host {
    pub(super) w: World,
    pub(super) ai: Ai,
    pub(super) e: Entity,
    pub(super) parts: Parts,
    pub(super) nav: Option<NavMesh>,
    /// The Gen1 brains' zones and point claims, out of the world for the tick.
    pub(super) npc: NpcAi,
    pub(super) now: f64,
    /// The senses' clock (`clocks::vanilla::time`).
    pub(super) sense_now: f64,
}

impl Host {
    pub(super) fn new(world: &mut World, ai: &mut Ai, e: Entity, parts: Parts, nav: Option<NavMesh>, npc: NpcAi, sense_now: f64) -> Self {
        // lockstep's Time.time, as the Gen1 brains
        let now = f64::from(crate::determinism::start::time(world));
        Self { w: std::mem::take(world), ai: std::mem::take(ai), e, parts, nav, npc, now, sense_now }
    }

    /// The world and `Ai` back, the agent's pose on the body; the parts, the navmesh, the zones.
    pub(super) fn finish(mut self, world: &mut World, ai: &mut Ai) -> (Parts, Option<NavMesh>, NpcAi) {
        *world = std::mem::take(&mut self.w);
        *ai = std::mem::take(&mut self.ai);
        if let Some(a) = &self.parts.agent {
            place(world, self.e, a.position, a.rotation);
        }
        (self.parts, self.nav, self.npc)
    }

    pub(super) fn agent(&mut self) -> Option<(&mut Agent, &NavMesh)> {
        Some((self.parts.agent.as_mut()?, self.nav.as_ref()?))
    }

    pub(super) fn pose(&self) -> V3 {
        let p = self.w.get::<Transform>(self.e).map(|t| t.position).unwrap_or_default();
        [p.x, p.y, p.z]
    }

    /// State body `f` lent the part `of` picks.
    fn lent<T: Default, R>(&mut self, of: fn(&mut Parts) -> &mut T, f: impl FnOnce(&mut T, &mut Self) -> R) -> R {
        let mut t = std::mem::take(of(&mut self.parts));
        let r = f(&mut t, self);
        *of(&mut self.parts) = t;
        r
    }

    // TODO(exact): Dead. (ScriptedNade: vanilla's graph has no way into it.)
    // `Failure` is their own no-spot-found result, whose transitions lead back to DogFight
    fn not_ported(&self, k: Kind) -> Status {
        tracing::trace!(target: "rsf_server::npc", "sci2 {:?}: state {k:?} not ported", self.e);
        Status::FAILURE
    }
}

/// The agent moved the body: transform, colliders, grid group, `SendNetworkUpdate_Position`.
pub(super) fn place(world: &mut World, e: Entity, p: V3, q: [f32; 4]) {
    let pos = crate::math::Vec3::new(p[0], p[1], p[2]);
    let r = crate::math::unity::euler_angles(rsf_physics::quat(q[0], q[1], q[2], q[3]));
    let rot = crate::math::Vec3::new(r.x, r.y, r.z);
    let Some(mut tf) = world.get_mut::<Transform>(e) else { return };
    if tf.position == pos && tf.rotation == rot {
        return;
    }
    tf.position = pos;
    tf.rotation = rot;
    // attachToParent's: Unity keeps the local pose (a parented entity keeps its parent's group)
    if crate::children::parenting::set_world_pose(world, e, rsf_physics::v3(p[0], p[1], p[2]), rsf_physics::quat(q[0], q[1], q[2], q[3])).is_some() {
        colliders::move_colliders(world, e);
        return send_network_update_position(world, e);
    }
    colliders::move_colliders(world, e);
    let group = grid_group(world, e);
    let was = world.get::<Networkable>(e).and_then(|n| n.group);
    if was != Some(group) && switch_group(world, e, group) && was.is_some() {
        send_network_group_change(world, e);
    }
    send_network_update_position(world, e);
}

impl fsm::Host for Host {
    type State = Kind;
    type Leaf = Leaf;
    type Payload = Payload;

    fn now(&self) -> f64 {
        self.now
    }

    fn value(&mut self, site: &'static str) -> f32 {
        crate::rand::value(&mut self.w, site.strip_prefix("Rust.Ai.Gen2.").unwrap_or(site))
    }

    fn should_refresh_fast(&mut self) -> bool {
        use rsf_ai::vision::SightWorld;
        self.with_senses(|s, senses, w, _| {
            let player = senses.target.and_then(|t| w.facts(t)).is_some_and(|f| f.non_npc_player());
            senses.should_refresh_fast(s.has_player, player)
        })
    }

    fn enter(&mut self, _: &str, s: &mut Kind, payload: &Payload) -> Status {
        match *s {
            Kind::Nothing => Status::NONE,
            Kind::PatrolIdle => patrol::idle_enter(self),
            Kind::Patrol => self.lent(|p| &mut p.patrol, |p, h| p.enter(h)),
            Kind::DogFight => self.lent(|p| &mut p.dog_fight, |p, h| p.enter(h)),
            Kind::Surprised => self.lent(|p| &mut p.surprised, |p, h| p.enter(h)),
            Kind::GoHide => self.lent(|p| &mut p.hide, |p, h| p.enter(h, payload)),
            Kind::StayInCover => stay::enter(self),
            Kind::PopOut => self.lent(|p| &mut p.peek, |p, h| p.enter(h)),
            Kind::Rush => self.lent(|p| &mut p.rush, |p, h| p.enter(h, payload)),
            Kind::Search { predict, .. } => self.lent(|p| &mut p.search, |p, h| p.enter(h, predict)),
            Kind::Flank => self.lent(|p| &mut p.flank, |p, h| p.enter(h)),
            Kind::ThrowGrenade => self.lent(|p| &mut p.grenade, |p, h| p.enter(h, payload)),
            k => self.not_ported(k),
        }
    }

    fn update(&mut self, _: &str, s: &mut Kind, dt: f32) -> Status {
        match *s {
            Kind::Nothing | Kind::PatrolIdle | Kind::StayInCover => Status::NONE,
            Kind::PopOut => Peek::update(self),
            Kind::Patrol => self.lent(|p| &mut p.patrol, |p, h| p.update(h)),
            Kind::DogFight => self.lent(|p| &mut p.dog_fight, |p, h| p.update(h)),
            Kind::Surprised => self.lent(|p| &mut p.surprised, |p, h| p.update(h, dt)),
            Kind::GoHide => self.lent(|p| &mut p.hide, |p, h| p.update(h, dt)),
            Kind::Rush => self.lent(|p| &mut p.rush, |p, h| p.update(h)),
            Kind::Search { predict, looping } => self.lent(|p| &mut p.search, |p, h| p.update(h, predict, looping)),
            Kind::Flank => self.lent(|p| &mut p.flank, |p, h| p.update(h)),
            Kind::ThrowGrenade => self.parts.grenade.update(dt),
            k => self.not_ported(k),
        }
    }

    fn exit(&mut self, _: &str, s: &mut Kind) {
        match *s {
            Kind::PatrolIdle => patrol::idle_exit(self),
            Kind::Patrol => self.lent(|p| &mut p.patrol, |p, h| p.exit(h)),
            Kind::DogFight => self.lent(|p| &mut p.dog_fight, |p, h| p.exit(h)),
            Kind::Surprised => self.lent(|p| &mut p.surprised, |p, h| p.exit(h)),
            Kind::GoHide => self.lent(|p| &mut p.hide, |p, h| p.exit(h)),
            Kind::StayInCover => stay::exit(self),
            Kind::PopOut => Peek::exit(self),
            Kind::Rush => Rush::exit(self),
            Kind::Flank => Flank::exit(self),
            Kind::ThrowGrenade => Grenade::exit(self),
            Kind::Search { .. } => self.lent(|p| &mut p.search, |p, h| p.exit(h)),
            _ => {}
        }
    }

    fn eval(&mut self, leaf: &mut Leaf, payload: &mut Payload) -> bool {
        if *leaf == Leaf::HeardNoise {
            return self.heard_noise(payload);
        }
        if *leaf == Leaf::CanThrowGrenade {
            return grenade::can_throw(self, payload);
        }
        if *leaf == Leaf::IsMuzzleClear {
            return super::gun::is_muzzle_clear(&mut self.w, &mut self.ai, self.e, &mut self.parts, self.sense_now);
        }
        if *leaf == Leaf::IsNavmeshReady {
            let position = self.parts.agent.as_ref().map_or_else(|| self.pose(), |a| a.position);
            let ai_move = crate::npc::ai_move(&self.w);
            let (agent, nav) = (self.parts.agent.as_mut(), self.nav.as_ref());
            return crate::animal::brain::BoundAgent { agent_type: AgentType::Humanoid, position, agent, nav, ai_move }.evaluate();
        }
        target::eval(self, leaf).unwrap_or(false)
    }

    fn leaf_enter(&mut self, leaf: &mut Leaf) {
        target::leaf_enter(self, leaf);
    }

    fn leaf_taken(&mut self, leaf: &mut Leaf) {
        target::leaf_taken(self, leaf);
    }

    fn leaf_class(leaf: &Leaf) -> &'static str {
        leaf.class()
    }

    fn entered(&mut self, name: &str) {
        let target = self.parts.senses.target;
        tracing::debug!(target: "rsf_server::npc", "sci2 state {}: {name} target {target:?}", self.w.get::<Networkable>(self.e).map_or(0, |n| n.id.0));
    }
}
