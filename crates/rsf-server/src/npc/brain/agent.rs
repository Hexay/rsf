//! The navigator's agent (`AgentHost` over rsf-ai's `RustNavMeshAgent` port on rsf-nav), the
//! per-frame agent tick and the navigator's movement tick (`BaseNavigator.Think` → UpdateMovement
//! → `NPCPlayerNavigator.UpdatePositionAndRotation`), which moves the body.

use rsf_ai::agent::tick::Frame;
use rsf_ai::math::{V3, add, distance};
use rsf_nav::NavMesh;
use rsf_npc::navigator::{AgentHost, NavType};

use super::Live;
use crate::animal::brain::Excl;
use crate::entity::bounds::StoredRotation;
use crate::npc::navbuild::indnav::{IndMesh, Navs};
use crate::entity::groups::switch_group;
use crate::entity::network::{send_network_group_change, send_network_update_position};
use crate::entity::regroup::grid_group;
use crate::entity::{Transform, colliders};
use crate::math::Vec3;

/// `ServerRotation = eyes.rotation`: the transform keeps the stored quaternion (roll included).
pub(super) fn set_server_rotation(world: &mut bevy_ecs::world::World, e: bevy_ecs::entity::Entity, q: rsf_physics::Quat) {
    let s = StoredRotation::new(q);
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.rotation = s.euler;
    }
    world.entity_mut(e).insert(s);
}

/// An NPC's agent at spawn, bound where it stands (`BindNavmeshAt`): the bound mesh and the agent.
pub(super) fn spawn(nav: &mut Option<Excl<NavMesh>>, ind: &mut [IndMesh], prefab: &rsf_npc::prefab::NpcPrefab, home: V3, q: rsf_ai::agent::burst::Quat) -> (Option<usize>, Option<rsf_ai::agent::Agent>) {
    let navs = Navs::new(nav, ind);
    let bound = navs.bind_at(home);
    (bound, navs.mesh(bound).and_then(|n| new_agent(n, navs.space(bound), prefab, home, q)))
}

/// port: BaseNavigator.Init
/// Its agent writes on a new `RustNavMeshAgent`: `acceleration = Acceleration` (with
/// `letUnityMoveAgentIfPossible` the setter writes deceleration too), `angularSpeed = TurnSpeed`.
#[crate::probe::hit]
pub(super) fn new_agent(nav: &rsf_nav::NavMesh, space: Option<rsf_ai::agent::space::NavSpace>, prefab: &rsf_npc::prefab::NpcPrefab, home: V3, q: rsf_ai::agent::burst::Quat) -> Option<rsf_ai::agent::Agent> {
    let mut a = rsf_ai::agent::Agent::new_in(nav, prefab.agent.clone()?, home, q, space);
    a.set_acceleration(prefab.acceleration);
    a.p.angular_speed = prefab.turn_speed;
    a.defer_rebind = true;
    Some(a)
}

/// The body already synced at instantiation ([`on_enable`]): `attach` keeps it.
#[derive(bevy_ecs::component::Component)]
pub(super) struct EnableSynced;

/// port: RustNavMeshAgent.OnEnable
/// A group spawn's agent at `CreateEntity`, on the navmesh as it stands then (the start list
/// spawns before the boot rebuilds land): the body synced there.
#[crate::probe::hit]
pub fn on_enable(world: &mut bevy_ecs::world::World, e: bevy_ecs::entity::Entity) {
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(mut ai) = world.remove_resource::<super::NpcAi>() else { return };
    if let (Some(class), Some(tf)) = (ai.data.classes.get(&prefab).cloned(), world.get::<Transform>(e).cloned()) {
        let q = crate::math::unity::euler(rsf_physics::v3(tf.rotation.x, tf.rotation.y, tf.rotation.z));
        let (_, mut agent) = spawn(&mut ai.nav, &mut ai.ind, &class.prefab, [tf.position.x, tf.position.y, tf.position.z], [q.x, q.y, q.z, q.w]);
        super::overrides::agent_type(world, e, &mut agent);
        sync_spawn_pose(world, e, agent.as_ref());
        let (id, now) = (world.get::<crate::entity::Networkable>(e).map(|n| n.id.0), world.get::<Transform>(e).map(|t| t.position));
        let poly = agent.as_ref().map_or(0, |a| a.current_poly());
        tracing::debug!(target: "rsf_server::npc::attach", "npc enable {id:?} from {:?} to {now:?} poly {poly}", tf.position);
        // no navmesh under it yet (a ghost ship's): attach syncs once it has one
        if poly != 0 {
            world.entity_mut(e).insert(EnableSynced);
        }
    }
    world.insert_resource(ai);
}

/// The agent component's `OnEnable` at instantiation: `TrySyncWorldPosWithNavPos` moves the body
/// onto its sampled navmesh point plus `baseOffset`.
pub(crate) fn sync_spawn_pose(world: &mut bevy_ecs::world::World, e: bevy_ecs::entity::Entity, agent: Option<&rsf_ai::agent::Agent>) {
    let Some(a) = agent.filter(|a| a.p.update_position) else { return };
    let Some(mut t) = world.get_mut::<Transform>(e) else { return };
    t.position = Vec3::new(a.position[0], a.position[1], a.position[2]);
    colliders::move_colliders(world, e);
}

impl Live<'_> {
    /// `RustNavMeshAgent.TickEnabledComponents`' step for this agent.
    pub fn agent_frame(&mut self) {
        let dt = self.w.resource::<crate::sim::SimTime>().delta;
        let time = self.now();
        let fr = Frame { dt, smooth_dt: dt, time };
        if let (true, Some(a), Some(nav)) = (self.b.agent_on, &mut self.b.agent, self.nav) {
            a.tick(nav, fr);
        }
        if self.b.agent.as_ref().is_some_and(|a| a.rebind_pending) {
            self.rebind();
            let (nav, space) = (self.nav, self.navs.space(self.b.bound));
            if let Some(a) = &mut self.b.agent {
                a.resume_tick(nav, space, fr);
                let synced = (a.p.update_position && a.current_poly() != 0 && !a.paused).then_some(a.position);
                if synced.is_some_and(|p| self.move_body(p)) {
                    colliders::move_colliders(self.w, self.e);
                }
            }
        }
        if let (true, Some(a)) = (self.b.agent_on, &self.b.agent) {
            let f = self.w.resource::<crate::sim::SimTime>().frame;
            tracing::trace!(target: "rsf_server::npc", "npc agent f{f} {} following {} speed {} desired {} next {:?} corners {:?}", self.uid, a.following, a.speed, a.desired, a.next, a.corners());
        }
    }

    /// port: BaseNavigator.UpdateMovement
    /// Via `BaseAIBrain.DoMovementTick` (its delta is realtime; only the stuck timer reads it,
    /// unported with `TriggerStuckEvent` off). `UpdateSpeed`: `_desiredSpeed = Speed · fraction`.
    /// Any alive, unwounded NPC (`NPCPlayerNavigator.CanUpdateMovement`) sets the agent's speed and
    /// re-aims each tick (`UpdatePositionAndRotation` → the facing override), a stopped one too;
    /// only a NavMesh move with its agent on moves the body.
    #[crate::probe::hit]
    pub fn do_movement_tick(&mut self) {
        self.b.last_move_tick = self.rt();
        tracing::trace!(target: "rsf_server::npc", "npc tick f{} {} body {:?}", self.w.resource::<crate::sim::SimTime>().frame, self.uid, self.me());
        if self.health_of(self.e).2 || crate::combat::wounded::is_wounded(self.w, self.e) {
            return;
        }
        let speed = self.b.class.prefab.speed * self.b.navigator.current_speed_fraction;
        if let Some(a) = &mut self.b.agent {
            a.desired = speed;
        }
        let mut moved = None;
        if self.b.navigator.current == NavType::NavMesh && self.b.agent_on {
            let me = self.me();
            let Some(a) = &mut self.b.agent else { return };
            // `HasPath` off (the agent's own ResetPath at its end): moveToPosition is the body's
            let pos = if a.following { add(a.next, [0.0, a.p.base_offset, 0.0]) } else { me };
            let (vel, dest) = (a.velocity, a.destination());
            if distance(me, dest) <= self.b.navigator.stopping_distance {
                let mut n = std::mem::take(&mut self.b.navigator);
                n.stop(self);
                self.b.navigator = n;
            }
            moved = Some((pos, vel));
        }
        // the facing override aims from the moved body's eyes; the velocity aim only while still on
        // the NavMesh (the arrival tick's Stop leaves the last aim)
        let moved_body = moved.is_some_and(|m| self.move_body(m.0));
        let vel = moved.filter(|_| self.b.navigator.current == NavType::NavMesh).map(|m| m.1);
        let aim = self.facing_aim(vel).and_then(|d| self.set_aim_direction(d));
        let turned = aim.is_some_and(|q| self.turn(q));
        if moved_body || turned {
            self.sync_body();
        }
    }

    /// `ServerPosition` / `ServerRotation` (= `eyes.rotation`, full pitch), then `sync_body`.
    fn place(&mut self, p: V3, aim: Option<rsf_physics::Quat>) {
        let moved = self.move_body(p);
        if aim.is_some_and(|q| self.turn(q)) || moved {
            self.sync_body();
        }
    }

    /// `TryBindNavmesh`'s `BindNavmeshAt(AgentTransform.position)`, before the agent re-anchors on
    /// the mesh it picks; also the agent's deferred anchor-loss rebind (rsf-ai agent/bind.rs).
    fn rebind(&mut self) {
        if self.b.agent.is_some() {
            self.b.bound = self.navs.bind_at(self.me());
            self.nav = self.navs.mesh(self.b.bound);
        }
    }

    /// The transform's position only; whether it changed.
    fn move_body(&mut self, p: V3) -> bool {
        let pos = Vec3::new(p[0], p[1], p[2]);
        let Some(mut tf) = self.w.get_mut::<Transform>(self.e) else { return false };
        let changed = tf.position != pos;
        tf.position = pos;
        // attachToParent's: Unity keeps the local pose (`children::parenting::set_world_pose`)
        let rot = crate::entity::bounds::transform_rotation(self.w, self.e);
        crate::children::parenting::set_world_pose(self.w, self.e, rsf_physics::v3(p[0], p[1], p[2]), rot);
        changed
    }

    /// `ServerRotation = eyes.rotation`; whether the transform's rotation changed.
    fn turn(&mut self, q: rsf_physics::Quat) -> bool {
        let was = self.w.get::<Transform>(self.e).map(|t| t.rotation);
        set_server_rotation(self.w, self.e, q);
        was != self.w.get::<Transform>(self.e).map(|t| t.rotation)
    }

    /// Colliders, grid group, `SendNetworkUpdate_Position` after the body moved or turned.
    fn sync_body(&mut self) {
        let (w, e) = (&mut *self.w, self.e);
        colliders::move_colliders(w, e);
        if w.get::<crate::weapons::world_object::Parented>(e).is_some() {
            return send_network_update_position(w, e);
        }
        let group = grid_group(w, e);
        let was = w.get::<crate::entity::Networkable>(e).and_then(|n| n.group);
        if was != Some(group) && switch_group(w, e, group) && was.is_some() {
            send_network_group_change(w, e);
            crate::npc::follow(w, e);
        }
        send_network_update_position(w, e);
    }
}

impl AgentHost for Live<'_> {
    fn time(&self) -> f32 {
        self.now()
    }
    fn position(&mut self) -> V3 {
        self.me()
    }
    fn set_position(&mut self, p: V3) {
        self.place(p, None);
    }
    fn is_on_navmesh(&mut self) -> bool {
        // an unanchored agent's isOnNavMesh runs TryBindNavmesh
        if self.b.agent.as_ref().is_some_and(|a| a.current_poly() == 0) {
            self.rebind();
        }
        match (&mut self.b.agent, self.nav) {
            (Some(a), Some(nav)) => a.is_on_navmesh(nav),
            _ => false,
        }
    }
    fn agent_enabled(&mut self) -> bool {
        self.b.agent_on
    }
    /// OnDisable: `ResetPath`; OnEnable: rebind at the body (`TryBindNavmesh`, maybe onto another
    /// navmesh) and `TrySyncWorldPosWithNavPos`.
    fn set_agent_enabled(&mut self, flag: bool) {
        let was = std::mem::replace(&mut self.b.agent_on, flag);
        let me = self.me();
        if flag && !was {
            self.rebind();
        }
        let space = self.navs.space(self.b.bound);
        let Some(a) = &mut self.b.agent else { return };
        if !flag {
            a.reset_path();
        } else if !was && let Some(nav) = self.nav {
            a.enable(nav, me, space);
            if a.p.update_position {
                let p = a.position;
                if self.move_body(p) {
                    colliders::move_colliders(self.w, self.e);
                }
            }
        }
    }
    fn set_agent_stopped(&mut self, flag: bool) {
        if let Some(a) = &mut self.b.agent {
            a.set_stopped(flag);
        }
    }
    fn try_enable_internal_unity_agent(&mut self) {}
    fn is_active_and_enabled(&mut self) -> bool {
        !self.health_of(self.e).2
    }
    fn sample_position(&mut self, pos: V3, max_distance: f32) -> Option<V3> {
        let (a, nav) = (self.b.agent.as_mut()?, self.nav?);
        a.sample(nav, pos, max_distance)
    }
    fn warp(&mut self, pos: V3) {
        if let (Some(a), Some(nav)) = (&mut self.b.agent, self.nav) {
            a.warp(nav, pos);
        }
        self.place(pos, None);
    }
    fn calculate_path(&mut self, _from: V3, to: V3, _npc_doors: bool) -> Option<i32> {
        let (a, nav) = (self.b.agent.as_mut()?, self.nav?);
        let p = a.calculate_path(nav, to)?;
        let status = if p.complete { 0 } else { 1 };
        self.b.path = Some(p);
        Some(status)
    }
    fn set_path(&mut self) -> bool {
        let time = self.now();
        match (self.b.path.take(), &mut self.b.agent, self.nav) {
            (Some(p), Some(a), Some(nav)) => a.set_path(nav, p, time),
            _ => false,
        }
    }
    fn agent_set_destination(&mut self, pos: V3) -> bool {
        let time = self.now();
        match (&mut self.b.agent, self.nav) {
            (Some(a), Some(nav)) => a.set_destination(nav, pos, time),
            _ => false,
        }
    }
    fn npc_doors_will_open(&mut self) -> bool {
        true
    }
    fn set_avoidance_priority(&mut self, _p: i32) {}
    fn range_int(&mut self, min: i32, max: i32) -> i32 {
        crate::rand::range_int(self.w, "BaseNavigator.SetDestination", min, max)
    }
}
