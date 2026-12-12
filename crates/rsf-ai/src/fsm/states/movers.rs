//! `State_MoveToTarget` / `State_Flee` subclasses over [`HuntEnv`]: `State_Observe`,
//! `State_FleeToHide`, `State_GoBackToWater`, and the free-standing `State_TryAmbushUnderwater`.
//! Each takes the payload's entity on enter (`TrySetTarget`, base `OnStateEnter`).

use super::gait;
use super::hunt_env::HuntEnv;
use crate::animal::chase::{Flee, MoveToTarget};
use crate::animal::eqs::{sample_navigable, sort_by_score_desc};
use crate::fsm::Status;
use crate::math::{self, V3};
use rsf_unity::arr::{arr4, rotate};

/// A plain `State_MoveToTarget` (no `State_AnimalChase` overrides).
pub fn plain(gait: i32) -> MoveToTarget {
    MoveToTarget { gait, off_navmesh_radius: None, ..MoveToTarget::default() }
}

/// port: Rust.Ai.Gen2.State_MoveToTarget.GetMoveDestination
pub fn target_destination(env: &mut impl HuntEnv) -> Option<V3> {
    env.find_target_position()
}

/// `State_MoveToTarget.OnStateEnter`'s `TrySetTarget(payload.entity)`.
pub fn take_payload(env: &mut impl HuntEnv, entity: Option<u64>) {
    if let Some(e) = entity {
        env.try_set_target(e);
    }
}

/// `State_Observe`.
#[derive(Debug, Clone, PartialEq)]
pub struct Observe {
    pub base: MoveToTarget,
    pub start: f64,
}

impl Observe {
    /// port: Rust.Ai.Gen2.State_Observe.OnStateEnter
    pub fn enter(&mut self, env: &mut impl HuntEnv, entity: Option<u64>) -> Status {
        take_payload(env, entity);
        let s = self.base.enter_to(env, target_destination);
        if s == Status::FAILURE {
            return s;
        }
        self.base.succeed_at_destination = false;
        self.base.stop_at_destination = false;
        env.set_deceleration(0.1);
        env.set_gait(gait::SNEAK);
        self.start = env.now();
        env.set_current_deviation(2.0);
        s
    }

    /// port: Rust.Ai.Gen2.State_Observe.OnStateUpdate
    pub fn update(&mut self, env: &mut impl HuntEnv) -> Status {
        if env.now() - self.start > 6.0 {
            env.set_agent_speed(0.2);
        }
        self.base.update_to(env, target_destination)
    }

    pub fn exit(&mut self, env: &mut impl HuntEnv) {
        self.base.exit(env);
    }
}

/// `State_FleeToHide`.
#[derive(Debug, Clone, PartialEq)]
pub struct FleeToHide {
    pub flee: Flee,
    pub clockwise: bool,
}

/// `State_FleeToHide.HitDuringChargeKey`.
pub const HIT_DURING_CHARGE: &str = "HitDuringCharge";

impl FleeToHide {
    /// port: Rust.Ai.Gen2.State_FleeToHide.OnStateEnter
    pub fn enter(&mut self, env: &mut impl HuntEnv) -> Status {
        env.blackboard_remove(HIT_DURING_CHARGE);
        let Some(t) = env.find_target_position() else { return Status::SUCCESS };
        let rhs = math::normalize_xz(math::sub(t, env.position()));
        self.clockwise = math::dot(env.right(), rhs) > 0.0;
        env.blackboard_remove("HitByFire");
        let cw = self.clockwise;
        self.flee.enter_with(env, |f, e| move_to_hide(f, e, cw))
    }

    pub fn update(&mut self, env: &mut impl HuntEnv) -> Status {
        let cw = self.clockwise;
        self.flee.update_with(env, |f, e| move_to_hide(f, e, cw))
    }

    pub fn exit(&mut self, env: &mut impl HuntEnv) {
        self.flee.exit(env);
    }
}

/// port: Rust.Ai.Gen2.State_FleeToHide.MoveAwayFromTarget
fn move_to_hide(f: &mut Flee, env: &mut impl HuntEnv, clockwise: bool) -> Status {
    let Some(t) = env.find_target_position() else { return Status::SUCCESS };
    let pos = env.position();
    let dist = math::magnitude(math::sub(pos, t));
    let mut dir = env.forward();
    let mut deg = 15.0f32;
    if dist > 6.0 {
        dir = math::normalize_xz(math::sub(pos, t));
        deg = 55.0;
    }
    let q = arr4(rsf_unity::unity::angle_axis(deg * if clockwise { 1.0 } else { -1.0 }, rsf_physics::v3(0.0, 1.0, 0.0)));
    let dir = rotate(q, dir);
    let next = env.nav_position();
    let (points, connected) = sample_navigable(env, next, f.distance, f.distance, 8);
    let mut scored: Vec<(V3, f32)> = points.into_iter().map(|p| (p, math::dot(dir, math::normalize_xz(math::sub(p, next))))).collect();
    sort_by_score_desc(&mut scored);
    for (p, _) in scored {
        let dest = if connected {
            p
        } else {
            match env.sample_position(p, 10.0) {
                Some(h) => h,
                None => continue,
            }
        };
        let d = crate::agent::DestParams { gait: Some(f.gait), ..Default::default() };
        if (env.can_swim() || !env.in_water(dest)) && env.set_destination(dest, false, d) {
            return Status::NONE;
        }
    }
    Status::FAILURE
}

/// `State_GoBackToWater`.
#[derive(Debug, Clone, PartialEq)]
pub struct GoBackToWater {
    pub base: MoveToTarget,
    pub nearest: V3,
}

impl GoBackToWater {
    /// port: Rust.Ai.Gen2.State_GoBackToWater.OnStateEnter
    pub fn enter(&mut self, env: &mut impl HuntEnv, entity: Option<u64>) -> Status {
        if env.swimming() {
            return Status::SUCCESS;
        }
        let pos = env.position();
        let (dir, dist) = env.coarse_vector_to_shore(pos);
        let v = [dir[0] * dist, dir[1] * dist, dir[2] * dist];
        let n = math::normalized(v);
        let k = math::magnitude(v) + 10.0;
        let mut p = math::add(pos, [n[0] * k, n[1] * k, n[2] * k]);
        p[1] = env.terrain_height(p);
        let (points, connected) = sample_navigable(env, p, 10.0, 10.0, 8);
        let points = env.shuffled(points.clone()).unwrap_or(points);
        self.nearest = p;
        for c in points {
            let dest = if connected {
                c
            } else {
                match env.sample_position(c, 10.0) {
                    Some(h) => h,
                    None => continue,
                }
            };
            if env.in_water(dest) {
                self.nearest = dest;
                break;
            }
        }
        take_payload(env, entity);
        let d = self.nearest;
        self.base.enter_to(env, |_| Some(d))
    }

    /// port: Rust.Ai.Gen2.State_GoBackToWater.GetMoveDestination
    pub fn destination(&self) -> Option<V3> {
        Some(self.nearest)
    }

    pub fn update(&mut self, env: &mut impl HuntEnv) -> Status {
        let d = self.destination();
        self.base.update_to(env, |_| d)
    }

    pub fn exit(&mut self, env: &mut impl HuntEnv) {
        self.base.exit(env);
    }
}

/// `State_TryAmbushUnderwater`.
#[derive(Debug, Clone, PartialEq)]
pub struct TryAmbushUnderwater {
    pub distance: [f32; 2],
    pub max_from_dive: f32,
    pub dive: V3,
}

impl Default for TryAmbushUnderwater {
    fn default() -> Self {
        Self { distance: [10.0, 20.0], max_from_dive: 50.0, dive: [0.0; 3] }
    }
}

/// `State_TryAmbushUnderwater.desiredDepth`.
const DESIRED_DEPTH: f32 = 3.0;

impl TryAmbushUnderwater {
    /// port: Rust.Ai.Gen2.State_TryAmbushUnderwater.OnStateEnter
    pub fn enter(&mut self, env: &mut impl HuntEnv) -> Status {
        self.dive = env.position();
        self.find_new(env)
    }

    /// port: Rust.Ai.Gen2.State_TryAmbushUnderwater.OnStateUpdate
    pub fn update(&mut self, env: &mut impl HuntEnv) -> Status {
        if !env.has_path() { self.find_new(env) } else { Status::NONE }
    }

    /// port: Rust.Ai.Gen2.State_TryAmbushUnderwater.OnStateExit
    pub fn exit(&mut self, env: &mut impl HuntEnv) {
        env.reset_path();
        env.reset_swim_depth();
    }

    /// port: Rust.Ai.Gen2.State_TryAmbushUnderwater.FindNewUnderwaterWaitingPosition
    fn find_new(&mut self, env: &mut impl HuntEnv) -> Status {
        let next = env.nav_position();
        let r = env.draw_range("State_TryAmbushUnderwater.FindNewUnderwaterWaitingPosition", self.distance[0], self.distance[1]);
        let (mut points, connected) = sample_navigable(env, next, r, r, 8);
        if math::distance(self.dive, env.position()) > self.max_from_dive {
            let to = math::normalized(math::sub(self.dive, next));
            let mut scored: Vec<(V3, f32)> = points.iter().map(|&p| (p, math::dot(to, math::normalize_xz(math::sub(p, next))))).collect();
            sort_by_score_desc(&mut scored);
            // Eqs.PooledScoreList.Reorder
            points = scored.into_iter().map(|(p, _)| p).collect();
        } else {
            points = env.shuffled(points.clone()).unwrap_or(points);
        }
        for p in points {
            let dest = if connected {
                p
            } else {
                match env.sample_position(p, 10.0) {
                    Some(h) => h,
                    None => continue,
                }
            };
            if env.in_water(dest) {
                let g = if !env.swimming() { gait::RUN } else { gait::SNEAK };
                if env.set_destination_swim(dest, true, g, DESIRED_DEPTH) {
                    return Status::NONE;
                }
            }
        }
        Status::FAILURE
    }
}
