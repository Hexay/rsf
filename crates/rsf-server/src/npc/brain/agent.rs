//! The navigator's agent (`AgentHost` over rsf-ai's `RustNavMeshAgent` port on rsf-nav), the
//! per-frame agent tick and the navigator's movement tick (`BaseNavigator.Think` → UpdateMovement
//! → `NPCPlayerNavigator.UpdatePositionAndRotation`), which moves the body.

use rsf_ai::agent::tick::Frame;
use rsf_ai::math::{V3, add, distance, magnitude, normalized, sub};
use rsf_npc::navigator::{AgentHost, NavType};

use super::{Facing, Live};
use crate::entity::groups::switch_group;
use crate::entity::network::{send_network_group_change, send_network_update_position};
use crate::entity::regroup::grid_group;
use crate::entity::{Transform, colliders};
use crate::math::Vec3;

impl Live<'_> {
    /// `RustNavMeshAgent.TickEnabledComponents`' step for this agent.
    pub fn agent_frame(&mut self) {
        let dt = self.w.resource::<crate::sim::SimTime>().delta;
        let time = self.now();
        if let (true, Some(a), Some(nav)) = (self.b.agent_on, &mut self.b.agent, self.nav) {
            a.tick(nav, Frame { dt, smooth_dt: dt, time });
        }
    }

    /// port: BaseNavigator.UpdateMovement
    /// Via `BaseAIBrain.DoMovementTick` (its delta is realtime; only the stuck timer reads it,
    /// unported with `TriggerStuckEvent` off). `UpdateSpeed`: `_desiredSpeed = Speed · fraction`.
    #[crate::probe::hit]
    pub fn do_movement_tick(&mut self) {
        self.b.last_move_tick = self.rt();
        if self.health_of(self.e).2 || self.b.navigator.current != NavType::NavMesh || !self.b.agent_on {
            return;
        }
        let speed = self.b.class.prefab.speed * self.b.navigator.current_speed_fraction;
        let Some(a) = &mut self.b.agent else { return };
        a.desired = speed;
        let (pos, vel, dest) = (add(a.position, [0.0, a.p.base_offset, 0.0]), a.velocity, a.destination());
        if distance(self.me(), dest) <= self.b.navigator.stopping_distance {
            let mut n = std::mem::take(&mut self.b.navigator);
            n.stop(self);
            self.b.navigator = n;
        }
        let aim = self.aim_direction(vel);
        self.place(pos, aim);
    }

    /// `NPCPlayerNavigator.UpdatePositionAndRotation` + `ApplyFacingDirectionOverride`.
    fn aim_direction(&self, velocity: V3) -> Option<V3> {
        match self.b.facing {
            Facing::None => (magnitude(velocity) > 0.0).then(|| normalized(velocity)),
            Facing::Direction(d) => Some(d),
            Facing::Entity(id) => {
                let t = self.ent(id)?;
                let to = super::host::pv(crate::entity::bounds::eyes_position(self.w, t));
                let flat = sub([to[0], 0.0, to[2]], [self.me()[0], 0.0, self.me()[2]]);
                Some(if magnitude(flat) <= 0.75 { normalized(flat) } else { normalized(sub(to, self.eyes())) })
            }
        }
    }

    /// `ServerPosition` / `ServerRotation` (= `eyes.rotation`, full pitch): transform, colliders,
    /// grid group, `SendNetworkUpdate_Position`.
    fn place(&mut self, p: V3, aim: Option<V3>) {
        let w = &mut *self.w;
        let e = self.e;
        let Some(mut tf) = w.get_mut::<Transform>(e) else { return };
        let pos = Vec3::new(p[0], p[1], p[2]);
        let rot = aim.map_or(tf.rotation, |d| {
            let yaw = d[0].atan2(d[2]).to_degrees();
            let pitch = -d[1].clamp(-1.0, 1.0).asin().to_degrees();
            Vec3::new(pitch, yaw, 0.0)
        });
        if tf.position == pos && tf.rotation == rot {
            return;
        }
        tf.position = pos;
        tf.rotation = rot;
        colliders::move_colliders(w, e);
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
        match (&mut self.b.agent, self.nav) {
            (Some(a), Some(nav)) => a.is_on_navmesh(nav),
            _ => false,
        }
    }
    fn agent_enabled(&mut self) -> bool {
        self.b.agent_on
    }
    fn set_agent_enabled(&mut self, flag: bool) {
        self.b.agent_on = flag;
        if !flag && let Some(a) = &mut self.b.agent {
            a.reset_path();
        }
    }
    fn set_agent_stopped(&mut self, flag: bool) {
        match (&mut self.b.agent, self.nav) {
            (Some(a), _) if flag => a.pause(),
            (Some(a), Some(nav)) => a.unpause(nav),
            _ => {}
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
