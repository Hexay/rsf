//! `LivestockAnimal`'s reactions to harm: grudges, herd distress, the bull defending a trusted
//! player, and the familiarity a sensed player earns (or loses). Other animals are reached
//! through the host (`DefenceEnv::mate_*`), which runs these same members on them.

use super::herd::Mate;
use super::sync::SyncQueue;
use super::trust::{Player, TrustEnv};
use super::{Convars, Livestock};
use crate::math::{self, V3};
use rsf_unity::{arr, mathf};

/// `attacker as BaseCombatEntity` (non-null).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attacker {
    pub dead: bool,
    /// `attacker as LivestockAnimal`.
    pub livestock: Option<Mate>,
}

/// A `BasePlayer` as the senses hand it over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SensedPlayer {
    pub player: Player,
    pub dead: bool,
    pub sleeping: bool,
    pub position: V3,
    /// `modifiers.GetValue(LivestockHandling)`; None = `modifiers` null.
    pub handling_modifier: Option<f32>,
    pub seconds_since_attacked: f32,
    pub last_attacked_time: f32,
    pub last_attacker: Option<u64>,
}

/// `HitInfo` as `Hurt` reads it (`Initiator` / `InitiatorPlayer`, Unity-null as None).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hit {
    pub initiator: Option<u64>,
    pub initiator_player: Option<u64>,
}

pub trait DefenceEnv: TrustEnv + SyncQueue {
    fn combat_attacker(&mut self, id: u64) -> Option<Attacker>;
    /// `entity as BasePlayer`.
    fn player(&mut self, id: u64) -> Option<SensedPlayer>;
    /// `LivestockAnimal.AddFamiliarity` (rsf-server's port); the acquaintances after it.
    fn add_familiarity(&mut self, user_id: u64, seconds: f32) -> Option<Vec<super::Acquaintance>>;
    /// `TryGetComponent<SenseComponent>` + `CanTarget(id)`; None = no SenseComponent.
    fn sense_can_target(&mut self, id: u64) -> Option<bool>;
    fn sense_try_set_target(&mut self, id: u64);
    /// `BaseEntity.InSafeZone()`.
    fn in_safe_zone(&mut self) -> bool;
    /// `LivestockAnimal.StopLeading` (rsf-server's port).
    fn stop_leading(&mut self);
    /// `GetBuildingPrivilege(cached: true)`.
    fn building_privilege(&mut self) -> Option<u64>;
    /// `mate.OnHerdMateHurt(attacker, victim)` on another animal.
    fn mate_on_herd_mate_hurt(&mut self, mate: u64, attacker: Option<u64>, victim: u64);
    /// `mate.IsMyDependent(candidate)` on another animal.
    fn mate_is_my_dependent(&mut self, mate: u64, candidate: u64) -> bool;
    /// `mate.Spook()`.
    fn mate_spook(&mut self, mate: u64);
}

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.Spook
    pub fn spook(&mut self, now: f32) {
        self.last_loud_noise.set(now, 0.0);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.CanBeAnsweredFor
    fn can_be_answered_for(&self, env: &mut impl DefenceEnv, attacker: Option<u64>) -> Option<u64> {
        let id = attacker?;
        let a = env.combat_attacker(id)?;
        if a.dead || id == env.own_id() {
            return None;
        }
        match a.livestock {
            Some(m) if self.is_herd_mate(env, &m) => None,
            _ => Some(id),
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.RememberAggressor
    pub fn remember_aggressor(&mut self, env: &mut impl DefenceEnv, cv: &Convars, attacker: Option<u64>) {
        let Some(a) = self.can_be_answered_for(env, attacker) else { return };
        if !self.is_sore_at(env, cv, Some(a)) {
            self.penalty_charged = 0.0;
        }
        self.aggressor = Some(a);
        self.last_aggression.set(env.time(), 0.0);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ChargeFamiliarityPenalty
    /// `user_id` = the player's `userID` (None = null player).
    fn charge_familiarity_penalty(&mut self, env: &mut impl DefenceEnv, user_id: Option<u64>, penalty: f32) {
        let Some(u) = user_id else { return };
        if penalty <= self.penalty_charged {
            return;
        }
        self.acquaintances = env.add_familiarity(u, (0.0 -(f64::from(penalty) - f64::from(self.penalty_charged))) as f32);
        self.penalty_charged = penalty;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.OnHerdMateHurt
    pub fn on_herd_mate_hurt(&mut self, env: &mut impl DefenceEnv, cv: &Convars, attacker: Option<u64>, victim: Option<Mate>) {
        let Some(a) = self.can_be_answered_for(env, attacker) else { return };
        self.last_herd_distress.set(env.time(), 0.0);
        self.herd.herd_distress_attacker = Some(a);
        self.remember_aggressor(env, cv, attacker);
        let user = env.player(a).map(|p| p.player.user_id);
        self.charge_familiarity_penalty(env, user, cv.familiarity_distress_penalty);
        if victim.is_some_and(|v| self.is_my_dependent(env, &v)) {
            self.on_calf_threatened(env.time());
        }
        if env.sense_can_target(a) == Some(true) {
            env.sense_try_set_target(a);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.AlertHerdOfDistress
    fn alert_herd_of_distress(&self, env: &mut impl DefenceEnv, hit: Option<Hit>) {
        if self.params.distress_radius <= 0.0 || (self.is_male && self.is_adult()) {
            return;
        }
        let here = env.own_position();
        let me = env.own_id();
        for m in env.brains_in_sphere(here, self.params.distress_radius) {
            if !self.is_herd_mate(env, &m) {
                continue;
            }
            env.mate_on_herd_mate_hurt(m.id, hit.and_then(|h| h.initiator), me);
            if m.is_dependent() && !env.mate_is_my_dependent(m.id, me) {
                env.mate_spook(m.id);
            }
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.Hurt — after `base.Hurt(info)` (the host's).
    pub fn hurt(&mut self, env: &mut impl DefenceEnv, cv: &Convars, hit: Option<Hit>) {
        if env.in_safe_zone() {
            return;
        }
        if Self::is_leading(env) {
            env.stop_leading();
        }
        self.stop_curious_follow();
        self.remember_aggressor(env, cv, hit.and_then(|h| h.initiator));
        self.charge_familiarity_penalty(env, hit.and_then(|h| h.initiator_player), cv.familiarity_hurt_penalty);
        if hit.is_some_and(|h| h.initiator.is_some()) && !self.is_male && self.has_dependents_nearby(env) {
            self.on_calf_threatened(env.time());
        }
        self.alert_herd_of_distress(env, hit);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ScaleDamage — after `base.ScaleDamage(info)`; true =
    /// `info.damageTypes.ScaleAll(0f)`.
    pub fn scale_damage(env: &mut impl DefenceEnv, initiator: Option<u64>) -> bool {
        initiator.is_some_and(|i| i != env.own_id()) && env.in_safe_zone()
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TryDefendSensedPlayer
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn try_defend_sensed_player(&mut self, env: &mut impl DefenceEnv, cv: &Convars, p: &SensedPlayer) {
        if !self.is_male || !self.is_adult() || env.own_is_dead() {
            return;
        }
        let max_trust = cv.max_trust;
        if max_trust <= 0.0 || self.trust_of(env, cv, Some(p.player)) < max_trust {
            return;
        }
        let react = cv.defend_reaction_time;
        let last = self.last_defended_attack.unwrap_or(f32::NEG_INFINITY);
        if !(react <= 0.0) && !(p.seconds_since_attacked > react) && !(p.last_attacked_time <= last) {
            self.on_herd_mate_hurt(env, cv, p.last_attacker, None);
            self.last_defended_attack = Some(p.last_attacked_time);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.RefusesToTarget
    pub fn refuses_to_target(&self, env: &mut impl DefenceEnv, cv: &Convars, entity: Option<u64>) -> bool {
        let Some(p) = entity.and_then(|e| env.player(e)) else { return !self.is_sore_at(env, cv, entity) };
        if !self.is_male || !self.is_adult() {
            return false;
        }
        let max_trust = cv.max_trust;
        if max_trust > 0.0 {
            return self.trust_of(env, cv, Some(p.player)) >= max_trust;
        }
        false
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.OnPlayerSensed
    pub fn on_player_sensed(&mut self, env: &mut impl DefenceEnv, cv: &Convars, player: Option<SensedPlayer>, delta_time: f32) {
        let Some(p) = player else { return };
        if p.dead || delta_time <= 0.0 {
            return;
        }
        self.try_defend_sensed_player(env, cv, &p);
        if p.sleeping || self.is_sore_at(env, cv, Some(p.player.id)) {
            return;
        }
        let radius = cv.familiarity_radius;
        if radius <= 0.0 {
            return;
        }
        let d = arr::sqr_magnitude(math::sub(p.position, env.own_position()));
        if d > radius * radius {
            return;
        }
        let mut rate = mathf::max(0.0, cv.familiarity_rate);
        if let Some(m) = p.handling_modifier {
            rate = (f64::from(rate) * (1.0 + f64::from(mathf::max(0.0, m)))) as f32;
        }
        self.acquaintances = env.add_familiarity(p.player.user_id, delta_time * rate);
        self.track_trusted_nearby(env, cv, &p, d);
        self.try_adopt_home(env, cv, &p);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TrackTrustedNearby
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn track_trusted_nearby(&mut self, env: &mut impl DefenceEnv, cv: &Convars, p: &SensedPlayer, distance_sqr: f32) {
        if self.trust_of(env, cv, Some(p.player)) < cv.trust_to_follow {
            return;
        }
        let now = env.time();
        let current = self.trusted_nearby.filter(|&t| env.entity_exists(t));
        let fresh = self.trusted_nearby_seen.get(now) <= Self::trusted_nearby_timeout(cv);
        if !fresh || current == Some(p.player.id) || !(distance_sqr >= self.trusted_nearby_distance_sqr) {
            self.trusted_nearby = Some(p.player.id);
            self.trusted_nearby_distance_sqr = distance_sqr;
            self.trusted_nearby_seen.set(now, 0.0);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TryAdoptHome
    fn try_adopt_home(&mut self, env: &mut impl DefenceEnv, cv: &Convars, p: &SensedPlayer) {
        let now = env.time();
        if self.trust_of(env, cv, Some(p.player)) < cv.max_trust || self.life.last_adoption_check.get(now) < 5.0 {
            return;
        }
        self.life.last_adoption_check.set(now, 0.0);
        let Some(tc) = env.building_privilege() else { return };
        if env.cupboard_authed(tc, p.player.user_id) {
            self.set_home_tc(env, Some(tc));
        }
    }
}
