//! `SwimmingNPCFSM`'s states: Deactivate, the `State_SwimToPoint` base ([`SwimToPoint`], also
//! SeaTurtleFSM's) and `State_RoamWater`. Its `Trans_NoPlayerConnectionsInRange` is
//! [`super::critter_fsm::NoPlayerConnections`] (timeout 10).

use super::critter_fsm::WorkQueue;
use super::water::{SwimEnv, set_deactivated_flag};
use crate::fsm::Status;
use crate::math::{self, V3};
use crate::timer::TimeSince;

/// What the swimming states read beyond [`SwimEnv`] (the owner `SwimmingNPC`).
pub trait SwimFsmEnv: SwimEnv {
    /// `Time.time`.
    fn time(&mut self) -> f32;
    fn position(&mut self) -> V3;
    /// `SwimmingNPC.destination`.
    fn destination(&mut self) -> V3;
    fn set_destination(&mut self, p: V3);
    /// `SwimmingNPC.WaterClamp(p)`.
    fn water_clamp(&mut self, p: V3) -> V3;
    /// `Random.Range(min, max)` at vanilla method `site`.
    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32;
    /// `Random.insideUnitCircle`.
    fn inside_unit_circle(&mut self, site: &'static str) -> [f32; 2];
    /// `WaterLevel.GetWaterAndTerrainSurface(p, false, false)`.
    fn water_and_terrain_surface(&mut self, p: V3) -> (f32, f32);
    /// `TerrainTexturing.Instance.GetCoarseVectorToShore(p)`; None = no instance.
    fn coarse_vector_to_shore(&mut self, p: V3) -> Option<(V3, f32)>;
}

/// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_Deactivate.OnStateEnter
pub fn deactivate_enter(env: &mut impl SwimEnv) -> Status {
    set_deactivated(env, true);
    Status::NONE
}

/// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_Deactivate.OnStateUpdate
pub fn deactivate_update() -> Status {
    Status::NONE
}

/// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_Deactivate.OnStateExit
pub fn deactivate_exit(env: &mut impl SwimEnv) {
    set_deactivated(env, false);
}

/// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_Deactivate.SetDeactivated
/// (the owner is always a `SwimmingNPC`: no "flag not set" warning branch.)
pub fn set_deactivated(env: &mut impl SwimEnv, toggle: bool) {
    set_deactivated_flag(env, toggle);
}

/// port: Rust.Ai.Gen2.SwimmingNPCFSM.get_workQueue
pub fn swimming_work_queue() -> WorkQueue {
    WorkQueue::Critter
}

/// `State_SwimToPoint`: subclasses pick the destination and may be urgent.
pub trait SwimToPoint {
    /// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_SwimToPoint.get_IsUrgent
    fn is_urgent(&self) -> bool {
        false
    }

    /// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_SwimToPoint.SetUrgent
    fn set_urgent(&mut self, _env: &mut impl SwimFsmEnv, _urgent: bool) {}

    fn try_pick_destination(&mut self, env: &mut impl SwimFsmEnv) -> (bool, V3);

    /// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_SwimToPoint.SetDestination
    fn set_destination(&mut self, env: &mut impl SwimFsmEnv) -> Status {
        let (ok, d) = self.try_pick_destination(env);
        if !ok {
            return Status::SUCCESS;
        }
        let c = env.water_clamp(d);
        env.set_destination(c);
        if self.is_urgent() {
            self.set_urgent(env, true);
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_SwimToPoint.OnStateExit
    fn exit(&mut self, env: &mut impl SwimFsmEnv) {
        self.set_urgent(env, false);
        let p = env.position();
        env.set_destination(p);
    }
}

/// `State_RoamWater`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoamWater {
    pub distance_range: [f32; 2],
    pub home_radius: f32,
    pub arrive_distance: f32,
    pub min_water_depth: f32,
    pub target_depth_fraction: f32,
    pub depth_jitter_fraction: f32,
    pub max_attempts: i32,
    pub leg_timeout: f32,
    pub spawn_position: Option<V3>,
    pub since_leg_started: TimeSince,
}

impl Default for RoamWater {
    fn default() -> Self {
        Self {
            distance_range: [10.0, 25.0],
            home_radius: 50.0,
            arrive_distance: 3.0,
            min_water_depth: 3.0,
            target_depth_fraction: 0.3,
            depth_jitter_fraction: 0.15,
            max_attempts: 4,
            leg_timeout: 30.0,
            spawn_position: None,
            since_leg_started: TimeSince::default(),
        }
    }
}

const SITE: &str = "SwimmingNPCFSM+State_RoamWater.TryPickDestination";

/// `Vector3Ex.NormalizeXZ`.
// TODO(exact): Vector2.normalized taken as rsf-unity's Vector3.normalized of (x, 0, z)
fn normalize_xz(v: V3) -> V3 {
    math::normalize_xz(v)
}

fn yaw(degrees: f32, v: V3) -> V3 {
    let q = rsf_unity::unity::euler(rsf_unity::arr::vec3([0.0, degrees, 0.0]));
    math::rotate(rsf_unity::arr::arr4(q), v)
}

impl RoamWater {
    /// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_RoamWater.get_HomePosition
    pub fn home_position(&self, env: &mut impl SwimFsmEnv) -> V3 {
        match self.spawn_position {
            Some(p) => p,
            None => env.position(),
        }
    }

    /// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_RoamWater.OnStateEnter
    pub fn enter(&mut self, env: &mut impl SwimFsmEnv) -> Status {
        if self.spawn_position.is_none() {
            self.spawn_position = Some(env.position());
        }
        let now = env.time();
        self.since_leg_started.set(now, 0.0);
        self.set_destination(env)
    }

    /// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_RoamWater.OnStateUpdate
    pub fn update(&mut self, env: &mut impl SwimFsmEnv) -> Status {
        let (p, d) = (env.position(), env.destination());
        if math::distance(p, d) <= self.arrive_distance {
            return Status::SUCCESS;
        }
        if self.since_leg_started.get(env.time()) > self.leg_timeout {
            return Status::SUCCESS;
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_RoamWater.GetTargetAltitude
    pub fn get_target_altitude(&self, env: &mut impl SwimFsmEnv, point: V3) -> f32 {
        let (a, b) = env.water_and_terrain_surface(point);
        math::lerp(a, b, self.target_depth_fraction)
    }
}

/// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_RoamWater.GetAwayFromShore
pub fn get_away_from_shore(env: &mut impl SwimFsmEnv, pos: V3) -> Option<V3> {
    let (dir, dist) = env.coarse_vector_to_shore(pos)?;
    let v = if dist >= 0.0 { [-dir[0], -dir[1], -dir[2]] } else { dir };
    if math::sqr_magnitude(v) < 0.001 {
        return None;
    }
    Some(normalize_xz(v))
}

impl SwimToPoint for RoamWater {
    /// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_RoamWater.TryPickDestination
    fn try_pick_destination(&mut self, env: &mut impl SwimFsmEnv) -> (bool, V3) {
        let position = env.position();
        let home = self.home_position(env);
        let far = math::distance(home, position) > self.home_radius;
        let mut away: Option<V3> = None;
        for i in 0..self.max_attempts {
            let num = math::lerp(self.distance_range[0], self.distance_range[1], i as f32 / self.max_attempts as f32);
            let dir = match away {
                Some(v) => yaw(env.draw_range(SITE, -45.0, 45.0), v),
                None if far => yaw(env.draw_range(SITE, -60.0, 60.0), normalize_xz(math::sub(home, position))),
                None => {
                    // TODO(exact): Vector2.normalized of insideUnitCircle taken as rsf-unity's Vector3 one
                    let c = env.inside_unit_circle(SITE);
                    math::normalized([c[0], 0.0, c[1]])
                }
            };
            let mut p = math::add(position, [dir[0] * num, dir[1] * num, dir[2] * num]);
            let depth = env.overall_water_depth(p);
            if depth < self.min_water_depth {
                if away.is_none() {
                    away = get_away_from_shore(env, position);
                }
                continue;
            }
            let jitter = depth * self.depth_jitter_fraction;
            p[1] = self.get_target_altitude(env, p) + env.draw_range(SITE, 0.0 - jitter, jitter);
            return (true, p);
        }
        (false, home)
    }
}
