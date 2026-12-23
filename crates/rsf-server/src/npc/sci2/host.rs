//! One scientist's tick. The host owns the world for the tick (moved out and back, so the stored
//! `Fsm<Host>` needs no borrow), the brain's parts and its bound navmesh; it answers the guards
//! (`fsm::Host`) and the patrol bodies' leaves (`ScientistEnv`).

use bevy_ecs::prelude::*;
use rsf_ai::agent::tick::Frame;
use rsf_ai::agent::{Agent, NavPath};
use rsf_ai::animal::eqs::EqsEnv;
use rsf_ai::animal::env::Gait;
use rsf_ai::fsm::navready::AgentType;
use rsf_ai::fsm::{self, Status};
use rsf_ai::math::V3;
use rsf_ai::scientist::patrol::{self, Patrol, ScientistEnv};
use rsf_ai::scientist::{Kind, Leaf};
use rsf_nav::NavMesh;

use super::Parts;
use crate::combat::hurt::{Combat, seconds_since_attacked};
use crate::entity::groups::switch_group;
use crate::entity::network::{send_network_group_change, send_network_update_position};
use crate::entity::regroup::grid_group;
use crate::entity::{Networkable, Transform, colliders};

/// `PlayerEyes.EyeOffset` (`SenseComponent.EyePosition` for a ScientistNPC2; TODO: DuckOffset).
const EYE_OFFSET: V3 = [0.0, 1.5, 0.0];
/// `Senses.Trace`'s patrol mask.
const PATROL_MASK: i32 = 1_218_519_041;

pub struct Host {
    w: World,
    e: Entity,
    pub(super) parts: Parts,
    nav: Option<NavMesh>,
    now: f64,
    dt: f32,
}

impl Host {
    pub(super) fn new(world: &mut World, e: Entity, parts: Parts, nav: Option<NavMesh>) -> Self {
        // lockstep's Time.time / deltaTime, as the Gen1 brains
        let (now, dt) = (f64::from(crate::determinism::start::time(world)), world.resource::<crate::sim::SimTime>().delta);
        Self { w: std::mem::take(world), e, parts, nav, now, dt }
    }

    /// The world back, the agent's pose on the body; the parts and the navmesh.
    pub(super) fn finish(mut self, world: &mut World) -> (Parts, Option<NavMesh>) {
        *world = std::mem::take(&mut self.w);
        if let Some(a) = &self.parts.agent {
            place(world, self.e, a.position, a.rotation);
        }
        (self.parts, self.nav)
    }

    /// `RustNavMeshAgent.Tick` after the FSM's. TODO: `TryOpenDoors` after a move.
    pub(super) fn agent_tick(&mut self) {
        if let (Some(a), Some(nav)) = (&mut self.parts.agent, &self.nav) {
            a.tick(nav, Frame { dt: self.dt, smooth_dt: self.dt, time: self.now as f32 });
        }
    }

    fn agent(&mut self) -> Option<(&mut Agent, &NavMesh)> {
        Some((self.parts.agent.as_mut()?, self.nav.as_ref()?))
    }

    fn pose(&self) -> V3 {
        let p = self.w.get::<Transform>(self.e).map(|t| t.position).unwrap_or_default();
        [p.x, p.y, p.z]
    }

    fn body(&mut self, kind: Kind, f: impl FnOnce(&mut Patrol, &mut Self) -> Status) -> Status {
        match kind {
            Kind::Patrol | Kind::PatrolIdle => {
                let mut p = std::mem::take(&mut self.parts.patrol);
                let s = f(&mut p, self);
                self.parts.patrol = p;
                s
            }
            Kind::Nothing => Status::NONE,
            k => {
                tracing::debug!(target: "rsf_server::npc", "sci2 {:?}: state {k:?} not ported", self.e);
                Status::NONE
            }
        }
    }
}

/// The agent moved the body: transform, colliders, grid group, `SendNetworkUpdate_Position`.
fn place(world: &mut World, e: Entity, p: V3, q: [f32; 4]) {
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
    type Payload = ();

    fn now(&self) -> f64 {
        self.now
    }

    fn value(&mut self, site: &'static str) -> f32 {
        crate::rand::value(&mut self.w, site.strip_prefix("Rust.Ai.Gen2.").unwrap_or(site))
    }

    /// TODO: senses (`ShouldRefreshFast` reads players in the vicinity); none on the rigs.
    fn should_refresh_fast(&mut self) -> bool {
        false
    }

    fn enter(&mut self, _: &str, s: &mut Kind, _: &()) -> Status {
        let k = *s;
        self.body(k, |p, h| if k == Kind::Patrol { p.enter(h) } else { patrol::idle_enter(h) })
    }

    fn update(&mut self, _: &str, s: &mut Kind, _: f32) -> Status {
        let k = *s;
        self.body(k, |p, h| if k == Kind::Patrol { p.update(h) } else { Status::NONE })
    }

    fn exit(&mut self, _: &str, s: &mut Kind) {
        let k = *s;
        self.body(k, |p, h| {
            if k == Kind::Patrol {
                p.exit(h);
            } else {
                patrol::idle_exit(h);
            }
            Status::NONE
        });
    }

    /// Target guards stay false: senses are not wired (TODO), so `HasTarget` is false and
    /// every target branch short-circuits on it.
    fn eval(&mut self, leaf: &mut Leaf, _: &mut ()) -> bool {
        match leaf {
            Leaf::IsNavmeshReady => {
                let position = self.parts.agent.as_ref().map_or_else(|| self.pose(), |a| a.position);
                let ai_move = crate::npc::ai_move(&self.w);
                let (agent, nav) = (self.parts.agent.as_mut(), self.nav.as_ref());
                crate::animal::brain::BoundAgent { agent_type: AgentType::Humanoid, position, agent, nav, ai_move }.evaluate()
            }
            _ => false,
        }
    }

    fn leaf_class(leaf: &Leaf) -> &'static str {
        leaf.class()
    }
}

impl EqsEnv for Host {
    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        crate::rand::range(&mut self.w, site, min, max)
    }

    fn donut_points(&mut self, center: V3, max_radius: f32, min_radius: f32, angle: f32, count: i32) -> Option<Vec<V3>> {
        let (a, nav) = (self.parts.agent.as_ref()?, self.nav.as_ref()?);
        a.donut(nav, center, max_radius, min_radius, angle, count)
    }

    fn shuffled(&mut self, points: Vec<V3>) -> Option<Vec<V3>> {
        // vanilla shuffles by Environment.TickCount (wall clock): any order is one of its
        Some(points)
    }
}

impl ScientistEnv for Host {
    fn draw_value(&mut self, site: &'static str) -> f32 {
        crate::rand::value(&mut self.w, site)
    }
    fn nav_position(&mut self) -> V3 {
        self.parts.agent.as_ref().map_or_else(|| self.pose(), Agent::next_position)
    }
    fn sample_position(&mut self, p: V3, max_distance: f32) -> Option<V3> {
        let (a, nav) = self.agent()?;
        a.sample(nav, p, max_distance)
    }
    /// port: Rust.Ai.Gen2.RustNavMeshAgent.IsInWater(Vector3)
    /// `WaterLevel.GetWaterDepth(waves: false, volumes: false) >= 0.3`; parented never.
    #[crate::probe::hit]
    fn in_water(&mut self, p: V3) -> bool {
        if crate::children::parent_of(&self.w, self.e).is_some() {
            return false;
        }
        let Some(l) = self.w.get_resource::<crate::world::layers::TerrainLayers>() else { return false };
        l.water_level(p[0], p[2]) - p[1] >= 0.3
    }
    fn has_path(&mut self) -> bool {
        self.parts.agent.as_ref().is_some_and(|a| a.following)
    }
    fn reset_path(&mut self) {
        if let Some(a) = &mut self.parts.agent {
            a.reset_path();
        }
    }
    fn gait_speed(&mut self, gait: Gait) -> f32 {
        self.parts.agent.as_ref().map_or(0.0, |a| a.p.speeds[gait.clamp(0, 5) as usize])
    }
    fn forward(&mut self) -> V3 {
        let q = self.parts.agent.as_ref().map_or([0.0, 0.0, 0.0, 1.0], |a| a.rotation);
        rsf_ai::math::rotate(q, [0.0, 0.0, 1.0])
    }
    /// port: Rust.Ai.Gen2.State_Patrol.Reset
    /// Senses and blackboard are not wired (nothing to clear); full health when hurt and not
    /// attacked for 120 s.
    #[crate::probe::hit]
    fn patrol_reset(&mut self) {
        let Some(health) = self.w.get::<Combat>(self.e).map(|c| c.health) else { return };
        let max = self.w.get::<Networkable>(self.e).and_then(|n| self.w.resource::<crate::truth::Prefabs>().get(n.prefab_id)?.start_health);
        if let Some(max) = max.filter(|&m| m > 0.0 && health / m < 1.0)
            && seconds_since_attacked(&self.w, self.e) > 120.0
        {
            crate::combat::health_port::set_health_and_send(&mut self.w, self.e, max);
        }
    }
    fn set_relaxed(&mut self, relaxed: bool) {
        self.parts.relaxed = relaxed;
    }
    fn override_direction(&mut self) -> Option<V3> {
        self.parts.agent.as_ref().and_then(|a| a.override_dir)
    }
    fn set_override_direction(&mut self, d: Option<V3>) {
        if let Some(a) = &mut self.parts.agent {
            a.override_dir = d;
        }
    }
    fn remaining_distance(&mut self) -> f32 {
        self.parts.agent.as_ref().map_or(0.0, Agent::remaining_distance)
    }
    /// TODO: `NpcZone`s (no truth dump yet); none = every point inside.
    fn in_zone(&mut self, _: V3) -> bool {
        true
    }
    fn calculate_path(&mut self, dst: V3) -> Option<NavPath> {
        let (a, nav) = self.agent()?;
        a.calculate_path(nav, dst)
    }
    fn set_path(&mut self, path: NavPath) {
        let t = self.now as f32;
        if let Some((a, nav)) = self.agent() {
            a.set_path(nav, path, t);
        }
    }
    fn set_agent_speed(&mut self, v: f32) {
        if let Some(a) = &mut self.parts.agent {
            a.desired = v;
        }
    }
    fn last_valid_path(&mut self) -> Vec<V3> {
        self.parts.agent.as_ref().map_or_else(Vec::new, |a| a.last_valid_path.clone())
    }
    fn nav_to_world(&mut self, p: V3) -> V3 {
        rsf_ai::agent::space::to_world(self.parts.agent.as_ref().and_then(|a| a.space.as_ref()), p)
    }
    fn nav_to_world_dir(&mut self, d: V3) -> V3 {
        rsf_ai::agent::space::dir_to_world(self.parts.agent.as_ref().and_then(|a| a.space.as_ref()), d)
    }
    /// port: Rust.Ai.Gen2.SenseComponent.Trace
    /// `GamePhysics.Trace(Ray(origin + EyeOffset, dir), 0, |dir|, mask)`: the hit's normal.
    #[crate::probe::hit]
    fn eye_trace(&mut self, origin: V3, dir: V3) -> Option<V3> {
        let ph = self.w.get_resource::<crate::physics::Physics>()?;
        let o = rsf_physics::v3(origin[0] + EYE_OFFSET[0], origin[1] + EYE_OFFSET[1], origin[2] + EYE_OFFSET[2]);
        let d = rsf_physics::v3(dir[0], dir[1], dir[2]);
        let len = crate::math::unity::magnitude(d);
        if len <= 0.0 {
            return None;
        }
        let h = ph.game().trace(o, crate::math::unity::normalized_v(d), 0.0, len, PATROL_MASK, None)?;
        Some([h.normal.x, h.normal.y, h.normal.z])
    }
    fn death_effect(&mut self) {}
}
