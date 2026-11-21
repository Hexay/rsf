//! `LivestockAnimal`'s trust of a player: stored familiarity, or partial credit for housemates and
//! handlers, nothing for one it is sore at.

use super::herd::HerdEnv;
use super::{Convars, Livestock};

/// A `BasePlayer` as trust reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Player {
    pub id: u64,
    pub user_id: u64,
    /// `currentTeam` (0 = none).
    pub current_team: u64,
}

pub trait TrustEnv: HerdEnv {
    /// `player.modifiers.GetValue(LivestockHandling) > 0`; None = `modifiers` null.
    fn has_livestock_handling(&mut self, player: u64) -> Option<bool>;
    /// `BuildingPrivlidge.IsAuthed(userID)` / `recentGroupMembers.ContainsKey(userID)`.
    fn cupboard_authed(&mut self, tc: u64, user_id: u64) -> bool;
    fn cupboard_recent_group_member(&mut self, tc: u64, user_id: u64) -> bool;
    /// `RelationshipManager.ServerInstance != null`.
    fn has_relationship_manager(&mut self) -> bool;
    /// `FindPlayersTeam(userId)?.teamID`.
    fn team_of(&mut self, user_id: u64) -> Option<u64>;
}

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.TrustOf
    pub fn trust_of(&self, env: &mut impl TrustEnv, cv: &Convars, player: Option<Player>) -> f32 {
        let Some(p) = player else { return 0.0 };
        if self.is_sore_at(env, cv, Some(p.id)) {
            return 0.0;
        }
        self.stored_seconds_for(p.user_id).max(self.partial_credit_for(env, cv, p))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsSoreAt
    pub fn is_sore_at(&self, env: &mut impl HerdEnv, cv: &Convars, entity: Option<u64>) -> bool {
        let Some(e) = entity else { return false };
        if self.try_get_remembered_aggressor(env, cv) == Some(e) {
            return true;
        }
        self.try_get_herd_distress_attacker(env) == Some(e)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.PartialCreditFor
    fn partial_credit_for(&self, env: &mut impl TrustEnv, cv: &Convars, p: Player) -> f32 {
        self.housemate_credit_for(env, cv, p).max(Self::handling_credit_for(env, cv, p))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.HandlingCreditFor
    fn handling_credit_for(env: &mut impl TrustEnv, cv: &Convars, p: Player) -> f32 {
        let floor = cv.calmed_trust_floor;
        if floor <= 0.0 {
            return 0.0;
        }
        match env.has_livestock_handling(p.id) {
            Some(true) => floor,
            _ => 0.0,
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.HousemateCreditFor
    fn housemate_credit_for(&self, env: &mut impl TrustEnv, cv: &Convars, p: Player) -> f32 {
        let floor = cv.trust_floor;
        let Some(acq) = self.acquaintances.as_ref().filter(|_| floor > 0.0) else { return 0.0 };
        if let Some(tc) = self.try_get_home_cupboard(env)
            && (env.cupboard_authed(tc, p.user_id) || env.cupboard_recent_group_member(tc, p.user_id))
        {
            return floor;
        }
        if !env.has_relationship_manager() || p.current_team == 0 {
            return 0.0;
        }
        for a in acq {
            let short = a.seconds < cv.trust_to_lead;
            if a.user_id != 0 && !short && env.team_of(a.user_id) == Some(p.current_team) {
                return floor;
            }
        }
        0.0
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.StoredSecondsFor
    pub fn stored_seconds_for(&self, user_id: u64) -> f32 {
        if user_id == 0 {
            return 0.0;
        }
        self.acquaintances.iter().flatten().find(|a| a.user_id == user_id).map_or(0.0, |a| a.seconds)
    }
}
