//! `LivestockAnimalFSM`'s threat, hurt and leading guards (`EvaluateInternal`, or
//! `EvaluateAtInterval` for the slow ones). The daily-routine guards are [`super::routine`].

use super::geo::normalize_xz;
use super::{LivestockFsmEnv, Mind, time};
use crate::math::{self, sub};

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsFollowingPlayer.EvaluateInternal
pub fn is_following_player(env: &mut impl LivestockFsmEnv) -> bool {
    env.is_leading()
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_LeaderBehind.EvaluateInternal
pub fn leader_behind(env: &mut impl LivestockFsmEnv) -> bool {
    let Some(p) = env.leading_player() else { return false };
    let speed = if env.has_path() { env.agent_velocity_magnitude() } else { 0.0 };
    if speed >= env.agent_jog_speed() || env.estimated_speed_2d(p) < 0.5 || !env.is_pulled_away_by(p) {
        return false;
    }
    let to = normalize_xz(sub(env.entity_position(p), env.position()));
    let fwd = normalize_xz(env.forward());
    math::angle(fwd, to) > 120.0
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsCuriousAboutPlayer.EvaluateInternal
pub fn is_curious_about_player(env: &mut impl LivestockFsmEnv, mind: &Mind) -> bool {
    if !env.acts_curious() {
        return false;
    }
    if mind.next_curious_follow.get(time(env)) > 0.0 {
        return false;
    }
    let p = env.nearby_trusted_player();
    env.would_follow_out_of_curiosity(p)
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_StillCuriousAboutPlayer.EvaluateInternal
pub fn still_curious_about_player(env: &mut impl LivestockFsmEnv) -> bool {
    env.curious_about().is_some()
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_HasKick.EvaluateInternal
/// `kick_has_animation` = `kick.HasAnimation`.
pub fn has_kick(kick_has_animation: bool) -> bool {
    kick_has_animation
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_HasCanterTurn.EvaluateInternal
/// `has_turn_animation` = `turnCantering.HasTurnAnimation`.
pub fn has_canter_turn(has_turn_animation: bool) -> bool {
    has_turn_animation
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_RecentlyHurt.EvaluateInternal
/// `threshold` defaults to 5.
pub fn recently_hurt(env: &mut impl LivestockFsmEnv, threshold: f32) -> bool {
    let last = env.last_attacked_time();
    last > 0.0 && time(env) - last < threshold
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_LoudNoiseNearby.EvaluateInternal
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn loud_noise_nearby(env: &mut impl LivestockFsmEnv, range: f32) -> bool {
    if !(range > 0.0) {
        return env.recently_heard_loud_noise();
    }
    env.heard_loud_noise_within(range)
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_ChasedFromBehind.EvaluateInternal
/// Defaults: `range` 4, `rear_angle` 100; `kick_behind_has_animation` = `kickBehind.HasAnimation`.
pub fn chased_from_behind(env: &mut impl LivestockFsmEnv, range: f32, rear_angle: f32, kick_behind_has_animation: bool) -> bool {
    if env.is_infant() || range <= 0.0 {
        return false;
    }
    if !kick_behind_has_animation {
        return false;
    }
    let Some(attacker) = env.remembered_aggressor() else { return false };
    if env.is_protected_by_mount(attacker) {
        return false;
    }
    if env.own_in_safe_zone() {
        return false;
    }
    let p = env.entity_position(attacker);
    if math::distance(p, env.closest_point(p)) > range {
        return false;
    }
    let d = sub(p, env.position());
    let to = normalize_xz([d[0], 0.0, d[2]]);
    if math::sqr_magnitude(to) > 0.001 && math::angle(env.forward(), to) < rear_angle {
        return false;
    }
    env.try_set_target(attacker);
    true
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_AggressorNearby.EvaluateInternal
pub fn aggressor_nearby(env: &mut impl LivestockFsmEnv) -> bool {
    let Some(attacker) = env.remembered_aggressor() else { return false };
    let grudge = env.grudge_range();
    if grudge <= 0.0 || math::distance(env.position(), env.entity_position(attacker)) > grudge {
        return false;
    }
    env.try_set_target(attacker);
    true
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_HerdMateHurt.EvaluateInternal
pub fn herd_mate_hurt(env: &mut impl LivestockFsmEnv) -> bool {
    env.herd_mate_recently_hurt()
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_HerdMateHurt.OnTransitionTaken
/// After `base.OnTransitionTaken`.
pub fn herd_mate_hurt_taken(env: &mut impl LivestockFsmEnv) {
    env.clear_herd_distress();
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_WouldRunFromAHit.EvaluateAtInterval
/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_WouldRunFromAHit.Evaluate
/// `bull_stands_ground_above` defaults to 0.8.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn would_run_from_a_hit(env: &mut impl LivestockFsmEnv, bull_stands_ground_above: f32) -> bool {
    if env.own_in_safe_zone() {
        return false;
    }
    if env.is_leading() {
        return true;
    }
    if env.is_infant() {
        return !env.has_protective_mother_nearby();
    }
    let male = env.is_male();
    let guarding = if male { env.has_dependents_nearby() } else { env.is_protective_of_calf() };
    if guarding {
        return false;
    }
    if male && !(env.health_fraction() < bull_stands_ground_above) {
        return is_target_out_of_reach(env);
    }
    true
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_WouldRunFromAHit.IsTargetOutOfReach
pub fn is_target_out_of_reach(env: &mut impl LivestockFsmEnv) -> bool {
    match env.find_target_position() {
        Some(p) => !env.agent_can_reach(p),
        None => false,
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_TargetNearHerd.EvaluateAtInterval
/// `threat_distance` defaults to 10.
pub fn target_near_herd(env: &mut impl LivestockFsmEnv, threat_distance: f32) -> bool {
    if threat_distance <= 0.0 {
        return false;
    }
    let Some(target) = env.find_target_position() else { return false };
    if env.find_nearest_dependent(target, threat_distance).is_some() {
        return true;
    }
    if env.is_male() && env.is_adult() {
        return any_adopted_player_near(env, target, threat_distance);
    }
    false
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_TargetNearHerd.AnyAdoptedPlayerNear
pub fn any_adopted_player_near(env: &mut impl LivestockFsmEnv, target: crate::math::V3, threat_distance: f32) -> bool {
    let max_trust = env.max_trust();
    if max_trust <= 0.0 {
        return false;
    }
    for p in env.players_in_sphere(target, threat_distance) {
        if !env.player_dead_or_npc(p) && env.trust_of(p) >= max_trust {
            return true;
        }
    }
    false
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_LeadOutranksTarget.EvaluateInternal
pub fn lead_outranks_target(env: &mut impl LivestockFsmEnv) -> bool {
    if !env.is_leading() {
        return false;
    }
    let Some(lead) = env.leading_player() else { return false };
    if env.trust_of(lead) < env.trust_to_lead() {
        return false;
    }
    match env.find_target() {
        Some(t) => t != lead,
        None => true,
    }
}

/// Which `Trans_HasThreatTarget` it is: the base, or `Trans_IsProtective`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Any,
    Protective,
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_HasThreatTarget.EvaluateInternal
pub fn has_threat_target(env: &mut impl LivestockFsmEnv, target_protected_by_mount: bool, sort: Sort) -> bool {
    if env.is_dead() || env.is_infant() || env.is_leading() {
        return false;
    }
    let Some(t) = env.find_target() else { return false };
    if env.is_protected_by_mount(t) != target_protected_by_mount {
        return false;
    }
    if env.in_safe_zone(t) || env.own_in_safe_zone() {
        return false;
    }
    if env.is_non_npc_player(t) && env.target_in_water_cached(t) {
        return false;
    }
    let here = env.position();
    if env.water_depth_plain(here) >= 1.0 {
        return false;
    }
    if env.is_player(t) {
        if env.trust_of(t) >= env.trust_to_tolerate() {
            return false;
        }
    } else if !env.is_sore_at(t) {
        return false;
    }
    match sort {
        Sort::Any => true,
        Sort::Protective => is_protective_right_sort(env),
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsProtective.IsRightSort
pub fn is_protective_right_sort(env: &mut impl LivestockFsmEnv) -> bool {
    if !env.is_male() {
        return env.is_protective_of_calf();
    }
    true
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_Stranded.EvaluateInternal
/// The `AI.useUnityNavmesh` branch (DynamicNavMesh) is off on a server.
pub fn stranded(env: &mut impl LivestockFsmEnv) -> bool {
    env.agent_navmesh_built() && !env.agent_on_navmesh()
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_SuitorIsFrolicking.EvaluateInternal
pub fn suitor_is_frolicking(env: &mut impl LivestockFsmEnv, mind: &Mind) -> bool {
    mind.mate_suitor.filter(|&s| env.entity_exists(s)).is_some_and(|s| env.is_frolicking(s))
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsMale.EvaluateInternal
pub fn is_male(env: &mut impl LivestockFsmEnv) -> bool {
    env.is_male()
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsCourting.EvaluateInternal
pub fn is_courting(current: Option<crate::fsm::StateId>, h: &super::Handles) -> bool {
    super::wants_to_be_alone(current, h)
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsLyingDown.EvaluateInternal
pub fn is_lying_down(env: &mut impl LivestockFsmEnv, mind: &mut Mind) -> bool {
    if !env.is_lying_down() {
        return false;
    }
    mind.startled_out_of_sleep = env.is_sleeping();
    true
}
