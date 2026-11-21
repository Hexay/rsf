//! `State_MoveToLastReachablePointNearTarget`: a `State_MoveToTarget` to a navmesh spot the
//! animal can leap at its (unreachable) target from.

use super::gait;
use super::hunt_env::HuntEnv;
use super::movers::take_payload;
use crate::animal::chase::MoveToTarget;
use crate::fsm::Status;
use crate::math::{self, V3};
use crate::sense::lock::LockHandle;

const MAX_HORIZONTAL_DIST: f32 = 7.0;
const PROJECT_SAMPLE_RADIUS: f32 = 2.0;
const MAX_VERTICAL_DIST: f32 = 2.7;
const TRACE_VERTICAL_OFFSET: f32 = 1.0;

#[derive(Debug, Clone, PartialEq)]
pub struct MoveToLastReachable {
    pub base: MoveToTarget,
    pub destination: V3,
    pub lock: Option<LockHandle>,
}

fn up(p: V3) -> V3 {
    [p[0], p[1] + TRACE_VERTICAL_OFFSET, p[2]]
}

/// port: Rust.Ai.Gen2.State_MoveToLastReachablePointNearTarget.CanJumpFromPosToPos
pub fn can_jump_from_pos_to_pos(env: &mut impl HuntEnv, from: V3, target: V3) -> bool {
    if (target[1] - from[1]).abs() > MAX_VERTICAL_DIST {
        return false;
    }
    if math::distance(from, target) > MAX_HORIZONTAL_DIST {
        return false;
    }
    env.can_see(up(from), up(target))
}

/// port: Rust.Ai.Gen2.State_MoveToLastReachablePointNearTarget.IsJumpSpot
fn is_jump_spot(env: &mut impl HuntEnv, spot: V3, target: V3) -> bool {
    can_jump_from_pos_to_pos(env, spot, target) && env.can_reach(spot)
}

/// `NavVector3.MoveTowards`.
// TODO(exact): NavVector3.MoveTowards has no rsf-unity port; Vector3.MoveTowards' managed form assumed
fn move_towards(cur: V3, to: V3, max: f32) -> V3 {
    let d = math::sub(to, cur);
    let sq = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    if sq == 0.0 || (max >= 0.0 && sq <= max * max) {
        return to;
    }
    let n = sq.sqrt();
    [cur[0] + d[0] / n * max, cur[1] + d[1] / n * max, cur[2] + d[2] / n * max]
}

impl MoveToLastReachable {
    /// port: Rust.Ai.Gen2.State_MoveToLastReachablePointNearTarget.OnStateEnter
    pub fn enter(&mut self, env: &mut impl HuntEnv, entity: Option<u64>) -> Status {
        let Some(d) = self.find_reachable_location(env) else { return Status::FAILURE };
        self.destination = d;
        self.lock = env.lock_target();
        env.set_deceleration(6.0);
        take_payload(env, entity);
        self.base.enter_to(env, |_| Some(d))
    }

    /// port: Rust.Ai.Gen2.State_MoveToLastReachablePointNearTarget.FindReachableLocation
    fn find_reachable_location(&self, env: &mut impl HuntEnv) -> Option<V3> {
        let t = env.find_target()?;
        if env.player_mounted(t)? {
            return None;
        }
        let pos = env.entity_position(t);
        if math::distance(env.position(), pos) > 50.0 {
            return None;
        }
        let path = env.last_valid_path();
        let mut found = None;
        if let Some(&last) = path.last()
            && math::distance(last, pos) <= MAX_HORIZONTAL_DIST
            && let Some(h) = env.sample_position(last, PROJECT_SAMPLE_RADIUS)
            && is_jump_spot(env, h, pos)
        {
            found = Some(h);
        }
        if found.is_none()
            && let Some(h) = env.sample_position(pos, PROJECT_SAMPLE_RADIUS)
            && is_jump_spot(env, h, pos)
        {
            found = Some(h);
        }
        if found.is_none()
            && let Some(&last) = path.last()
        {
            let mut p = last;
            let mut left = 3.0f32;
            let mut i = path.len() - 1;
            while i > 0 && left > 0.0 {
                let d = math::distance(path[i], path[i - 1]);
                if d >= left {
                    p = move_towards(path[i], path[i - 1], left);
                    left = 0.0;
                } else {
                    p = path[i - 1];
                    left -= d;
                }
                i -= 1;
            }
            if let Some(h) = env.sample_position(p, PROJECT_SAMPLE_RADIUS)
                && is_jump_spot(env, h, pos)
            {
                found = Some(h);
            }
        }
        if found.is_none() {
            let d = math::sub(env.position(), pos);
            let mut dir = math::normalized([d[0], 0.0, d[2]]);
            if math::sqr_magnitude(dir) < 0.01 {
                let f = env.forward();
                dir = [-f[0], -f[1], -f[2]];
            }
            let probe = math::add(pos, [dir[0] * 4.5, dir[1] * 4.5, dir[2] * 4.5]);
            if let Some(h) = env.sample_position(probe, PROJECT_SAMPLE_RADIUS)
                && is_jump_spot(env, h, pos)
            {
                found = Some(h);
            }
        }
        found
    }

    /// port: Rust.Ai.Gen2.State_MoveToLastReachablePointNearTarget.GetMoveDestination
    pub fn move_destination(&self) -> Option<V3> {
        Some(self.destination)
    }

    /// port: Rust.Ai.Gen2.State_MoveToLastReachablePointNearTarget.OnStateUpdate
    pub fn update(&mut self, env: &mut impl HuntEnv) -> Status {
        if env.target_is_near_fire() {
            let ratio = math::remap_clamped(math::distance(env.position(), self.destination), 4.0, 16.0, 0.0, 1.0);
            env.set_speed_ratio(ratio, gait::SNEAK, gait::JOG);
        } else {
            env.set_gait(self.base.gait);
        }
        let d = self.move_destination();
        self.base.update_to(env, |_| d)
    }

    /// port: Rust.Ai.Gen2.State_MoveToLastReachablePointNearTarget.OnStateExit
    pub fn exit(&mut self, env: &mut impl HuntEnv) {
        self.base.exit(env);
        env.unlock_target(&mut self.lock);
        env.reset_deceleration();
    }
}
