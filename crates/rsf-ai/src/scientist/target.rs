//! What the fight reads of the senses and the target ([`TargetEnv`]), and the guards over it
//! (`Trans_*.EvaluateInternal`).

use super::patrol::ScientistEnv;
use super::rush::Ally;
use super::{Leaf, Voiceline};
use crate::agent::NavPath;
use crate::animal::env::Gait;
use crate::math::{self, V3};
use crate::vision::Status;

/// `FSMPayload` (its `hitInfo` has no reader in these graphs' ported states).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Payload {
    pub position: Option<V3>,
    pub entity: Option<u64>,
    pub velocity: Option<V3>,
}

pub trait TargetEnv: ScientistEnv {
    /// `Senses.FindTarget`.
    fn find_target(&mut self) -> Option<u64>;
    /// `Senses.GetVisibilityStatus`.
    fn visibility_status(&mut self, id: u64) -> Option<Status>;
    /// `status.TryConsumeSurprise()` on the kept status; `None` = no status.
    fn consume_surprise(&mut self, id: u64) -> Option<bool>;
    /// `status.isInWaterCached` on the kept status; `None` = no status.
    fn in_water_cached(&mut self, id: u64) -> Option<bool>;
    /// `Senses.FindTargetLKP(out lkp, applyHeightOffset, predict, ignoreCrouch)`; vanilla's
    /// defaults are false, false, true.
    fn target_lkp(&mut self, height_offset: bool, predict: bool, ignore_crouch: bool) -> Option<V3>;
    /// `target.transform.position`.
    fn entity_position(&mut self, id: u64) -> Option<V3>;
    fn non_npc_player(&mut self, id: u64) -> bool;
    /// `player.IsRunning()`.
    fn is_running(&mut self, player: u64) -> bool;
    /// `BaseCombatEntity.healthFraction`; `None` = not one.
    fn health_fraction(&mut self, id: u64) -> Option<f32>;
    /// `lastDealtDamageTo == target && SecondsSinceDealtDamage < seconds`.
    fn dealt_damage_within(&mut self, target: u64, seconds: f32) -> bool;
    /// A main or belt item whose gun takes `Trans_TargetIsUndergeared`'s ammo.
    fn has_high_level_weapon(&mut self, player: u64) -> bool;
    /// `Owner.transform.position`.
    fn owner_position(&mut self) -> V3;
    /// `Shooting.IsReloading()`.
    fn is_reloading(&mut self) -> bool;
    fn blackboard_has(&mut self, key: &str) -> bool;
    /// `BarkComponent.PlayVoicelineFromCategory`.
    fn bark(&mut self, line: Voiceline);
    /// `Agent.WorldToNavDirection`.
    fn world_to_nav_dir(&mut self, d: V3) -> V3;
    /// `Agent.SetDestinationWithParams(dst, autoBraking, gait)` (nav space).
    fn set_destination(&mut self, dst: V3, auto_braking: bool, gait: Gait) -> bool;
    /// `Agent.WorldToNavSpace`.
    fn world_to_nav(&mut self, p: V3) -> V3;
    fn set_gait(&mut self, gait: Gait);
    /// `Agent.FindClosestEdge(positionNS, out hitNS)`'s `hitNS.position`.
    fn closest_edge(&mut self, p: V3) -> Option<V3>;
    /// `Agent.CalculatePath(from, to, path)` (nav space).
    fn calculate_path_between(&mut self, from: V3, to: V3) -> Option<NavPath>;
    /// `Agent.Raycast(from, to, out _)` (nav space).
    fn nav_ray_blocked(&mut self, from: V3, to: V3) -> bool;
    /// `Senses.TrySetTarget(entity)`.
    fn set_target(&mut self, id: u64);
    /// `Senses.ForgetAllNoises()`.
    fn forget_noises(&mut self);
    /// `Senses.SimulateSighting(entity, at)`.
    fn simulate_sighting(&mut self, id: u64, at: V3);
    /// `Senses.GetPerceivedAllies`, in its order.
    fn perceived_allies(&mut self) -> Vec<Ally>;
    /// `RushPositionTrans.Trigger(payload)` of `ally`; false when it has no `Scientist2FSM`.
    fn trigger_rush(&mut self, ally: u64, payload: Payload) -> bool;
    /// `SearchTrans.Trigger()` of `ally`, when it has a `Scientist2FSM` and its senses' `FindTarget` is `target`.
    fn trigger_search(&mut self, ally: u64, target: u64);
    /// The other `ScientistNPC2`s of `GetBrainsInSphere(centre, radius)` in its order: the end of each
    /// one's `lastValidPath` while it has a path, else its position (world space).
    fn other_scientists(&mut self, centre: V3, radius: f32) -> Vec<V3>;
    /// `Senses.IsLineOccluded(a, b, 1218519041)`.
    fn line_occluded(&mut self, a: V3, b: V3) -> bool;
    /// `NpcZoneComponent.AbandonZone`.
    fn abandon_zone(&mut self);
    /// `Senses.CanBeSeenAtFrom`.
    fn can_be_seen_at_from(&mut self, potential: V3, target: V3) -> bool;
    /// `Shooting.CanShootFromAt`.
    fn can_shoot_from_at(&mut self, from: V3, target: V3) -> bool;
    /// `ClientAnim.IsCrouching = crouching`.
    fn set_crouching(&mut self, crouching: bool);
    /// `InfoZone.GetBestCoverPoint(owner position, hideFrom, 0, maxRange, Owner)` and its position.
    fn best_cover_point(&mut self, hide_from: V3, max_range: f32) -> Option<(u64, V3)>;
    /// `AICoverPoint.SetUsedBy(Owner)` / `.ClearIfUsedBy(Owner)`.
    fn hold_cover(&mut self, point: u64);
    fn release_cover(&mut self, point: u64);
    /// `Senses.EyePosition`.
    fn eye_position(&mut self) -> V3;
    /// `Agent.Pause(this)` / `Agent.Unpause(this)`.
    fn pause_agent(&mut self);
    fn unpause_agent(&mut self);
    /// `Agent.Move(delta)` (nav space) of an agent facing an override direction.
    fn move_agent(&mut self, delta: V3);
    /// `Agent.angularSpeed`.
    fn angular_speed(&mut self) -> f32;
    fn set_angular_speed(&mut self, v: f32);
    /// `GamePhysics.Trace(ray, radius, out hit, length, 1218519297, UseGlobal, Owner)`'s `hit.point`.
    fn trace_grenade(&mut self, from: V3, direction: V3, radius: f32, length: f32) -> Option<V3>;
    /// `CreateEntity(prefab, at, LookRotation(velocity))`, its creator and velocity, `Spawn`.
    fn spawn_grenade(&mut self, prefab: &str, at: V3, velocity: V3) -> bool;
    /// `Blackboard.Add("ThrownGrenadeRecently", cooldown)` of `ally`, `None` = the owner.
    fn note_grenade(&mut self, ally: Option<u64>, cooldown: f32);
    /// `Shooting.AllowShooting`.
    fn shooting_allowed(&mut self) -> bool;
    fn allow_shooting(&mut self, allow: bool);
    /// `Shooting.AllowShooting = allow; Shooting.AllowBeingAccurate = accurate`.
    fn set_shooting(&mut self, allow: bool, accurate: bool);
    /// `Shooting.OnlyShootIfTargetIsVisible`.
    fn set_only_shoot_if_visible(&mut self, only: bool);
}

fn target_status(e: &mut impl TargetEnv) -> Option<Status> {
    let t = e.find_target()?;
    e.visibility_status(t)
}

/// port: Rust.Ai.Gen2.Trans_TargetIsLowHealth.EvaluateInternal
/// (the graph's: `maxHealthFraction` 0.5, `requireDamagedByUs`, 5 s.)
fn target_is_low_health(e: &mut impl TargetEnv) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_TargetIsLowHealth.EvaluateInternal");
    let Some(t) = e.find_target() else { return false };
    e.health_fraction(t).is_some_and(|h| h <= 0.5) && e.dealt_damage_within(t, 5.0)
}

/// port: Rust.Ai.Gen2.Trans_IsFlankedByTarget.EvaluateInternal
fn is_flanked(e: &mut impl TargetEnv, previous: &mut Option<V3>) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_IsFlankedByTarget.EvaluateInternal");
    let Some(lkp) = e.target_lkp(true, false, true) else { return false };
    let at = e.owner_position();
    if let Some(p) = *previous
        && math::distance(p, lkp) > 2.0
        && rsf_unity::arr::angle(math::sub(lkp, at), math::sub(p, at)) > 75.0
    {
        return true;
    }
    *previous = Some(lkp);
    false
}

/// port: Rust.Ai.Gen2.Trans_IsTargetLkpInOurZone.EvaluateInternal
fn lkp_in_our_zone(e: &mut impl TargetEnv) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_IsTargetLkpInOurZone.EvaluateInternal");
    let Some(lkp) = e.target_lkp(false, false, true) else { return false };
    if e.in_zone(lkp) {
        return true;
    }
    e.bark(Voiceline::Hold);
    false
}

/// port: Rust.Ai.Gen2.Trans_IsFlankedByTarget.OnStateEnter
pub fn leaf_enter(e: &mut impl TargetEnv, leaf: &mut Leaf) {
    if let Leaf::IsFlankedByTarget { previous } = leaf {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_IsFlankedByTarget.OnStateEnter");
        *previous = e.target_lkp(true, false, true);
    }
}

/// port: Rust.Ai.Gen2.Trans_Bark.OnTransitionTaken
pub fn leaf_taken(e: &mut impl TargetEnv, leaf: &Leaf) {
    if let Leaf::Bark(line) = leaf {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_Bark.OnTransitionTaken");
        e.bark(*line);
    }
}

fn lkp_in_range(e: &mut impl TargetEnv, range: f32, predict: bool) -> bool {
    let lkp = e.target_lkp(false, predict, true);
    lkp.is_some_and(|p| math::distance(e.owner_position(), p) <= range)
}

/// The vector cover's name of a leaf whose body is one line of [`eval`].
fn hit_name(leaf: &Leaf) -> Option<&'static str> {
    Some(match leaf {
        Leaf::CanSeeTarget => "Rust.Ai.Gen2.Trans_CanSeeTarget.EvaluateInternal",
        Leaf::TargetLkpInRange { .. } | Leaf::TargetPredictedLkpInRange { .. } => "Rust.Ai.Gen2.Trans_TargetLkpInRange.EvaluateInternal",
        Leaf::TargetSurprised => "Rust.Ai.Gen2.Trans_TargetSurprised.EvaluateInternal",
        Leaf::TargetIsUndergeared => "Rust.Ai.Gen2.Trans_TargetIsUndergeared.EvaluateInternal",
        Leaf::TargetLost { .. } => "Rust.Ai.Gen2.Trans_TargetLost.EvaluateInternal",
        Leaf::TargetCamping => "Rust.Ai.Gen2.Trans_TargetCamping.EvaluateInternal",
        Leaf::TargetInRange { .. } => "Rust.Ai.Gen2.Trans_TargetInRange.EvaluateInternal",
        Leaf::IsTargetRunning => "Rust.Ai.Gen2.Trans_IsTargetRunning.EvaluateInternal",
        Leaf::IsReloading => "Rust.Ai.Gen2.Trans_IsReloading.EvaluateInternal",
        _ => return None,
    })
}

/// port: Rust.Ai.Gen2.Trans_CanSeeTarget.EvaluateInternal
/// port: Rust.Ai.Gen2.Trans_TargetLkpInRange.EvaluateInternal
/// port: Rust.Ai.Gen2.Trans_TargetSurprised.EvaluateInternal
/// port: Rust.Ai.Gen2.Trans_TargetIsUndergeared.EvaluateInternal
/// port: Rust.Ai.Gen2.Trans_TargetLost.EvaluateInternal
/// port: Rust.Ai.Gen2.Trans_TargetCamping.EvaluateInternal
/// port: Rust.Ai.Gen2.Trans_TargetInRange.EvaluateInternal
/// port: Rust.Ai.Gen2.Trans_IsTargetRunning.EvaluateInternal
/// port: Rust.Ai.Gen2.Trans_IsReloading.EvaluateInternal
/// The target leaves; `None` = the host's own.
pub fn eval(e: &mut impl TargetEnv, leaf: &mut Leaf) -> Option<bool> {
    if let Some(name) = hit_name(leaf) {
        rsf_vectors::cover::hit(name);
    }
    Some(match leaf {
        Leaf::HasTarget => e.find_target().is_some(),
        Leaf::IsReloading => e.is_reloading(),
        Leaf::CanSeeTarget => target_status(e).is_some_and(|s| s.is_visible() && s.is_aware()),
        Leaf::TargetLkpInRange { range } => lkp_in_range(e, *range, false),
        Leaf::TargetPredictedLkpInRange { range } => lkp_in_range(e, *range, true),
        Leaf::IsTargetLkpInOurZone => lkp_in_our_zone(e),
        Leaf::TargetSurprised => match e.find_target() {
            Some(t) => e.consume_surprise(t).unwrap_or(true),
            None => true,
        },
        Leaf::TargetIsLowHealth => target_is_low_health(e),
        Leaf::TargetIsUndergeared => e.find_target().is_some_and(|t| e.non_npc_player(t) && !e.has_high_level_weapon(t)),
        Leaf::IsTargetInWater => e.find_target().is_some_and(|t| e.non_npc_player(t) && e.visibility_status(t).is_some() && e.in_water_cached(t) == Some(true)),
        Leaf::HasBlackboardBool { key } => e.blackboard_has(key),
        Leaf::TargetLost { min_lost } => target_status(e).is_some_and(|s| !s.is_visible() && s.time_not_visible >= *min_lost),
        Leaf::TargetCamping => target_status(e).is_none_or(|s| s.is_camping),
        Leaf::Bark(_) => true,
        Leaf::TargetInRange { range } => {
            let p = e.find_target().and_then(|t| e.entity_position(t));
            p.is_some_and(|p| math::distance(p, e.owner_position()) <= *range)
        }
        Leaf::IsTargetRunning => e.find_target().is_some_and(|t| e.non_npc_player(t) && e.is_running(t)),
        Leaf::IsFlankedByTarget { previous } => is_flanked(e, previous),
        Leaf::IsNavmeshReady | Leaf::HeardNoise | Leaf::CanThrowGrenade | Leaf::IsMuzzleClear => return None,
    })
}
