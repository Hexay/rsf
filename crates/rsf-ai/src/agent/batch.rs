//! `RustNavMeshAgent`'s static transform batch: per-frame queued transform writes and batched path
//! following (`TryQueueTransformUpdate`, `TryQueuePathFollowing`), flushed sequentially under 32
//! entries, else through `MovementTransformJob`. Agents are indices into the host's
//! `enabledComponents` order; navmeshes are indices into `navs`.

use rsf_nav::NavMesh;

use super::Agent;
use super::burst::{self, Quat, Speed, V3};
use super::env::AgentEnv;
use super::rotation;

/// `PathFollowingUpdate` (`navmesh` = index into the flush's `navs`).
#[derive(Debug, Clone, Copy, Default)]
pub struct PathUpdate {
    pub navmesh: usize,
    pub position: V3,
    pub waypoint: V3,
    pub destination: V3,
    pub optimize_target: V3,
    pub forward: V3,
    pub velocity: V3,
    pub speed: Speed,
    pub deviation: f32,
    pub turn_radius: f32,
    pub base_offset: f32,
    pub moved: i32,
    pub flags: u8,
}

/// `MovementTransformUpdate`.
#[derive(Debug, Clone, Copy, Default)]
pub struct TransformUpdate {
    pub position: V3,
    pub rotation: Quat,
    pub max_degrees_delta: f32,
    pub flags: u8,
    pub path: PathUpdate,
}

/// The statics: `transformBatchActive`, `transformBatchAgent`, `movementUpdates`,
/// `pendingTransformAgents`, `pendingTransformUpdates`, `pendingPathFollowing`, `movementQueries`
/// (created or not), `registeredTransforms` and `movementTransforms` (agent indices).
#[derive(Debug, Default)]
pub struct TransformBatch {
    pub active: bool,
    pub agent: Option<usize>,
    pub updates: Vec<TransformUpdate>,
    pub agents: Vec<Option<usize>>,
    pub pending: usize,
    pub pending_path_following: bool,
    pub queries: bool,
    pub registered: Vec<Option<usize>>,
    pub transforms: Option<Vec<Option<usize>>>,
}

/// `Mathf.NextPowerOfTwo` (the smallest power of two ≥ v, for v ≥ 0).
fn next_power_of_two(v: usize) -> usize {
    v.next_power_of_two()
}

impl TransformBatch {
    /// port: Rust.Ai.Gen2.RustNavMeshAgent.BeginTransformBatch
    pub fn begin(&mut self, agents: &[Agent], count: usize, env: &impl AgentEnv) {
        self.active = false;
        if !env.batch_transforms() || env.use_unity_navmesh() || count < 32 {
            return;
        }
        let mut n = 0;
        for a in agents[..count].iter().rev() {
            if a.following && !a.stopped && !a.paused {
                if a.p.can_open_doors {
                    n = 0;
                } else if a.p.update_position || a.p.update_rotation {
                    n += 1;
                    if n >= 32 {
                        self.active = true;
                        break;
                    }
                }
            }
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.EnsureMovementCapacity
    pub fn ensure_movement_capacity(&mut self) {
        if self.updates.is_empty() || self.pending == self.updates.len() {
            let n = next_power_of_two(self.pending + 32);
            self.updates.resize(n, TransformUpdate::default());
            self.agents.resize(n, None);
            self.registered.resize(n, None);
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.EnsureMovementQueries
    /// The per-thread `CreateMovementQuery` scratch (each [`Agent`] holds its own here).
    pub fn ensure_movement_queries(&mut self) {
        self.queries = true;
    }

    fn push(&mut self, i: usize, u: TransformUpdate) {
        self.ensure_movement_capacity();
        self.updates[self.pending] = u;
        self.agents[self.pending] = Some(i);
        self.pending += 1;
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.PrepareMovementTransforms
    pub fn prepare_movement_transforms(&mut self, count: usize) {
        let t = self.transforms.get_or_insert_with(|| Vec::with_capacity(next_power_of_two(count)));
        let length = t.len();
        for n in (count..length).rev() {
            // RemoveAtSwapBack of the last element = pop
            t.swap_remove(n);
            self.registered[n] = None;
        }
        for i in 0..count {
            let tr = self.agents[i];
            if i >= length {
                t.push(tr);
            } else if self.registered[i] != tr {
                t[i] = tr;
            }
            self.registered[i] = tr;
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.FlushTransformBatch
    /// `alive(i)` = `!IsUnityNull()` of agent `i`.
    pub fn flush(&mut self, agents: &mut [Agent], navs: &[&NavMesh], dt: f32, alive: &impl Fn(usize) -> bool) {
        let n = self.pending;
        if n == 0 {
            return;
        }
        if self.pending_path_following {
            self.ensure_movement_queries();
        }
        if n < 32 {
            for k in 0..n {
                let Some(i) = self.agents[k].filter(|&i| alive(i)) else { continue };
                apply_update(&mut self.updates[k], &mut agents[i], navs, dt, false);
            }
        } else {
            self.prepare_movement_transforms(n);
            self.run_movement_transform_job(n, agents, navs, dt, alive);
        }
        self.pending = 0;
        self.pending_path_following = false;
        for k in 0..n {
            let Some(i) = self.agents[k].take() else { continue };
            agents[i].ext.has_pending_transform = false;
            let u = self.updates[k];
            if u.flags & 8 != 0 && u.path.moved >= 0 && alive(i) {
                agents[i].apply_path_following_result(&u);
            }
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.RunMovementTransformJob
    /// `MovementTransformJob.Execute` per registered transform (each agent's own corridor and query).
    pub fn run_movement_transform_job(&mut self, count: usize, agents: &mut [Agent], navs: &[&NavMesh], dt: f32, alive: &impl Fn(usize) -> bool) {
        let regs: Vec<Option<usize>> = self.transforms.as_ref().map_or_else(Vec::new, |t| t[..count].to_vec());
        for (k, tr) in regs.into_iter().enumerate() {
            let Some(i) = tr.filter(|&i| alive(i)) else { continue };
            if self.updates[k].flags == 0 {
                continue;
            }
            apply_update(&mut self.updates[k], &mut agents[i], navs, dt, true);
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.TryQueueTransformUpdate
    /// Queues agent `i`'s transform write; false = the caller writes it now.
    #[allow(clippy::too_many_arguments)]
    pub fn try_queue_transform_update(
        &mut self,
        agents: &mut [Agent],
        i: usize,
        rotation: Option<Quat>,
        interpolate: bool,
        navs: &[&NavMesh],
        env: &mut impl AgentEnv,
        alive: &impl Fn(usize) -> bool,
    ) -> bool {
        if !self.active || self.agent != Some(i) {
            return false;
        }
        if agents[i].p.can_open_doors || agents[i].ext.has_pending_transform {
            self.flush(agents, navs, env.delta_time(), alive);
            return false;
        }
        let a = &agents[i];
        let mut flags = u8::from(a.p.update_position);
        if rotation.is_some() {
            flags |= 2;
        }
        if interpolate {
            flags |= 4;
        }
        if flags == 0 {
            return true;
        }
        let position = if a.p.update_position { a.get_movement_world_position(env) } else { [0.0; 3] };
        let u = TransformUpdate {
            position,
            rotation: rotation.unwrap_or_default(),
            max_degrees_delta: a.p.angular_speed * env.delta_time(),
            flags,
            path: PathUpdate::default(),
        };
        self.push(i, u);
        agents[i].ext.has_pending_transform = true;
        true
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.TryQueuePathFollowing
    /// `nav` = `boundNavmesh` (its index into the flush's `navs`).
    #[allow(clippy::too_many_arguments)]
    pub fn try_queue_path_following(
        &mut self,
        agents: &mut [Agent],
        i: usize,
        nav: Option<(usize, &NavMesh)>,
        waypoint: V3,
        remaining: f32,
        stopping: f32,
        steering: bool,
        env: &impl AgentEnv,
    ) -> bool {
        let a = &agents[i];
        let Some((ni, n)) = nav else { return false };
        if !env.batch_path_following()
            || !self.active
            || self.agent != Some(i)
            || a.p.can_open_doors
            || a.p.can_swim
            || a.ext.has_pending_transform
            || a.ext.independant
            || a.override_dir.is_some()
            || a.ext.is_scientist
            || !n.is_valid()
        {
            return false;
        }
        let mut flags = 8u8;
        if a.p.update_position {
            flags |= 1;
        }
        if a.p.update_rotation {
            flags |= 2;
        }
        let mut pf = 0u8;
        if steering {
            pf |= 1;
        }
        if a.last_is_end && a.corners.len() == 1 {
            pf |= 2;
        }
        if a.auto_braking {
            pf |= 4;
        }
        if a.cached_forward.is_some() {
            pf |= 8;
        }
        if a.pending_optimize.is_some() {
            pf |= 0x10;
        }
        if a.npc_doors() {
            pf |= 0x20;
        }
        let u = TransformUpdate {
            max_degrees_delta: a.p.angular_speed * env.delta_time(),
            flags,
            path: PathUpdate {
                navmesh: ni,
                position: a.next,
                waypoint,
                destination: a.path.destination(),
                optimize_target: a.pending_optimize.unwrap_or_default(),
                forward: a.cached_forward.unwrap_or_default(),
                speed: a.path_following_speed(a.auto_braking, remaining, stopping, env),
                deviation: a.deviation,
                turn_radius: a.p.max_turn_radius,
                base_offset: a.p.base_offset,
                moved: -1,
                flags: pf,
                ..PathUpdate::default()
            },
            ..TransformUpdate::default()
        };
        self.push(i, u);
        agents[i].ext.has_pending_transform = true;
        self.pending_path_following = true;
        true
    }

    /// `DisposeTransformBatch`.
    pub fn dispose(&mut self, agents: &mut [Agent], navs: &[&NavMesh], dt: f32, alive: &impl Fn(usize) -> bool) {
        self.flush(agents, navs, dt, alive);
        self.transforms = None;
        self.queries = false;
        self.updates.clear();
        self.agents.clear();
        self.registered.clear();
    }
}

/// One update applied to its agent's transform: the sequential flush (`job` false, Mono
/// `Quaternion.RotateTowards`) or `MovementTransformJob.Execute` (Burst slerp).
fn apply_update(u: &mut TransformUpdate, a: &mut Agent, navs: &[&NavMesh], dt: f32, job: bool) {
    if u.flags & 8 != 0 {
        a.calculate_path_following_update(u, navs, dt);
    }
    let mut q = u.rotation;
    if u.flags & 4 != 0 {
        q = if job { rotation::rotate_toward(a.rotation, q, u.max_degrees_delta) } else { rotation::rotate_towards_mono(a.rotation, q, u.max_degrees_delta) };
    }
    if u.flags & 1 != 0 {
        a.position = u.position;
        if u.flags & 2 != 0 {
            a.rotation = rotation::store_rotation(q);
        }
    } else if u.flags & 2 != 0 {
        a.rotation = rotation::store_rotation(q);
    }
}

impl Agent {
    /// `CalculatePathFollowing(ref update, query, transform.rotation, dt)` on this agent's corridor and
    /// query (the tick's merged form is `Agent::follow`).
    fn calculate_path_following_update(&mut self, u: &mut TransformUpdate, navs: &[&NavMesh], dt: f32) {
        let p = &mut u.path;
        p.speed.current = p.speed.advance(dt);
        let mut v = burst::sub(p.waypoint, p.position);
        v[1] = 0.0;
        let mag = burst::magnitude_mono(v);
        let mut step = p.speed.current * dt;
        if p.flags & 2 != 0 {
            step = step.clamp(-mag, mag);
        }
        let mut v2 = if mag > 1e-5 { burst::scale(v, step / mag) } else { [0.0; 3] };
        p.velocity = [v2[0] / dt, v2[1] / dt, v2[2] / dt];
        let steering = p.flags & 1 != 0;
        if steering {
            if p.deviation != 0.0 && (p.speed.remaining - burst::magnitude(burst::sub(p.position, p.destination))).abs() < 5.0 {
                // TODO(exact): Burst math.mul(quaternion.AxisAngle(up, rad), v), not Unity's native AngleAxis.
                let q = rsf_unity::arr::arr4(rsf_unity::unity::native::angle_axis(p.deviation, rsf_unity::arr::vec3([0.0, 1.0, 0.0])));
                v2 = rsf_unity::arr::rotate(q, v2);
            }
            let radius = if p.flags & 4 != 0 { burst::remap_clamped(p.speed.remaining, p.turn_radius * 2.0, 0.0, p.turn_radius, 0.001) } else { p.turn_radius };
            let from = if p.flags & 8 != 0 { p.forward } else { burst::rotate(self.rotation, [0.0, 0.0, 1.0]) };
            let len = burst::magnitude(v2);
            v2 = burst::scale(burst::rotate_towards_flat(from, v2, p.speed.current / radius * dt), len);
        }
        let desired = burst::add(p.position, v2);
        let mut pos = p.position;
        let opt = (p.flags & 0x10 != 0).then_some(p.optimize_target);
        p.moved = match navs.get(p.navmesh) {
            Some(n) => n.corridor_move_with_query(&mut self.corridor, &mut self.query, desired, opt, 20.0, &mut pos, p.flags & 0x20 != 0),
            None => 0,
        };
        if p.moved != 0 {
            p.position = pos;
        }
        u.position = burst::add(p.position, [0.0, p.base_offset, 0.0]);
        v2[1] = 0.0;
        if u.flags & 2 != 0 && v2[0] * v2[0] + v2[1] * v2[1] + v2[2] * v2[2] > 1e-6 {
            u.rotation = rotation::look_rotation_safe(v2, [0.0, 1.0, 0.0]);
            if steering {
                p.forward = burst::normalized(v2);
            } else {
                u.flags |= 4;
            }
        } else {
            u.flags &= 253;
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.ApplyPathFollowingResult
    pub fn apply_path_following_result(&mut self, u: &TransformUpdate) {
        self.speed = u.path.speed.current;
        self.next = u.path.position;
        self.prev = self.next;
        self.velocity = u.path.velocity;
        self.pending_optimize = None;
        self.cached_forward = (u.path.flags & 1 != 0 && u.flags & 2 != 0).then_some(u.path.forward);
        if u.path.moved == 0 {
            self.reset_path();
        }
    }
}

/// port: Rust.Ai.Gen2.RustNavMeshAgent.TickEnabledComponents
/// `enabledComponents` back to front: invalid ones drop, the rest tick as the batch's current
/// agent; then the flush (and dispose once none are left). `valid(a)` = `!IsUnityNull && baseEntity.IsValid()`.
pub fn tick_enabled_components(
    agents: &mut Vec<Agent>,
    batch: &mut TransformBatch,
    navs: &[&NavMesh],
    env: &impl AgentEnv,
    valid: impl Fn(&Agent) -> bool,
    mut tick: impl FnMut(&mut [Agent], usize, &mut TransformBatch),
) {
    let dt = env.delta_time();
    let count = agents.len();
    batch.begin(agents, count, env);
    // removals wait for the flush: queued entries name agents by index, vanilla's by reference
    let mut dropped = Vec::new();
    for i in (0..count).rev() {
        if !valid(&agents[i]) {
            dropped.push(i);
        } else {
            batch.agent = Some(i);
            tick(agents, i, batch);
        }
    }
    batch.agent = None;
    batch.flush(agents, navs, dt, &|i| !dropped.contains(&i));
    batch.active = false;
    for i in dropped {
        agents.remove(i);
    }
    if agents.is_empty() {
        batch.dispose(agents, navs, dt, &|_| false);
    }
}
