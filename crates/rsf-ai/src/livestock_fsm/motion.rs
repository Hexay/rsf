//! `LivestockAnimalFSM`'s overrides of the generic movers: FriskyCanter (`State_MoveToTarget`)
//! and HerdFlee (`State_Flee`).

use super::geo::{self, normalize_xz, yaw};
use super::{BaseStateEnv, LivestockFsmEnv, time};
use crate::animal::chase::{Flee, MoveToTarget};
use crate::fsm::Status;
use crate::math::{self, V3, add, sub};
use crate::timer::{TimeSince, TimeUntil};

/// `State_FriskyCanter`.
#[derive(Debug, Clone, PartialEq)]
pub struct FriskyCanter {
    pub frisky_canter: bool,
    pub standoff: f32,
    pub wander_range: [f32; 2],
    pub max_duration: f32,
    pub canter_timeout: TimeUntil,
    pub wander_to: Option<V3>,
    /// The `State_MoveToTarget` base's fields.
    pub mover: MoveToTarget,
}

impl Default for FriskyCanter {
    fn default() -> Self {
        Self {
            frisky_canter: false,
            standoff: 4.0,
            wander_range: [12.0, 22.0],
            max_duration: 8.0,
            canter_timeout: TimeUntil::default(),
            wander_to: None,
            mover: MoveToTarget { off_navmesh_radius: None, ..MoveToTarget::default() },
        }
    }
}

impl FriskyCanter {
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_FriskyCanter.get_HasFriskyCanter
    pub fn has_frisky_canter(&self) -> bool {
        self.frisky_canter
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_FriskyCanter.OnStateEnter
    pub fn enter(&mut self, env: &mut (impl LivestockFsmEnv + BaseStateEnv)) -> Status {
        self.wander_to = None;
        self.canter_timeout.set(time(env), self.max_duration);
        let m = self.mover.clone();
        let s = env.move_to_target_enter(&m, &mut |e| self.get_move_destination(e));
        if s == Status::FAILURE {
            return s;
        }
        env.set_frisky(true);
        s
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_FriskyCanter.OnStateUpdate
    pub fn update(&mut self, env: &mut (impl LivestockFsmEnv + BaseStateEnv), _dt: f32) -> Status {
        if self.canter_timeout.get(time(env)) <= 0.0 {
            return Status::SUCCESS;
        }
        let m = self.mover.clone();
        env.move_to_target_update(&m, &mut |e| self.get_move_destination(e))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_FriskyCanter.OnStateExit
    pub fn exit(&mut self, env: &mut (impl LivestockFsmEnv + BaseStateEnv)) {
        env.set_frisky(false);
        env.move_to_target_exit(&self.mover);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_FriskyCanter.GetMoveDestination
    /// The nav-space destination; None = false.
    pub fn get_move_destination(&mut self, env: &mut impl LivestockFsmEnv) -> Option<V3> {
        let player = env.nearby_trusted_player();
        let target = match player {
            Some(p) => Some(env.entity_position(p)),
            None => env.find_target_position(),
        };
        if let Some(t) = target {
            let v = normalize_xz(sub(env.position(), t));
            let to = if math::sqr_magnitude(v) < 0.001 { t } else { add(t, geo::scale(v, self.standoff)) };
            if let Some(hit) = env.sample_position(to, 3.0)
                && env.agent_can_reach(hit)
            {
                return Some(env.world_to_nav(hit));
            }
        }
        if self.wander_to.is_none() {
            let site = "LivestockAnimalFSM+State_FriskyCanter.GetMoveDestination";
            let dir = yaw(env.draw_range(site, 0.0, 360.0), [0.0, 0.0, 1.0]);
            let dist = env.draw_range(site, self.wander_range[0], self.wander_range[1]);
            let to = add(env.position(), geo::scale(dir, dist));
            self.wander_to = Some(env.sample_position(to, 5.0)?);
        }
        let w = self.wander_to?;
        Some(env.world_to_nav(w))
    }
}

/// `State_HerdFlee` over its `State_Flee` base.
#[derive(Debug, Clone, PartialEq)]
pub struct HerdFlee {
    pub base: Flee,
    pub keep_running_within: f32,
    pub max_persistence: f32,
    pub startle_distance: f32,
    pub ran: bool,
    pub fleeing_for: TimeSince,
    pub authored_distance: f32,
    pub authored_desired_distance: f32,
    pub shortened: bool,
}

impl HerdFlee {
    pub fn new(base: Flee) -> Self {
        Self {
            base,
            keep_running_within: 12.0,
            max_persistence: 20.0,
            startle_distance: 6.0,
            ran: false,
            fleeing_for: TimeSince::default(),
            authored_distance: 0.0,
            authored_desired_distance: 0.0,
            shortened: false,
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_HerdFlee.OnStateEnter
    pub fn enter(&mut self, env: &mut (impl LivestockFsmEnv + BaseStateEnv)) -> Status {
        self.fleeing_for.set(time(env), 0.0);
        self.shortened = env.take_startle();
        if self.shortened {
            self.authored_distance = self.base.distance;
            self.authored_desired_distance = self.base.desired_distance;
            self.base.distance = self.startle_distance;
            self.base.desired_distance = self.startle_distance;
        }
        let s = env.flee_enter(&mut self.base);
        self.ran = s != Status::SUCCESS;
        s
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_HerdFlee.OnStateUpdate
    pub fn update(&mut self, env: &mut (impl LivestockFsmEnv + BaseStateEnv), dt: f32) -> Status {
        let s = env.flee_update(&mut self.base, dt);
        if s != Status::SUCCESS {
            return s;
        }
        if self.keep_running_within > 0.0
            && self.fleeing_for.get(time(env)) < self.max_persistence
            && let Some(t) = env.find_target_position()
            && math::distance(env.position(), t) <= self.keep_running_within
        {
            return env.flee_move_away_from_target(&mut self.base);
        }
        s
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_HerdFlee.OnStateExit
    pub fn exit(&mut self, env: &mut (impl LivestockFsmEnv + BaseStateEnv)) {
        if self.ran {
            env.clear_spook();
        }
        if self.shortened {
            self.base.distance = self.authored_distance;
            self.base.desired_distance = self.authored_desired_distance;
            self.shortened = false;
        }
        env.flee_exit(&mut self.base);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_HerdFlee.GetFleeDirection
    pub fn get_flee_direction(&mut self, env: &mut (impl LivestockFsmEnv + BaseStateEnv), pos_ns: V3, target: V3) -> V3 {
        if let Some(heading) = env.try_get_herd_flee_heading() {
            env.publish_herd_flee_heading(heading);
            return Self::to_nav_space(env, heading);
        }
        if let Some(centroid) = env.try_get_herd_centroid() {
            let d = sub(centroid, target);
            let heading = [d[0], 0.0, d[2]];
            if math::sqr_magnitude(heading) > 1e-6 {
                env.publish_herd_flee_heading(heading);
                return Self::to_nav_space(env, heading);
            }
        }
        let away = sub(env.position(), target);
        env.publish_herd_flee_heading(away);
        env.flee_direction(&mut self.base, pos_ns, target)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_HerdFlee.ToNavSpace
    pub fn to_nav_space(env: &mut impl LivestockFsmEnv, heading: V3) -> V3 {
        let p = env.position();
        let a = env.world_to_nav(add(p, heading));
        let b = env.world_to_nav(p);
        math::normalize_xz(sub(a, b))
    }
}
