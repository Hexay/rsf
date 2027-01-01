//! The livestock graph's guards (`Leaf`) on the host: rsf-ai's ports (`livestock_fsm::trans`,
//! `routine`, `consume`) over the env, and their `OnTransitionTaken` hooks.

use rsf_ai::animal::env::AnimalEnv;
use rsf_ai::fsm::guards;
use rsf_ai::math;
use rsf_ai::livestock_fsm::graph::Leaf;
use rsf_ai::livestock_fsm::{LivestockFsmEnv, Mind, routine, trans};

use super::host::Ls;

/// `f` with the FSM's fields lent (`&mut Ls` is the env).
fn with_mind<R>(ls: &mut Ls, f: impl FnOnce(&mut Ls, &mut Mind) -> R) -> R {
    let mut m = ls.mind;
    let r = f(ls, &mut m);
    ls.mind = m;
    r
}

/// `Trans_TargetInRange.EvaluateInternal` with the livestock fields (zero `Offset`); host.rs
/// `target_in_range` is BasicAnimalFsm's. A player's `inferedVelocity` prediction is unported.
fn target_in_range(ls: &mut Ls, range: f32, time_to_predict: f32, max_height: f32) -> bool {
    let Some(t) = ls.h.find_target() else { return false };
    if time_to_predict > 0.0 && t.player && !t.npc {
        ls.unported("Trans_TargetInRange TimeToPredict (BasePlayer.inferedVelocity)");
    }
    let pos = AnimalEnv::position(ls);
    if max_height > 0.0 && (t.position[1] - pos[1]).abs() > max_height {
        return false;
    }
    math::distance(t.position, pos) <= range
}

/// `Trans_TargetEntersRange.OnStateEnter`.
pub fn enter(ls: &mut Ls, leaf: &mut Leaf) {
    if let Leaf::TargetEntersRange { range, was_in_range } = leaf {
        *was_in_range = target_in_range(ls, *range, 0.0, 0.0);
    }
}

pub fn eval(ls: &mut Ls, leaf: &mut Leaf) -> bool {
    let b = ls.b.as_ref().map(|b| (b.rest.clone(), b.frisky.has_frisky_canter(), b.food_search_has_animation(), b.kick_has_animation(), b.canter_turn_has_animation()));
    let Some((rest, frisky, food_anim, kick_anim, canter_anim)) = b else { return false };
    match leaf {
        // pin: records.rs (vanilla's navmesh build ends on a worker thread); all there is without a navmesh of ours
        Leaf::IsNavmeshReady => ls.nav_ready() && (ls.h.nav.is_none() || ls.h.navmesh_ready()),
        Leaf::HasTarget => AnimalEnv::find_target(ls).is_some(),
        Leaf::TargetIsInSafeZone => guards::target_is_in_safe_zone(&mut ls.h),
        Leaf::IsInSafeZone => ls.own_in_safe_zone(),
        Leaf::IsInWater { min_depth } => guards::is_in_water(&ls.h, *min_depth),
        Leaf::IsTargetInWater => guards::is_target_in_water(&mut ls.h),
        Leaf::TargetInRange { range, time_to_predict, max_height_difference } => target_in_range(ls, *range, *time_to_predict, *max_height_difference),
        Leaf::TargetEntersRange { range, was_in_range } => {
            let now = target_in_range(ls, *range, 0.0, 0.0);
            let r = now && !*was_in_range;
            *was_in_range = now;
            r
        }
        Leaf::TargetInFront { angle } => guards::target_in_front(&mut ls.h, *angle),
        Leaf::CanReachTarget => guards::can_reach_target(&mut ls.h),
        Leaf::HasStraightPathToTarget { project_target } => guards::has_straight_path_to_target(&mut ls.h, *project_target),
        Leaf::IsFollowingPlayer => trans::is_following_player(ls),
        Leaf::LeaderBehind => trans::leader_behind(ls),
        Leaf::Stranded => trans::stranded(ls),
        Leaf::IsCuriousAboutPlayer => with_mind(ls, |e, m| trans::is_curious_about_player(e, m)),
        Leaf::HasKick => trans::has_kick(kick_anim),
        Leaf::HasCanterTurn => trans::has_canter_turn(canter_anim),
        Leaf::StillCuriousAboutPlayer => trans::still_curious_about_player(ls),
        Leaf::RecentlyHurt { threshold } => trans::recently_hurt(ls, *threshold),
        Leaf::LoudNoiseNearby { range } => trans::loud_noise_nearby(ls, *range),
        Leaf::ChasedFromBehind { range, rear_angle } => trans::chased_from_behind(ls, *range, *rear_angle, kick_anim),
        Leaf::AggressorNearby => trans::aggressor_nearby(ls),
        Leaf::ConsumeLocationInRange(c) => with_mind(ls, |e, m| c.evaluate(e, m)),
        Leaf::CanBreed { retry_delay } => with_mind(ls, |e, m| routine::can_breed(e, m, *retry_delay)),
        Leaf::HasMateRequest => with_mind(ls, |e, m| routine::has_mate_request(e, m)),
        Leaf::SuitorIsFrolicking => with_mind(ls, |e, m| trans::suitor_is_frolicking(e, m)),
        Leaf::IsMale => trans::is_male(ls),
        Leaf::IsCourting => trans::is_courting(ls.cur, &ls.handles),
        Leaf::IsPregnant => routine::is_pregnant(ls),
        Leaf::IsNewborn => routine::is_newborn(ls),
        Leaf::IsVeryHappy { chance } => routine::is_very_happy(ls, *chance, frisky),
        Leaf::StrayedFromHerd { stray_distance } => {
            let in_rest = ls.is(rsf_ai::livestock_fsm::graph::Kind::Rest);
            with_mind(ls, |e, m| routine::strayed_from_herd(e, m, *stray_distance, in_rest))
        }
        Leaf::StrayedFromMother { stray_distance } => with_mind(ls, |e, m| routine::strayed_from_mother(e, m, *stray_distance)),
        Leaf::WantsBedtimeRest(w) => w.evaluate(ls, &rest),
        Leaf::AfterFailedFoodSearch(a) => with_mind(ls, |e, m| a.evaluate(e, m, food_anim)),
        Leaf::WantsRest(w) => with_mind(ls, |e, m| w.evaluate(e, m, &rest)),
        Leaf::WantsSleep(w) => w.evaluate(ls),
        Leaf::HerdMateHurt => trans::herd_mate_hurt(ls),
        Leaf::WouldRunFromAHit { bull_stands_ground_above } => trans::would_run_from_a_hit(ls, *bull_stands_ground_above),
        Leaf::TargetNearHerd { threat_distance } => trans::target_near_herd(ls, *threat_distance),
        Leaf::LeadOutranksTarget => trans::lead_outranks_target(ls),
        Leaf::HasThreatTarget { target_protected_by_mount, sort } => trans::has_threat_target(ls, *target_protected_by_mount, *sort),
        Leaf::IsLyingDown => with_mind(ls, trans::is_lying_down),
    }
}

/// `OnTransitionTaken` of the guards that override it.
pub fn taken(ls: &mut Ls, leaf: &mut Leaf) {
    match leaf {
        Leaf::AfterFailedFoodSearch(a) => a.taken(ls.h.now),
        Leaf::WantsBedtimeRest(w) => w.taken(),
        Leaf::HerdMateHurt => trans::herd_mate_hurt_taken(ls),
        _ => {}
    }
}
