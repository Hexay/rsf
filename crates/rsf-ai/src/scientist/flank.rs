//! `State_Flank` with `NPCFlankSpot`: a spot 15 m beside the target, reached another way than the straight one, and
//! from there at the target.

use super::Voiceline;
use super::target::TargetEnv;
use crate::agent::NavPath;
use crate::animal::env::Gait;
use crate::fsm::Status;
use crate::math::{self, V3};
use rsf_unity::arr;
use rsf_unity::unity::euler;

/// `RustNavMeshAgent.Speeds.Sneak`.
const SNEAK: Gait = 0;
const WIDTH: f32 = 15.0;
const SAMPLE_RADIUS: f32 = 3.5;
const MIN_ANGLE: f32 = 30.0;
const MAX_SIMILARITY: f32 = 0.25;
/// `NPCFlankSpot.sampleRotations`.
const TURNS: [f32; 4] = [90.0, -90.0, 45.0, -45.0];

#[derive(Debug, Clone, Default)]
pub struct Flank {
    pub speed: Gait,
    /// The way from the spot to the target, until the guard takes it.
    pub to_enemy: Option<NavPath>,
}

impl Flank {
    /// port: Rust.Ai.Gen2.State_Flank.OnStateEnter
    pub fn enter(&mut self, env: &mut impl TargetEnv) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_Flank.OnStateEnter");
        let Some(lkp) = env.target_lkp(false, true, true) else { return Status::FAILURE };
        let at = env.world_to_nav(lkp);
        let Some(enemy) = env.sample_position(at, 3.5) else { return Status::FAILURE };
        let Some(direct) = env.calculate_path(enemy).filter(|p| p.complete) else { return Status::FAILURE };
        let Some((to_flank, to_enemy)) = find(env, enemy, &direct) else { return Status::FAILURE };
        if !env.set_path(to_flank) {
            return Status::FAILURE;
        }
        if self.speed == SNEAK {
            env.set_crouching(true);
        }
        let speed = env.gait_speed(self.speed);
        env.set_agent_speed(speed);
        self.to_enemy = Some(to_enemy);
        env.bark(Voiceline::Flank);
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_Flank.OnStateUpdate
    pub fn update(&mut self, env: &mut impl TargetEnv) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_Flank.OnStateUpdate");
        if env.has_path() {
            return Status::NONE;
        }
        let Some(to_enemy) = self.to_enemy.take() else { return Status::SUCCESS };
        // vanilla's guard stands at the spot with this path: arriving zeroed its speed and nothing sets it again
        if env.find_target().is_some() && env.set_path(to_enemy) { Status::NONE } else { Status::FAILURE }
    }

    /// port: Rust.Ai.Gen2.State_Flank.OnStateExit
    pub fn exit(env: &mut impl TargetEnv) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_Flank.OnStateExit");
        env.set_crouching(false);
        env.reset_path();
    }
}

/// What [`find`] asks of the agent (nav space).
pub trait Ways {
    fn next(&mut self) -> V3;
    fn sample(&mut self, p: V3, max: f32) -> Option<V3>;
    fn path_to(&mut self, to: V3) -> Option<NavPath>;
    fn path_between(&mut self, from: V3, to: V3) -> Option<NavPath>;
    /// `Agent.Raycast(from, to, out _)`.
    fn blocked(&mut self, from: V3, to: V3) -> bool;
}

impl<T: TargetEnv> Ways for T {
    fn next(&mut self) -> V3 {
        self.nav_position()
    }
    fn sample(&mut self, p: V3, max: f32) -> Option<V3> {
        self.sample_position(p, max)
    }
    fn path_to(&mut self, to: V3) -> Option<NavPath> {
        self.calculate_path(to)
    }
    fn path_between(&mut self, from: V3, to: V3) -> Option<NavPath> {
        self.calculate_path_between(from, to)
    }
    fn blocked(&mut self, from: V3, to: V3) -> bool {
        self.nav_ray_blocked(from, to)
    }
}

/// port: Rust.Ai.Gen2.NPCFlankSpot.Find
/// The way to the spot and the way on to the enemy; where the two pass within 2 m, the guard turns off there.
pub fn find(env: &mut impl Ways, enemy: V3, direct: &NavPath) -> Option<(NavPath, NavPath)> {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.NPCFlankSpot.Find");
    let straight = arrival(direct)?;
    let other_side = |p: &NavPath| arrival(p).is_some_and(|a| arr::angle(straight, a) >= MIN_ANGLE);
    let beside = math::normalize_xz(math::sub(enemy, env.next())).map(|x| x * WIDTH);
    for turn in TURNS {
        let offset = arr::rotate(arr::arr4(euler(arr::vec3([0.0, turn, 0.0]))), beside);
        let Some(spot) = env.sample(math::add(enemy, offset), SAMPLE_RADIUS) else { continue };
        let Some(to_enemy) = env.path_between(spot, enemy).filter(|p| p.complete && other_side(p)) else { continue };
        let Some(to_flank) = env.path_to(spot).filter(|p| p.complete) else { continue };
        if initial_similarity(direct, &to_flank) > MAX_SIMILARITY || to_flank.corners.len() < 2 {
            continue;
        }
        let Some(turn_off) = turn_off(env, &to_flank, &to_enemy) else { return Some((to_flank, to_enemy)) };
        let to_enemy = env.path_between(turn_off, enemy).filter(|p| p.complete && other_side(p))?;
        let to_flank = env.path_to(turn_off).filter(|p| p.complete)?;
        return Some((to_flank, to_enemy));
    }
    None
}

/// The first corner on the way to the spot from where the way on is within 2 m and open.
fn turn_off(env: &mut impl Ways, to_flank: &NavPath, to_enemy: &NavPath) -> Option<V3> {
    let before_spot = &to_flank.corners[..to_flank.corners.len() - 1];
    let on = &to_enemy.corners[1..];
    before_spot.iter().copied().find(|&a| on.iter().rev().any(|&b| math::distance(a, b) < 2.0 && !env.blocked(a, b)))
}

/// The direction of a path's last leg; `None` = it has none.
fn arrival(p: &NavPath) -> Option<V3> {
    let [.., a, b] = p.corners[..] else { return None };
    Some(math::normalize_xz(math::sub(b, a)))
}

/// port: Rust.Ai.Gen2.State_Flank.ComputePathsInitialSimilarity
/// How much of the shorter path both share from the start.
pub fn initial_similarity(a: &NavPath, b: &NavPath) -> f32 {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.State_Flank.ComputePathsInitialSimilarity");
    let legs = a.corners.windows(2).zip(b.corners.windows(2));
    let shared = legs.take_while(|(x, y)| arr::eq(x[0], y[0]) && arr::eq(x[1], y[1]));
    shared.fold(0.0, |sum, (x, _)| sum + math::distance(x[0], x[1])) / a.length().min(b.length())
}
