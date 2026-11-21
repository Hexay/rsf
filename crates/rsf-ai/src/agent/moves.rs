//! `RustNavMeshAgent`'s unbatched movement (`Move`/`MoveInternal`, the world-position sync), its
//! speed and steering helpers, swimming, doors and the enable/pause lifecycle.

use rsf_nav::NavMesh;

use super::batch::TransformBatch;
use super::burst::{self, Quat, Speed, V3};
use super::env::AgentEnv;
use super::{Agent, Gait, rotation};

impl Agent {
    /// port: Rust.Ai.Gen2.RustNavMeshAgent.GetSpeedForGait
    pub fn get_speed_for_gait(&self, gait: Gait) -> f32 {
        match gait {
            0..=5 => self.p.speeds[gait as usize],
            _ => self.p.speeds[1],
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.PenalisedGait
    pub fn penalised_gait(&self, gait: Gait) -> Gait {
        (gait - self.gait_penalty).clamp(self.p.minimum_gait, 5)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.AdjustDesiredSpeedWhenSwimming
    pub fn adjust_desired_speed_when_swimming(&self, desired: f32, ground_sprint: f32, env: &impl AgentEnv) -> f32 {
        if !self.is_swimming(env) || desired <= 0.0 {
            return desired;
        }
        if desired >= ground_sprint { self.ext.swim_sprint_speed } else { self.ext.swim_speed }
    }

    /// `GetPathFollowingSpeed` with its swim adjustment (tick.rs's `following_speed` is the dry one).
    pub fn path_following_speed(&self, auto_braking: bool, remaining: f32, stopping: f32, env: &impl AgentEnv) -> Speed {
        let mut s = self.following_speed(remaining, stopping);
        s.desired = self.adjust_desired_speed_when_swimming(self.desired, self.p.speeds[4], env);
        s.brake_floor = 1f32.min(self.get_speed_for_gait(self.p.minimum_gait) * 0.5);
        s.auto_braking = auto_braking;
        s
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.AdjustCurrentSpeedFromDesiredSpeed
    pub fn adjust_current_speed_from_desired_speed(&mut self, stop_at_destination: bool, remaining: f32, stopping: f32, dt: f32, env: &impl AgentEnv) {
        self.speed = self.path_following_speed(stop_at_destination, remaining, stopping, env).advance(dt);
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.AdjustMovementForSteering(NavVector3,Nullable`1)
    pub fn adjust_movement_for_steering(&self, delta: V3, remaining_hint: Option<f32>, env: &impl AgentEnv) -> V3 {
        let mut target = delta;
        let remaining = remaining_hint.unwrap_or_else(|| self.remaining_distance());
        if self.deviation != 0.0 && (remaining - burst::magnitude(burst::sub(self.next, self.path.destination()))).abs() < 5.0 {
            let q = rsf_unity::arr::arr4(rsf_unity::unity::native::angle_axis(self.deviation, rsf_unity::arr::vec3([0.0, 1.0, 0.0])));
            target = rsf_unity::arr::rotate(q, delta);
        }
        let mtr = self.p.max_turn_radius;
        let radius = if self.auto_braking { burst::remap_clamped(remaining, mtr * 2.0, 0.0, mtr, 0.001) } else { mtr };
        let rate = self.speed / radius;
        let from = self.cached_forward.unwrap_or_else(|| self.forward(env));
        // TODO(exact): NavVector3.magnitude / operator* float evaluation (Mono) vs burst helpers.
        burst::scale(burst::rotate_towards_flat(from, target, rate * env.delta_time()), burst::magnitude_mono(target))
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.CalculateSwimmingWorldPosition
    pub fn calculate_swimming_world_position(&self, env: &mut impl AgentEnv) -> V3 {
        let mut v = self.nav_to_world_space(self.next, env);
        let w = env.water_info(v);
        let swimming = w.current_depth > self.ext.desired_swim_depth;
        self.set_is_swimming(swimming, env);
        if swimming {
            v[1] = env.entity_position()[1];
            v[1] = rsf_unity::mathf::move_towards(v[1], w.surface_level - self.ext.desired_swim_depth, 1.0 * env.delta_time());
            v[1] = v[1].max(w.terrain_height);
        }
        v
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.GetMovementWorldPosition
    pub fn get_movement_world_position(&self, env: &mut impl AgentEnv) -> V3 {
        if !self.p.can_swim {
            return self.nav_to_world_space(burst::add(self.next, [0.0, self.p.base_offset, 0.0]), env);
        }
        self.calculate_swimming_world_position(env)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.TryOpenDoors
    pub fn try_open_doors(&self, env: &mut impl AgentEnv) -> bool {
        if !self.p.can_open_doors {
            return false;
        }
        let p = env.entity_position();
        env.try_open_doors_near(p)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.OnChange
    /// `pausingSources` went empty ↔ non-empty (`paused` already holds the new state).
    pub fn on_change(&mut self, was_paused: bool, nav: &NavMesh, env: &mut impl AgentEnv) {
        if !was_paused && self.paused {
            self.reset_path();
            if env.use_unity_navmesh()
                && let Some(a) = env.unity_agent()
            {
                a.set_enabled(false);
            }
        } else if was_paused && !self.paused {
            let mut p = self.position;
            if self.is_swimming(env) {
                p[1] = env.water_info(p).terrain_height;
            }
            let ns = self.world_to_nav_space(p, env);
            if !self.warp(nav, ns) && env.log_issues() {
                env.unity_log_error(&format!("Failed to reproject to current position {:?} after unpausing.", self.position));
            }
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.OnDisable
    /// The `enabledComponents` removal and batch dispose are the host's.
    pub fn on_disable(&mut self, env: &mut impl AgentEnv) {
        if env.use_unity_navmesh() {
            if let Some(a) = env.unity_agent() {
                a.set_enabled(false);
            }
        } else {
            self.reset_path();
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.OnDestroy
    /// `FreeCorridor`: the corridor is dropped with the agent.
    pub fn on_destroy(self) {}

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.TryEnableInternalUnityAgent
    pub fn try_enable_internal_unity_agent(&self, enabled: bool, env: &mut impl AgentEnv) {
        if !env.use_unity_navmesh() || !enabled {
            return;
        }
        let off = env.unity_agent().is_some_and(|a| !a.enabled() && !try_enable_agent(a));
        if off && env.log_issues() {
            // TODO(exact): vanilla's text names the entity, its position and MapHelper grid.
            env.log_error("entity is not on navmesh");
        }
    }

    /// `SyncWorldPosWithNavPos(newRotation)` after its batch flush (bind.rs's `sync_world` is the
    /// rotation-less form).
    fn sync_world_pos_with(&mut self, rotation: Option<Quat>, env: &mut impl AgentEnv) -> bool {
        if !self.p.update_position {
            if let Some(q) = rotation {
                self.rotation = rotation::store_rotation(q);
            }
            return false;
        }
        self.position = self.get_movement_world_position(env);
        if let Some(q) = rotation {
            self.rotation = rotation::store_rotation(q);
        }
        true
    }
}

/// `TryEnableAgent`: enables the Unity agent; true = on the navmesh.
// TODO(exact): its logIssues error (the env is borrowed by the agent here).
fn try_enable_agent(a: &mut dyn super::env::UnityNavAgent) -> bool {
    if a.enabled() {
        return a.is_on_navmesh();
    }
    a.set_enabled(true);
    a.is_on_navmesh()
}

/// The batch context the unbatched movement flushes through.
pub struct Moving<'a, A: Fn(usize) -> bool> {
    pub agents: &'a mut [Agent],
    pub batch: &'a mut TransformBatch,
    pub navs: &'a [&'a NavMesh],
    pub alive: A,
}

impl<A: Fn(usize) -> bool> Moving<'_, A> {
    fn flush(&mut self, dt: f32) {
        self.batch.flush(self.agents, self.navs, dt, &self.alive);
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.TrySyncWorldPosWithNavPos
    pub fn try_sync_world_pos_with_nav_pos(&mut self, i: usize, env: &mut impl AgentEnv) -> bool {
        self.flush(env.delta_time());
        self.agents[i].sync_world_pos_with(None, env)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.Move
    pub fn move_by(&mut self, i: usize, nav: Option<usize>, delta: V3, env: &mut impl AgentEnv) {
        self.flush(env.delta_time());
        self.move_internal(i, nav, delta, None, env);
        self.flush(env.delta_time());
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.MoveInternal
    /// `nav` = `boundNavmesh` (index into `navs`).
    pub fn move_internal(&mut self, i: usize, nav: Option<usize>, delta: V3, remaining_hint: Option<f32>, env: &mut impl AgentEnv) {
        let navs = self.navs;
        let bound = nav.and_then(|k| navs.get(k).copied());
        let mut delta = delta;
        {
            let a = &mut self.agents[i];
            let unity_moves = a.p.let_unity_move;
            if env.use_unity_navmesh() && unity_moves {
                if let Some(u) = env.unity_agent()
                    && try_enable_agent(u)
                {
                    u.move_by(delta);
                }
                return;
            }
            let paused = match bound {
                Some(n) => a.is_paused(n, env),
                None => a.paused,
            };
            if !unity_moves && a.p.can_steer && !paused {
                delta = a.adjust_movement_for_steering(delta, remaining_hint, env);
            }
            if env.use_unity_navmesh() {
                let Some(u) = env.unity_agent() else { return };
                if !try_enable_agent(u) {
                    return;
                }
                u.move_by(delta);
                a.next = u.next_position();
            } else if let Some(n) = bound {
                if !n.is_valid() {
                    a.try_bind(n);
                }
                if (!a.following || a.seen_tiles != n.change_version) && !n.is_valid_poly(a.current_poly()) {
                    a.try_bind(n);
                    a.reset_path();
                    return;
                }
                let doors = a.npc_doors();
                let target = burst::add(a.next, delta);
                let moved = match a.pending_optimize.take() {
                    Some(opt) => n.corridor_optimize_and_move(&mut a.corridor, opt, 20.0, target, doors),
                    None => n.corridor_move(&mut a.corridor, target, doors).map(|(p, _)| p),
                };
                match moved {
                    Some(p) => a.next = p,
                    None if a.following => a.reset_path(),
                    None => {}
                }
            }
        }
        let a = &mut self.agents[i];
        let mut rot = None;
        let mut interpolate = false;
        let dir = [delta[0], 0.0, delta[2]];
        let paused = a.paused;
        if a.p.update_rotation && !paused && a.override_dir.is_none() && dir[0] * dir[0] + dir[2] * dir[2] > 1e-6 {
            let v = a.nav_to_world_direction(dir, env);
            rot = Some(rotation::look_rotation_native(v));
            if !a.p.let_unity_move && a.p.can_steer {
                // TODO(exact): NavVector3.NormalizeXZ's float evaluation.
                let m = (dir[0] * dir[0] + dir[2] * dir[2]).sqrt();
                a.cached_forward = Some([dir[0] / m, 0.0, dir[2] / m]);
            } else {
                interpolate = true;
                a.cached_forward = None;
            }
        } else {
            a.cached_forward = None;
        }
        let navs = self.navs;
        if !self.batch.try_queue_transform_update(self.agents, i, rot, interpolate, navs, env, &self.alive) {
            let dt = env.delta_time();
            let a = &mut self.agents[i];
            if interpolate && let Some(q) = rot {
                rot = Some(rotation::rotate_towards_mono(a.rotation, q, a.p.angular_speed * dt));
            }
            self.flush(dt);
            let a = &mut self.agents[i];
            a.sync_world_pos_with(rot, env);
            a.try_open_doors(env);
        }
    }
}
