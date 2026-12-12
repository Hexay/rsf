//! `LivestockAnimal`'s memory of others: aggressors, herd distress, trust, home and breeding gates.

use super::{Convars, Livestock, LivestockEnv, Population};
use crate::math::V3;

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.ClearHerdDistress
    pub fn clear_herd_distress(&mut self, now: f32) {
        self.last_herd_distress.set(now, 100.0);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ClearSpook
    pub fn clear_spook(&mut self, now: f32) {
        self.last_loud_noise.set(now, 100.0);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.StopCuriousFollow
    pub fn stop_curious_follow(&mut self) {
        self.curious_about = None;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_HerdMateRecentlyHurt
    pub fn herd_mate_recently_hurt(&self, now: f32) -> bool {
        self.last_herd_distress.get(now) < 10.0
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_RecentlyHeardLoudNoise
    pub fn recently_heard_loud_noise(&self, now: f32) -> bool {
        self.last_loud_noise.get(now) < 10.0
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TryGetRememberedAggressor
    pub fn try_get_remembered_aggressor(&self, env: &mut impl LivestockEnv, cv: &Convars) -> Option<u64> {
        let grudge = cv.grudge_duration;
        if grudge <= 0.0 || self.last_aggression.get(env.time()) > grudge {
            return None;
        }
        let a = self.aggressor.filter(|&a| env.entity_exists(a))?;
        if env.is_dead(a) {
            return None;
        }
        Some(a)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_HomePosition
    pub fn home_position(&self, env: &mut impl LivestockEnv) -> V3 {
        match self.home_tc.and_then(|tc| env.entity_position(tc)) {
            Some(p) => p,
            None => self.home_position,
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsGrazingFromTrough
    pub fn is_grazing_from_trough(&self, env: &mut impl LivestockEnv) -> bool {
        self.grazing_trough.is_some_and(|t| env.entity_exists(t))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_TrustedNearbyTimeout
    pub fn trusted_nearby_timeout(cv: &Convars) -> f32 {
        cv.sense_max_refresh_interval * 2.0
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_NearbyTrustedPlayer
    pub fn nearby_trusted_player(&self, env: &mut impl LivestockEnv, cv: &Convars) -> Option<u64> {
        if self.trusted_nearby_seen.get(env.time()) > Self::trusted_nearby_timeout(cv) {
            return None;
        }
        self.trusted_nearby.filter(|&p| env.entity_exists(p))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_CuriousAbout
    /// `trust` = `TrustOf(curiousAbout)`.
    pub fn curious_about_now(&self, env: &mut impl LivestockEnv, cv: &Convars, trust: f32) -> Option<u64> {
        let p = self.curious_about;
        if !self.would_follow_out_of_curiosity(env, cv, p, trust) {
            return None;
        }
        p
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.StartCuriousFollow
    pub fn start_curious_follow(&mut self, env: &mut impl LivestockEnv, cv: &Convars) -> Option<u64> {
        self.curious_about = self.nearby_trusted_player(env, cv);
        self.curious_about
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_ActsCurious
    pub fn acts_curious(&self) -> bool {
        self.is_curious && self.is_dependent()
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.WouldFollowOutOfCuriosity
    /// `trust` = `TrustOf(player)` (the host's `Ls::trust_of`).
    pub fn would_follow_out_of_curiosity(&self, env: &mut impl LivestockEnv, cv: &Convars, player: Option<u64>, trust: f32) -> bool {
        let Some(p) = player.filter(|&p| env.entity_exists(p)) else { return false };
        if env.player_dead_sleeping_or_destroyed(p) {
            return false;
        }
        if env.own_is_dead() || Self::is_leading(env) || self.is_calving(env) || Self::is_sleeping(env) || env.is_night() {
            return false;
        }
        if self.need(super::Need::Fullness) < 0.7 {
            return false;
        }
        if trust < cv.trust_to_follow {
            return false;
        }
        let d = cv.curious_break_distance;
        if d <= 0.0 {
            return true;
        }
        let Some(pp) = env.entity_position(p) else { return false };
        let off = crate::math::sub(pp, env.own_position());
        crate::math::dot(off, off) <= d * d
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.AnyAcquaintanceAt
    pub fn any_acquaintance_at(&self, seconds: f32) -> bool {
        self.acquaintances.as_ref().is_some_and(|a| a.iter().any(|q| q.user_id != 0 && q.seconds >= seconds))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsFullyBonded
    pub fn is_fully_bonded(&self, cv: &Convars) -> bool {
        self.any_acquaintance_at(cv.max_trust)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_SpeciesAtCap
    pub fn species_at_cap(&self, cv: &Convars, pop: &Population) -> bool {
        let max = cv.max_per_species;
        max > 0 && pop.of(self.species) >= max
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TryGetHomeCupboard
    pub fn try_get_home_cupboard(&self, env: &mut impl LivestockEnv) -> Option<u64> {
        let tc = self.home_tc.filter(|&tc| env.entity_exists(tc))?;
        (!env.is_destroyed(tc)).then_some(tc)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_MayBreed
    pub fn may_breed(&self, env: &mut impl LivestockEnv, cv: &Convars, pop: &Population) -> bool {
        if self.is_fully_bonded(cv) && !self.breeding_paused && !self.species_at_cap(cv, pop) {
            if cv.breed_only_at_home {
                return self.try_get_home_cupboard(env).is_some();
            }
            return true;
        }
        false
    }
}
