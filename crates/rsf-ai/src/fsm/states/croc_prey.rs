//! What a crocodile does with its food and with a player on a foundation: `State_BringFoodBackToWater`,
//! `State_MoveToBreakFoundation`, `State_CrocBreakFoundation`.

use super::attack::{AttackWithTracking, CombatEnv};
use super::gait;
use super::hunt_env::HuntEnv;
use super::movers::GoBackToWater;
use crate::agent::{DestParams, GROUND_LAYER_MASK, rotation};
use crate::fsm::Status;
use crate::math::{self, V3};

pub trait PreyEnv: HuntEnv {
    /// `food is BaseCorpse`, then `NpcFoodManager.Instance.Remove(corpse)`.
    fn take_corpse(&mut self, food: u64) -> bool;
    /// `corpse.IsValid() && !corpse.IsDead()`.
    fn corpse_lasts(&mut self, corpse: u64) -> bool;
    /// `corpse`'s `Reserved3`, with `SendNetworkUpdate`; nothing when it is gone.
    fn set_corpse_dragged(&mut self, corpse: u64, on: bool);
    /// `Senses.FindTarget` as a non-NPC player.
    fn find_player(&mut self) -> Option<u64>;
    /// `FindNearestTwigFoundationOnTargetBuilding(Agent, player, null)`'s `ClosestPoint(transform.position)`.
    fn twig_foundation_point(&mut self, player: u64) -> Option<V3>;
    /// `GamePhysics.Trace(new Ray(from, to - from), 0, …, |to - from|, mask)`.
    fn trace_blocked(&mut self, from: V3, to: V3, mask: i32) -> bool;
    /// `Owner.bounds.extents.y`.
    fn owner_extents_y(&mut self) -> f32;
    /// `BaseEntity.CenterPoint()`.
    fn center_point(&mut self, id: u64) -> V3;
}

/// `State_BringFoodBackToWater`.
#[derive(Debug, Clone, PartialEq)]
pub struct BringFood {
    pub back: GoBackToWater,
    /// The corpse its fixed-time action drags along (the host's: each fixed step while it is set).
    pub corpse: Option<u64>,
}

impl BringFood {
    /// port: Rust.Ai.Gen2.State_BringFoodBackToWater.OnStateEnter
    pub fn enter(&mut self, env: &mut impl PreyEnv, entity: Option<u64>) -> Status {
        let Some(food) = env.find_food() else { return Status::FAILURE };
        if !env.take_corpse(food) {
            return Status::FAILURE;
        }
        let to = math::normalize_xz(math::sub(env.entity_position(food), env.position()));
        env.set_rotation(rotation::look_rotation_native(to));
        self.corpse = Some(food);
        env.set_corpse_dragged(food, true);
        self.back.enter(env, entity)
    }

    /// port: Rust.Ai.Gen2.State_BringFoodBackToWater.OnStateUpdate
    pub fn update(&mut self, env: &mut impl PreyEnv) -> Status {
        if !self.corpse.is_some_and(|c| env.corpse_lasts(c)) {
            return Status::FAILURE;
        }
        self.back.update(env)
    }

    /// port: Rust.Ai.Gen2.State_BringFoodBackToWater.OnStateExit
    pub fn exit(&mut self, env: &mut impl PreyEnv) {
        self.back.exit(env);
        if let Some(c) = self.corpse.take() {
            env.set_corpse_dragged(c, false);
        }
    }
}

/// port: Rust.Ai.Gen2.State_BringFoodBackToWater.OnStateFixedUpdate
/// Where the rigidbody moves to, both velocities zero.
pub fn dragged_position(owner: V3, forward: V3, up: V3) -> V3 {
    math::add(math::add(owner, math::scale(forward, 1.6)), math::scale(up, 0.6))
}

/// port: Rust.Ai.Gen2.State_MoveToBreakFoundation.FindReachableLocation
fn reachable_location(env: &mut impl PreyEnv, player: u64) -> Option<V3> {
    let at = env.entity_position(player);
    if math::distance(env.position(), at) > 50.0 {
        return None;
    }
    if let Some(p) = env.twig_foundation_point(player).and_then(|p| env.sample_position(p, 10.0)) {
        return Some(p);
    }
    env.sample_position(at, 3.0)
}

/// port: Rust.Ai.Gen2.State_MoveToBreakFoundation.OnStateEnter
pub fn move_to_foundation_enter(env: &mut impl PreyEnv) -> Status {
    let Some(player) = env.find_player() else { return Status::FAILURE };
    let Some(to) = reachable_location(env, player) else { return Status::FAILURE };
    let eye = math::add(to, [0.0, env.owner_extents_y(), 0.0]);
    let center = env.center_point(player);
    if env.trace_blocked(eye, center, GROUND_LAYER_MASK) {
        return Status::FAILURE;
    }
    let run = DestParams { gait: Some(gait::RUN), ..DestParams::default() };
    if env.set_destination(to, true, run) { Status::NONE } else { Status::FAILURE }
}

/// port: Rust.Ai.Gen2.State_MoveToBreakFoundation.OnStateUpdate
pub fn move_to_foundation_update(env: &mut impl PreyEnv) -> Status {
    if env.has_path() { Status::NONE } else { Status::SUCCESS }
}

/// `State_CrocBreakFoundation.DoDamage`'s own half.
pub trait BreakEnv: CombatEnv {
    /// `FindNearestTwigFoundationOnTargetBuilding(Agent, player, null)?.Kill(Gib)`; false: none.
    fn break_twig_foundation(&mut self) -> bool;
}

/// port: Rust.Ai.Gen2.State_CrocBreakFoundation.DoDamage
pub fn break_foundation(a: &AttackWithTracking, e: &mut impl BreakEnv) {
    let Some(t) = e.find_target() else { return };
    if e.non_npc_player(t) && !e.break_twig_foundation() {
        a.do_damage(e);
    }
}
