//! `State_ApproachFood` (a `State_MoveToTarget` to the food) and `State_EatFood`.

use super::hunt_env::{FoodKind, HuntEnv};
use super::movers::take_payload;
use crate::agent::rotation;
use crate::animal::chase::MoveToTarget;
use crate::animal::env::MontageId;
use crate::fsm::Status;
use crate::math::{self, V3};
use crate::montage::Clip;

/// `State_ApproachFood.TriedToApproachUnreachableFood`.
pub const TRIED_UNREACHABLE_FOOD: &str = "TriedToApproachUnreachableFood";

#[derive(Debug, Clone, PartialEq)]
pub struct ApproachFood {
    pub base: MoveToTarget,
}

/// port: Rust.Ai.Gen2.State_ApproachFood.GetMoveDestination
fn food_destination(env: &mut impl HuntEnv) -> Option<V3> {
    let f = env.find_food()?;
    Some(env.entity_position(f))
}

impl ApproachFood {
    /// port: Rust.Ai.Gen2.State_ApproachFood.OnStateEnter
    pub fn enter(&mut self, env: &mut impl HuntEnv, entity: Option<u64>) -> Status {
        let Some(food) = env.find_food() else { return Status::FAILURE };
        let at = env.entity_position(food);
        if env.water_factor(food) > 0.0 || !env.can_reach(at) {
            env.blackboard_add(TRIED_UNREACHABLE_FOOD);
            env.ignore_food(food);
            return Status::FAILURE;
        }
        take_payload(env, entity);
        self.base.enter_to(env, food_destination)
    }

    pub fn update(&mut self, env: &mut impl HuntEnv) -> Status {
        self.base.update_to(env, food_destination)
    }

    pub fn exit(&mut self, env: &mut impl HuntEnv) {
        self.base.exit(env);
    }
}

/// `State_EatFood`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EatFood {
    /// `Animation` (None: vanilla's state never plays, so every update bites).
    pub clip: Option<Clip>,
    pub anim: Option<MontageId>,
}

const DAMAGE_TO_CORPSES_PER_LOOP: f32 = 2.5;
const TIME_TO_FORGET_SIGHTING_WHILE_EATING: f32 = 5.0;

impl EatFood {
    fn play(&mut self, env: &mut impl HuntEnv) {
        self.anim = self.clip.clone().map(|c| env.play_montage(&c, 1.0, true));
    }

    fn restart(&mut self, env: &mut impl HuntEnv) {
        if let Some(a) = self.anim.take() {
            env.stop_montage(a, false);
        }
        self.play(env);
    }

    /// port: Rust.Ai.Gen2.State_EatFood.OnStateEnter
    pub fn enter(&mut self, env: &mut impl HuntEnv) -> Status {
        let Some(food) = env.find_food() else { return Status::FAILURE };
        let mut fwd = math::sub(env.entity_position(food), env.position());
        fwd[1] = 0.0;
        env.set_rotation(rotation::look_rotation_native(fwd));
        env.set_forget_sightings(Some(TIME_TO_FORGET_SIGHTING_WHILE_EATING));
        self.play(env);
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_EatFood.OnStateUpdate
    pub fn update(&mut self, env: &mut impl HuntEnv) -> Status {
        let Some(food) = env.find_food() else { return Status::FAILURE };
        if self.anim.is_some_and(|a| env.montage_playing(a)) {
            return Status::NONE;
        }
        match env.food_kind(food) {
            FoodKind::Corpse => {
                if env.corpse_hurt(food, DAMAGE_TO_CORPSES_PER_LOOP) {
                    env.clear_target();
                    return Status::SUCCESS;
                }
                self.restart(env);
            }
            FoodKind::DroppedItem => {
                let n = math::floor_to_int(env.item_amount(food) as f32 * 0.5);
                env.set_item_amount(food, n);
                if n <= 0 {
                    env.destroy_dropped_item(food);
                    env.clear_target();
                    return Status::SUCCESS;
                }
                env.mark_item_dirty(food);
                self.restart(env);
            }
            FoodKind::Other => {}
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_EatFood.OnStateExit
    pub fn exit(&mut self, env: &mut impl HuntEnv) {
        env.set_forget_sightings(None);
        if let Some(a) = self.anim.take() {
            env.stop_montage(a, true);
        }
    }
}
