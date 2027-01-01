//! The world-reading `Trans_*` guards' `EvaluateInternal`s as free functions over [`GuardEnv`]
//! (each species host's `Host::eval` answers its leaves through these).

use crate::blackboard::Blackboard;
use crate::math::{self, V3};
use crate::senses::Stance;
use crate::vision::Status;

/// What the guards read: the owner's `SenseComponent` and agent, and engine facts.
pub trait GuardEnv {
    /// `Senses.FindTarget` (clears an untargetable target).
    fn find_target(&mut self) -> Option<u64>;
    fn find_target_position(&mut self) -> Option<V3>;
    fn visibility_status(&mut self, id: u64) -> Option<Status>;
    /// `GetVisibilityStatus(id).isInWaterCached` (refreshes the status' cache).
    fn is_in_water_cached(&mut self, id: u64) -> bool;
    fn stance_toward(&mut self, id: u64) -> Stance;
    fn non_npc_player(&self, id: u64) -> bool;
    fn position(&self, id: u64) -> V3;
    fn owner_position(&self) -> V3;
    fn owner_forward(&self) -> V3;
    fn in_safe_zone(&self, id: u64) -> bool;
    fn owner_in_safe_zone(&self) -> bool;
    /// `NpcNoiseManager.HasPlayerSpokenNear(owner, player)`.
    fn has_player_spoken_near(&self, player: u64) -> bool;
    fn find_fire(&mut self) -> Option<u64>;
    fn find_food(&mut self) -> Option<u64>;
    /// `TerrainTexturing.GetCoarseDistanceToShore`.
    fn coarse_distance_to_shore(&self, p: V3) -> f32;
    /// A mounted non-NPC player's `BaseMountable.ProtectsFromAnimals` (None: not on one).
    fn mount_protects_from_animals(&self, player: u64) -> Option<bool>;
    fn is_wounded(&self, player: u64) -> bool;
    fn agent_can_swim(&self) -> bool;
    fn agent_is_swimming(&self) -> bool;
    /// `WaterLevel.GetWaterDepth(p, false, false)`.
    fn water_depth(&self, p: V3) -> f32;
    /// `healthFraction` of a `BaseCombatEntity` (None: not one).
    fn health_fraction(&self, id: u64) -> Option<f32>;
    fn owner_health_fraction(&self) -> Option<f32>;
    /// `Senses.GetInitialAllies`, in order.
    fn initial_allies(&mut self) -> Vec<u64>;
    /// The ally's own `SenseComponent.FindTarget`.
    fn ally_has_target(&mut self, ally: u64) -> bool;
    fn agent_has_straight_path_to(&mut self, p: V3) -> bool;
    /// `Agent.Raycast(p, out _)`: true = blocked.
    fn agent_raycast(&mut self, p: V3) -> bool;
    /// `Agent.CanReach(Agent.WorldToNavSpace(p))`.
    fn agent_can_reach(&mut self, p: V3) -> bool;
    /// port: Rust.Ai.Gen2.Trans_HasBlackboardBool.get_Blackboard
    /// port: Rust.Ai.Gen2.Trans_BlackboardCounterGte.get_Blackboard
    /// The cached `Owner.GetComponent<BlackboardComponent>()`.
    fn blackboard(&self) -> &Blackboard;
}

/// port: Rust.Ai.Gen2.Trans_HasTarget.EvaluateInternal
pub fn has_target(e: &mut impl GuardEnv) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_HasTarget.EvaluateInternal");
    e.find_target().is_some()
}

/// port: Rust.Ai.Gen2.Trans_IsAfraidOfTarget.EvaluateInternal
pub fn is_afraid_of_target(e: &mut impl GuardEnv) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_IsAfraidOfTarget.EvaluateInternal");
    e.find_target().is_some_and(|t| e.stance_toward(t) == Stance::Fear)
}

/// port: Rust.Ai.Gen2.Trans_TargetIsInSafeZone.EvaluateInternal
pub fn target_is_in_safe_zone(e: &mut impl GuardEnv) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_TargetIsInSafeZone.EvaluateInternal");
    e.find_target().is_some_and(|t| e.in_safe_zone(t))
}

/// port: Rust.Ai.Gen2.Trans_IsInSafeZone.EvaluateInternal
pub fn is_in_safe_zone(e: &impl GuardEnv) -> bool {
    e.owner_in_safe_zone()
}

/// port: Rust.Ai.Gen2.Trans_SeesFood.EvaluateInternal
pub fn sees_food(e: &mut impl GuardEnv) -> bool {
    e.find_food().is_some()
}

/// port: Rust.Ai.Gen2.Trans_HasBlackboardBool.EvaluateInternal
pub fn has_blackboard_bool(e: &impl GuardEnv, key: &str) -> bool {
    e.blackboard().has(key)
}

/// port: Rust.Ai.Gen2.Trans_BlackboardCounterGte.EvaluateInternal
pub fn blackboard_counter_gte(e: &impl GuardEnv, key: &str, min: i32) -> bool {
    e.blackboard().count(key).is_some_and(|c| c >= min)
}

/// port: Rust.Ai.Gen2.Trans_TargetIsNearFire.EvaluateInternal
/// port: Rust.Ai.Gen2.Trans_TargetIsNearFire.Test
pub fn target_is_near_fire(e: &mut impl GuardEnv, only_see_fire_when_close: bool) -> bool {
    let Some(t) = e.find_target() else { return false };
    if e.non_npc_player(t) && e.has_player_spoken_near(t) {
        return true;
    }
    let Some(fire) = e.find_fire() else { return false };
    near_fire(e.position(t), e.position(fire), e.owner_position(), only_see_fire_when_close)
}

/// `Trans_TargetIsNearFire.Test`'s distances once a target and a fire are found.
pub fn near_fire(target: V3, fire: V3, owner: V3, only_see_fire_when_close: bool) -> bool {
    let near_fire = math::distance(target, fire) < 16.0;
    let near_us = math::distance(owner, target) < 18.0;
    if only_see_fire_when_close { near_fire && near_us } else { near_fire }
}

/// `Trans_TargetInRange`'s `TimeToPredict`: where a player at `at` with `inferedVelocity` `v` will
/// be, sideways motion (along the owner's `right`) left out.
pub fn predicted_position(at: V3, v: V3, owner_right: V3, time: f32) -> V3 {
    math::add(at, math::scale(rsf_unity::arr::project_on_plane(v, owner_right), time))
}

/// port: Rust.Ai.Gen2.Trans_TargetInFront.EvaluateInternal
/// `angle` defaults to 90.
pub fn target_in_front(e: &mut impl GuardEnv, angle: f32) -> bool {
    let Some(p) = e.find_target_position() else { return false };
    let to = math::sub(p, e.owner_position());
    math::angle(e.owner_forward(), to) < angle
}

/// port: Rust.Ai.Gen2.Trans_IsWatchedByTarget.EvaluateInternal
/// Defaults: `min_time` 1.5, `require_aiming` and `wants_watched` true.
pub fn is_watched_by_target(e: &mut impl GuardEnv, min_time: f32, require_aiming: bool, wants_watched: bool) -> bool {
    let Some(t) = e.find_target() else { return false };
    let Some(s) = e.visibility_status(t) else { return false };
    let v = match (wants_watched, require_aiming) {
        (true, true) => s.time_aimed_at,
        (true, false) => s.time_watched,
        (false, true) => s.time_not_aimed_at,
        (false, false) => s.time_not_watched,
    };
    v > min_time
}

/// port: Rust.Ai.Gen2.Trans_TooFarFromWater.EvaluateInternal
/// `max_distance` defaults to 20.
pub fn too_far_from_water(e: &impl GuardEnv, max_distance: f32) -> bool {
    e.coarse_distance_to_shore(e.owner_position()) < -max_distance
}

/// port: Rust.Ai.Gen2.Trans_IsTargetTooFarFromWater.EvaluateInternal
/// `max_distance` defaults to 30.
pub fn is_target_too_far_from_water(e: &mut impl GuardEnv, max_distance: f32) -> bool {
    e.find_target_position().is_some_and(|p| e.coarse_distance_to_shore(p) < -max_distance)
}

/// port: Rust.Ai.Gen2.Trans_IsTargetProtectedByMount.EvaluateInternal
pub fn is_target_protected_by_mount(e: &mut impl GuardEnv) -> bool {
    e.find_target().is_some_and(|t| is_protected(e, t))
}

/// port: Rust.Ai.Gen2.Trans_IsTargetProtectedByMount.IsProtected
pub fn is_protected(e: &impl GuardEnv, target: u64) -> bool {
    e.non_npc_player(target) && e.mount_protects_from_animals(target).unwrap_or(false)
}

/// port: Rust.Ai.Gen2.Trans_IsTargetInWater.EvaluateInternal
pub fn is_target_in_water(e: &mut impl GuardEnv) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_IsTargetInWater.EvaluateInternal");
    let Some(t) = e.find_target() else { return false };
    if !e.non_npc_player(t) || e.visibility_status(t).is_none() {
        return false;
    }
    e.is_in_water_cached(t)
}

/// port: Rust.Ai.Gen2.Trans_IsTargetDown.EvaluateInternal
pub fn is_target_down(e: &mut impl GuardEnv) -> bool {
    e.find_target().is_some_and(|t| e.non_npc_player(t) && e.is_wounded(t))
}

/// port: Rust.Ai.Gen2.Trans_IsSwimming.EvaluateInternal
pub fn is_swimming(e: &impl GuardEnv) -> bool {
    e.agent_can_swim() && e.agent_is_swimming()
}

/// port: Rust.Ai.Gen2.Trans_IsInWater_Slow.EvaluateAtInterval
/// `min_depth` 0 = `ai.minDepthToBeConsideredInWater` (0.3, hardcoded in this build).
pub fn is_in_water(e: &impl GuardEnv, min_depth: f32) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_IsInWater_Slow.EvaluateAtInterval");
    if e.agent_can_swim() && min_depth <= 0.0 {
        return e.agent_is_swimming();
    }
    e.water_depth(e.owner_position()) >= if min_depth > 0.0 { min_depth } else { 0.3 }
}

/// port: Rust.Ai.Gen2.Trans_IsHealthBelowPercentage.EvaluateInternal
/// `percentage` defaults to 0.25.
pub fn is_health_below_percentage(e: &impl GuardEnv, percentage: f32) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_IsHealthBelowPercentage.EvaluateInternal");
    e.owner_health_fraction().is_some_and(|h| h < percentage)
}

/// port: Rust.Ai.Gen2.Trans_InitialAlliesNotFighting.EvaluateInternal
/// `min_ally_health_fraction` defaults to 0.3.
pub fn initial_allies_not_fighting(e: &mut impl GuardEnv, min_ally_health_fraction: f32) -> bool {
    for a in e.initial_allies() {
        if !e.ally_has_target(a) && !e.health_fraction(a).is_some_and(|h| h < min_ally_health_fraction) {
            return true;
        }
    }
    false
}

/// port: Rust.Ai.Gen2.Trans_HasStraightPathToTarget.EvaluateInternal
pub fn has_straight_path_to_target(e: &mut impl GuardEnv, project_target: bool) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_HasStraightPathToTarget.EvaluateInternal");
    let Some(p) = e.find_target_position() else { return false };
    if project_target {
        return e.agent_has_straight_path_to(p);
    }
    !e.agent_raycast(p)
}

/// port: Rust.Ai.Gen2.Trans_CrocHasStraightPathToTarget.EvaluateInternal
/// A swimming croc aims at the terrain under an in-water player (`lastWaterInfo.terrainHeight`).
pub fn croc_has_straight_path_to_target(e: &mut impl GuardEnv) -> bool {
    let Some(t) = e.find_target() else { return false };
    let mut at = e.position(t);
    if e.non_npc_player(t) && e.agent_can_swim() && e.visibility_status(t).is_some() && e.is_in_water_cached(t) {
        let ground = e.visibility_status(t).and_then(|s| s.last_water_info).map(|w| w.terrain_height);
        if let Some(y) = ground {
            at[1] = y;
        }
    }
    !e.agent_raycast(at)
}

/// port: Rust.Ai.Gen2.Trans_CanReachTarget_Slow.EvaluateAtInterval
pub fn can_reach_target(e: &mut impl GuardEnv) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_CanReachTarget_Slow.EvaluateAtInterval");
    e.find_target_position().is_some_and(|p| e.agent_can_reach(p))
}
