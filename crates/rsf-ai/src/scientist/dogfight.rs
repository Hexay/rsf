//! `State_DogFight`: short strafes left and right of a target in sight while the shooting component
//! fires.

use super::target::TargetEnv;
use crate::animal::eqs::{sample_navigable, sort_by_score_desc};
use crate::fsm::Status;
use crate::math::{self, V3};
use rsf_unity::arr::{arr4, cross};
use rsf_unity::unity::angle_axis;

const SITE: &str = "State_DogFight.CalculatePathDestination";
/// `RustNavMeshAgent.Speeds.Walk` / `.Sprint`.
const WALK: i32 = 1;
const SPRINT: i32 = 4;
const UP: V3 = [0.0, 1.0, 0.0];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DogFight {
    pub should_go_right_next: bool,
}

impl DogFight {
    /// port: Rust.Ai.Gen2.State_DogFight.OnStateEnter
    pub fn enter(&mut self, env: &mut impl TargetEnv) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_DogFight.OnStateEnter");
        if !self.calculate_path_destination(env) {
            return Status::FAILURE;
        }
        self.should_go_right_next = env.draw_value("State_DogFight.OnStateEnter") > 0.5;
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_DogFight.OnStateUpdate
    pub fn update(&mut self, env: &mut impl TargetEnv) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_DogFight.OnStateUpdate");
        if env.has_path() || self.calculate_path_destination(env) { Status::NONE } else { Status::FAILURE }
    }

    /// port: Rust.Ai.Gen2.State_DogFight.OnStateExit
    pub fn exit(&mut self, env: &mut impl TargetEnv) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_DogFight.OnStateExit");
        env.reset_path();
    }

    /// port: Rust.Ai.Gen2.State_DogFight.CalculatePathDestination
    /// false = its `Failure`.
    fn calculate_path_destination(&mut self, env: &mut impl TargetEnv) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_DogFight.CalculatePathDestination");
        let Some(target) = env.find_target().and_then(|t| env.entity_position(t)) else { return false };
        let position = env.owner_position();
        let toward = math::normalized(math::sub(target, position));
        let side = math::normalized(if self.should_go_right_next { cross(toward, UP) } else { cross(UP, toward) });
        self.should_go_right_next = !self.should_go_right_next;
        let turn = env.draw_range(SITE, -50.0, 50.0);
        let direction = math::rotate(arr4(angle_axis(turn, rsf_physics::Vec3::UP)), side);
        let (dist, gait) = if env.draw_value(SITE) > 0.95 && math::distance(target, position) > 8.0 {
            (env.draw_range(SITE, 3.0, 4.0), SPRINT)
        } else {
            (env.draw_range(SITE, 1.0, 2.0), WALK)
        };
        let next = env.nav_position();
        let wanted = env.world_to_nav_dir(direction);
        let (points, connected) = sample_navigable(env, next, dist, dist, 8);
        let score = |p: V3| math::remap_clamped(math::dot(wanted, math::normalize_xz(math::sub(p, next))), -1.0, 1.0, 0.0, 1.0);
        let mut scored: Vec<(V3, f32)> = points.into_iter().map(|p| (p, score(p))).collect();
        sort_by_score_desc(&mut scored);
        for (p, _) in scored {
            let dest = if connected { Some(p) } else { env.sample_position(p, 3.5) };
            let Some(dest) = dest else { continue };
            let world = env.nav_to_world(dest);
            if !env.in_water(world) && env.set_destination(dest, false, gait) {
                return true;
            }
        }
        false
    }
}
