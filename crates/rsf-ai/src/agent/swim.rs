//! A swimmer's agent (`canSwim`): `TryQueuePathFollowing` refuses it, so `Tick` follows its path by
//! `MoveInternal`, whose world sync asks the water at every step.

use rsf_nav::NavMesh;
use rsf_unity::cast::MonoClamp;

use super::Agent;
use super::batch::TransformBatch;
use super::env::AgentEnv;
use super::moves::Moving;
use super::tick::{Frame, Step};
use crate::math;

impl Agent {
    /// [`Agent::tick`] for a swimmer: the same `RustNavMeshAgent.Tick`, its movement unbatched.
    pub fn tick_swimmer(&mut self, nav: &NavMesh, fr: Frame, env: &mut impl AgentEnv) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.Tick");
        self.settle(env);
        let step = self.plan_step(nav, fr);
        self.settle(env);
        env.owner_turned(math::rotate(self.rotation, [0.0, 0.0, 1.0]));
        let moved = step.is_some();
        if let Some(s) = step {
            self.follow_unbatched(nav, s, fr.dt, env);
        }
        if !self.rebind_pending {
            self.prev = self.next;
        }
        moved
    }

    /// `Unpause` of a swimmer's last pausing source (`OnChange`): from under water it re-projects from the ground below.
    pub fn unpause_swimmer(&mut self, nav: &NavMesh, env: &mut impl AgentEnv) {
        if self.paused {
            self.paused = false;
            self.on_change(true, nav, env);
            self.settle(env);
        }
    }

    /// The `SyncWorldPosWithNavPos` a call without the water at hand left owing ([`Agent::sync_world`]).
    pub fn settle(&mut self, env: &mut impl AgentEnv) {
        if std::mem::take(&mut self.unsynced) {
            self.position = self.get_movement_world_position(env);
        }
    }

    /// The owner stays at `at`; no world sync is owing.
    pub fn hold_at(&mut self, at: math::V3) {
        self.position = at;
        self.unsynced = false;
    }

    fn follow_unbatched(&mut self, nav: &NavMesh, s: Step, dt: f32, env: &mut impl AgentEnv) {
        let mut to = math::sub(s.waypoint, self.next);
        to[1] = 0.0;
        let magnitude = math::magnitude(to);
        self.adjust_current_speed_from_desired_speed(self.auto_braking, s.remaining, s.stopping, dt, env);
        let mut step = self.speed * dt;
        if self.last_is_end && self.corners.len() == 1 {
            step = step.mono_clamp(-magnitude, magnitude);
        }
        let delta = if magnitude > 1e-5 { math::scale(to, step / magnitude) } else { [0.0; 3] };
        let mut batch = TransformBatch::default();
        let mut m = Moving { agents: std::slice::from_mut(self), batch: &mut batch, navs: &[nav], alive: |_: usize| true };
        m.move_internal(0, Some(0), delta, Some(s.remaining), env);
        self.velocity = [delta[0] / dt, delta[1] / dt, delta[2] / dt];
    }
}
