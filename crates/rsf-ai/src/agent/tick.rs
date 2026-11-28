//! The per-frame agent tick (`RustNavMeshAgent.Tick`) and the batched path following
//! (`TryQueuePathFollowing` → `MovementTransformJob` → `ApplyPathFollowingResult`).

use rsf_nav::NavMesh;

use super::Agent;
use super::burst::{self, Speed};
use super::env::AgentEnv;
use super::rotation;
use crate::math::{self, V3};

/// A swimmer's path-following inputs (`Tick`'s `navVector`, `num2`, `num`).
#[derive(Debug, Clone, Copy)]
pub(super) struct SwimStep {
    waypoint: V3,
    remaining: f32,
    stopping: f32,
}

/// The frame's clock as the tick reads it.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    /// `Time.deltaTime`.
    pub dt: f32,
    /// `Time.smoothDeltaTime`.
    pub smooth_dt: f32,
    /// `Time.time`.
    pub time: f32,
}

impl Agent {
    /// port: Rust.Ai.Gen2.RustNavMeshAgent.Tick
    /// A swimmer's path following needs [`Self::tick_env`] (water, the Swimming flag).
    pub fn tick(&mut self, nav: &NavMesh, fr: Frame) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.Tick");
        if self.tick_inner(nav, fr).is_some() {
            self.unported("RustNavMeshAgent: swimming path following without an engine env");
        }
        self.end_tick();
    }

    /// [`Self::tick`] with the engine side a swimmer's unbatched move reads.
    pub fn tick_env(&mut self, nav: &NavMesh, fr: Frame, env: &mut impl AgentEnv) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.Tick");
        if let Some(s) = self.tick_inner(nav, fr) {
            self.follow_unbatched(nav, s, fr.dt, env);
        }
        self.end_tick();
    }

    fn end_tick(&mut self) {
        if !self.rebind_pending {
            self.prev = self.next;
        }
    }

    /// The no-path branch's `currentSpeed` decay.
    pub(super) fn idle_speed(&mut self, fr: Frame) {
        let w = f64::from;
        if self.speed == 0.0 && math::approx_eq(self.prev, self.next) {
            return;
        }
        let moved = (w(math::magnitude(math::sub(self.next, self.prev))) / w(fr.dt)) as f32;
        let smooth = (w(fr.smooth_dt) * 10.0) as f32;
        self.speed = math::smooth_damp(self.speed, moved, &mut self.damp, 1.0, 9999.0, smooth);
        if self.speed < 0.005 {
            self.speed = 0.0;
        }
    }

    /// Some = a swimmer's unbatched step, left to the caller.
    fn tick_inner(&mut self, nav: &NavMesh, fr: Frame) -> Option<SwimStep> {
        let w = f64::from;
        // TODO: isScientist without an override faces the senses' eye (the host's)
        if self.p.update_rotation
            && let Some(d) = self.override_dir
        {
            let q = rotation::look_rotation_native(math::normalize_xz(d));
            self.rotation = rotation::store_rotation(rotation::rotate_towards_mono(self.rotation, q, self.p.angular_speed * fr.dt));
            self.cached_forward = None;
        }
        if !self.following || self.paused || self.stopped {
            if !self.following {
                self.ensure_anchor_valid_after_rebuild(nav);
                if self.rebind_pending {
                    return None;
                }
            }
            self.idle_speed(fr);
            return None;
        }
        let steer = self.steers();
        let rest = self.resting(self.stopping());
        let doors = self.npc_doors();
        if self.seen_tiles != nav.change_version || doors != self.last_npc_doors {
            self.seen_tiles = nav.change_version;
            if doors != self.last_npc_doors {
                self.last_npc_doors = doors;
                self.stamp = 0;
            }
            let (valid, stamp) = nav.corridor_is_valid(&mut self.corridor, i32::MAX, doors, self.stamp);
            self.stamp = stamp;
            if !valid {
                let mut start = self.current_poly();
                let dest = self.path.destination();
                let ok = match self.plan_from(nav, &mut start, dest) {
                    Some(p) if p.complete => self.set_path(nav, p, fr.time),
                    _ => false,
                };
                if !ok {
                    self.reset_path();
                    return None;
                }
            }
        }
        if self.dirty || (steer && self.should_repull(fr.time)) {
            self.refresh_corners(nav, fr.time);
        }
        if self.corners.is_empty() {
            self.reset_path();
            return None;
        }
        let waypoint = self.corners[0];
        let remaining = self.remaining_along_corners();
        if self.last_is_end && remaining <= rest {
            self.reset_path();
            return None;
        }
        if steer {
            self.pending_optimize = Some(self.corners[1.min(self.corners.len() - 1)]);
        } else {
            let (dx, dz) = (self.next[0] - waypoint[0], self.next[2] - waypoint[2]);
            if w(dx) * w(dx) + w(dz) * w(dz) <= 0.0625 {
                self.dirty = true;
            }
        }
        // door openers take the same unbatched move; their TryOpenDoors is the host's
        if self.p.can_swim {
            return Some(SwimStep { waypoint, remaining, stopping: rest });
        }
        self.follow(nav, waypoint, remaining, rest, steer, fr.dt);
        None
    }

    /// `Tick`'s unbatched branch (`TryQueuePathFollowing` refuses `canSwim`): the Mono step, then
    /// `MoveInternal(delta, remaining)` as a lone move (no batch is active outside path following).
    // TODO(exact): ai9-wolves croc 26095's first leg ends 2.5 s before vanilla's (research/ai/gen2fsm.md § Croc swim path)
    fn follow_unbatched(&mut self, nav: &NavMesh, s: SwimStep, dt: f32, env: &mut impl AgentEnv) {
        let SwimStep { waypoint, remaining, stopping } = s;
        let mut v = burst::sub(waypoint, self.next);
        v[1] = 0.0;
        let mag = burst::magnitude_mono(v);
        let auto_braking = self.auto_braking;
        self.adjust_current_speed_from_desired_speed(auto_braking, remaining, stopping, dt, env);
        let mut step = self.speed * dt;
        if self.last_is_end && self.corners.len() == 1 {
            step = step.clamp(-mag, mag);
        }
        let delta = if mag > 1e-5 { burst::scale(v, step / mag) } else { [0.0; 3] };
        let mut batch = super::batch::TransformBatch::default();
        let mut m = super::moves::Moving { agents: std::slice::from_mut(self), batch: &mut batch, navs: &[nav], alive: |_: usize| true };
        m.move_internal(0, Some(0), delta, Some(remaining), env);
        self.velocity = [delta[0] / dt, delta[1] / dt, delta[2] / dt];
    }

    fn plan_from(&self, nav: &NavMesh, start: &mut u64, to: V3) -> Option<super::NavPath> {
        let p = nav.calculate_path(start, self.next, to, self.npc_doors())?;
        Some(super::NavPath { corners: p.corners, polys: p.polys, complete: !p.partial })
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.EnsureAnchorValidAfterTileRebuild
    fn ensure_anchor_valid_after_rebuild(&mut self, nav: &NavMesh) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.EnsureAnchorValidAfterTileRebuild");
        if self.anchor_data != nav.data_version && !self.paused {
            self.anchor_data = nav.data_version;
            if self.current_poly() != 0 {
                self.ensure_anchor_valid(nav, true);
            }
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.RefreshCorners
    fn refresh_corners(&mut self, nav: &NavMesh, time: f32) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.RefreshCorners");
        self.dirty = false;
        self.last_pull = self.next;
        self.last_pull_time = time;
        let (c, end) = nav.corridor_find_corners(&mut self.corridor, 256);
        self.corners = c;
        self.last_is_end = end;
        self.tail = 0.0;
        for i in 1..self.corners.len() {
            self.tail = (f64::from(self.tail) + f64::from(math::distance(self.corners[i - 1], self.corners[i]))) as f32;
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.ShouldRepullSteeringCorners
    fn should_repull(&self, time: f32) -> bool {
        let w = f64::from;
        let Some(c) = self.corners.first() else { return true };
        let (dx, dz) = (self.next[0] - c[0], self.next[2] - c[2]);
        if w(dx) * w(dx) + w(dz) * w(dz) <= 0.0625 {
            return true;
        }
        let (dx, dz) = (self.next[0] - self.last_pull[0], self.next[2] - self.last_pull[2]);
        if w(dx) * w(dx) + w(dz) * w(dz) >= w(0.122_499_995f32) {
            return true;
        }
        w(time) - w(self.last_pull_time) >= 0.25
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.RemainingDistanceAlongCorners
    pub(super) fn remaining_along_corners(&self) -> f32 {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.RemainingDistanceAlongCorners");
        match self.corners.first() {
            None => 0.0,
            Some(&c) => (f64::from(math::distance(self.next, c)) + f64::from(self.tail)) as f32,
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.GetPathFollowingSpeed
    pub(super) fn following_speed(&self, remaining: f32, stopping: f32) -> Speed {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.GetPathFollowingSpeed");
        Speed {
            current: self.speed,
            desired: self.desired,
            acceleration: self.acceleration,
            deceleration: self.deceleration,
            emergency: self.p.emergency_deceleration,
            walk: self.p.speeds[1],
            brake_floor: 1f32.min(self.p.speeds[self.p.minimum_gait.clamp(0, 5) as usize] * 0.5),
            slow_down_radius: if self.p.let_unity_move { 2.0 * self.p.agent_type_radius } else { 0.0 },
            unity_braking: self.p.let_unity_move,
            remaining,
            stopping,
            auto_braking: self.auto_braking,
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.CalculatePathFollowing
    /// The queued job for this agent, run and applied at once (each agent's corridor is its own).
    fn follow(&mut self, nav: &NavMesh, waypoint: V3, remaining: f32, stopping: f32, steering: bool, dt: f32) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.CalculatePathFollowing");
        let sp = self.following_speed(remaining, stopping);
        let clamp = self.last_is_end && self.corners.len() == 1;
        let destination = self.path.destination();
        let mut pos = self.next;
        let current = sp.advance(dt);
        let mut v = burst::sub(waypoint, pos);
        v[1] = 0.0;
        let mag = burst::magnitude_mono(v);
        let mut step = current * dt;
        if clamp {
            step = step.clamp(-mag, mag);
        }
        let mut v2 = if mag > 1e-5 { burst::scale(v, step / mag) } else { [0.0; 3] };
        let velocity = [v2[0] / dt, v2[1] / dt, v2[2] / dt];
        let mut forward = self.cached_forward;
        if steering {
            v2 = burst::deviate(self.deviation, remaining, pos, destination, v2);
            let radius = if self.auto_braking {
                burst::remap_clamped(remaining, self.p.max_turn_radius * 2.0, 0.0, self.p.max_turn_radius, 0.001)
            } else {
                self.p.max_turn_radius
            };
            let from = forward.unwrap_or_else(|| burst::rotate(self.rotation, [0.0, 0.0, 1.0]));
            let len = burst::magnitude(v2);
            v2 = burst::scale(burst::rotate_towards_flat(from, v2, current / radius * dt), len);
        }
        let desired = burst::add(pos, v2);
        let opt = self.pending_optimize.take();
        let doors = self.npc_doors();
        let moved = nav.corridor_move_with_query(&mut self.corridor, &mut self.query, desired, opt, 20.0, &mut pos, doors);
        let world = super::space::to_world(self.space.as_ref(), burst::add(pos, burst::scale([0.0, 1.0, 0.0], self.p.base_offset)));
        v2[1] = 0.0;
        let turned = self.p.update_rotation && self.override_dir.is_none() && (v2[0] * v2[0] + v2[1] * v2[1] + v2[2] * v2[2]) > 1e-6;
        // rotation as the unbatched MoveInternal path writes it (captured animals never batch): see rotation.rs
        if turned {
            let q = rotation::look_rotation_native(super::space::dir_to_world(self.space.as_ref(), v2));
            if steering {
                forward = Some(burst::normalized(v2));
                self.rotation = q;
            } else {
                let r = rotation::rotate_towards_mono(self.rotation, q, self.p.angular_speed * dt);
                self.rotation = rotation::store_rotation(r);
            }
        }
        if self.p.update_position {
            self.position = world;
        }
        // ApplyPathFollowingResult
        self.speed = current;
        self.next = pos;
        self.prev = pos;
        self.velocity = velocity;
        self.cached_forward = if steering && turned { forward } else { None };
        if moved == 0 {
            self.reset_path();
        }
    }
}
