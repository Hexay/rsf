//! [`HuntEnv`]: what the wolf/tiger/croc states read past [`AnimalEnv`] (food, the blackboard,
//! agent overrides, shore queries, target locks). Nav space = world space, as in `AnimalEnv`.

use crate::animal::env::{AnimalEnv, Gait};
use crate::math::V3;
use crate::sense::lock::LockHandle;

/// What a food entity is, for `State_EatFood`'s bite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodKind {
    Corpse,
    DroppedItem,
    Other,
}

pub trait HuntEnv: AnimalEnv {
    /// `Senses.TrySetTarget(entity)` (a payload's entity).
    fn try_set_target(&mut self, id: u64) -> bool;
    /// `Senses.FindFood`.
    fn find_food(&mut self) -> Option<u64>;
    /// `Senses.IgnoreFood(food)`.
    fn ignore_food(&mut self, id: u64);
    fn entity_position(&mut self, id: u64) -> V3;
    /// `BaseEntity.WaterFactor()`.
    fn water_factor(&mut self, id: u64) -> f32;
    /// `Agent.CanReach(p)` (world space).
    fn can_reach(&mut self, p: V3) -> bool;
    /// `Blackboard.Add(key)` (its default duration) / `Remove(key)`.
    fn blackboard_add(&mut self, key: &'static str);
    fn blackboard_remove(&mut self, key: &'static str);
    /// `Agent.deceleration.Value = v` / `.Reset()`.
    fn set_deceleration(&mut self, v: f32);
    fn reset_deceleration(&mut self);
    /// `Agent.SetGait(gait)`.
    fn set_gait(&mut self, gait: Gait);
    /// `Agent.currentDeviation = v`.
    fn set_current_deviation(&mut self, v: f32);
    /// `Agent.speed = v`.
    fn set_agent_speed(&mut self, v: f32);
    /// `Agent.desiredSwimDepth.Reset()`.
    fn reset_swim_depth(&mut self);
    /// `Agent.SetDestinationWithParams(p, autoBraking, gait, null, null, null, swimDepth, null)`.
    fn set_destination_swim(&mut self, p: V3, auto_braking: bool, gait: Gait, swim_depth: f32) -> bool;
    /// `Senses.timeToForgetSightings.Value = v` (None: `.Reset()`).
    fn set_forget_sightings(&mut self, v: Option<f32>);
    fn food_kind(&mut self, id: u64) -> FoodKind;
    /// `BaseCorpse.Hurt(amount)`, then whether it `IsDead()`.
    fn corpse_hurt(&mut self, id: u64, amount: f32) -> bool;
    /// `DroppedItem.item.amount`.
    fn item_amount(&mut self, id: u64) -> i32;
    fn set_item_amount(&mut self, id: u64, n: i32);
    /// `DroppedItem.DestroyItem()` + `Kill()`.
    fn destroy_dropped_item(&mut self, id: u64);
    /// `item.MarkDirty()`.
    fn mark_item_dirty(&mut self, id: u64);
    /// `Owner.transform.right`.
    fn right(&mut self) -> V3;
    /// `TerrainTexturing.Instance.GetCoarseVectorToShore(p)`: (direction, distance).
    fn coarse_vector_to_shore(&mut self, p: V3) -> (V3, f32);
    /// `TerrainMeta.HeightMap.GetHeight(p)`.
    fn terrain_height(&mut self, p: V3) -> f32;
    /// The target as a `BasePlayer`: Some(isMounted); None = no player.
    fn player_mounted(&mut self, id: u64) -> Option<bool>;
    /// `Agent.lastValidPath`.
    fn last_valid_path(&mut self) -> Vec<V3>;
    /// `Owner.CanSee(from, to)`.
    fn can_see(&mut self, from: V3, to: V3) -> bool;
    /// `Senses.LockCurrentTarget()` / `UnlockTarget(ref handle)`.
    fn lock_target(&mut self) -> Option<LockHandle>;
    fn unlock_target(&mut self, h: &mut Option<LockHandle>);
    /// `Trans_TargetIsNearFire.Test(Owner, Senses)` (`fsm::guards::target_is_near_fire`, close = false).
    fn target_is_near_fire(&mut self) -> bool;
}
