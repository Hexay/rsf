//! `SenseComponent`'s decision layer: teams and stances, who can be targeted, the current target
//! and target choice. Perception itself (vision cones, LOS, hearing, the memory's clarity) is the
//! host's: it hands over the entity facts [`Facts`] and the memory entries [`Seen`].

use crate::math::{self, V3};
use crate::sense::lock::{LockHandle, LockState};

/// `NPCStance`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stance {
    #[default]
    Ignore,
    Attack,
    Fear,
}

impl Stance {
    pub fn from_i64(v: i64) -> Self {
        match v {
            1 => Self::Attack,
            2 => Self::Fear,
            _ => Self::Ignore,
        }
    }
}

/// `NPCTeam` (a ScriptableObject; teams are told apart by name).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Team {
    pub name: String,
    pub players: Stance,
    pub attackers: Stance,
    pub attacks: Vec<String>,
    pub fears: Vec<String>,
}

impl Team {
    /// port: Rust.Ai.Gen2.NPCTeam.StanceToward
    pub fn stance_toward(&self, other: Option<&str>) -> Stance {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.NPCTeam.StanceToward");
        match other {
            None => Stance::Ignore,
            Some(o) if o == self.name => Stance::Ignore,
            Some(o) if self.fears.iter().any(|f| f == o) => Stance::Fear,
            Some(o) if self.attacks.iter().any(|a| a == o) => Stance::Attack,
            Some(_) => Stance::Ignore,
        }
    }
}

/// What `CanTarget`/`StanceToward` read of an entity.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    pub id: u64,
    /// `ToPlayer() != null`.
    pub player: bool,
    pub npc: bool,
    pub destroyed: bool,
    pub transfer_protected: bool,
    pub dead: bool,
    pub in_safe_zone: bool,
    /// Its `SenseComponent`'s team.
    pub team: Option<String>,
    pub position: V3,
    /// A plugin's OnNpcTarget refused it to the asking brain (the host's answer; false without one).
    pub plugin_refused: bool,
    /// A player under the host's `ai.ignoreplayers` or on `SimpleAIMemory.PlayerIgnoreList`.
    pub ignored: bool,
}

impl Facts {
    /// port: Rust.Ai.Gen2.BaseEntityTargettingExtensions.IsNonNpcPlayer
    pub fn non_npc_player(&self) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.BaseEntityTargettingExtensions.IsNonNpcPlayer");
        self.player && !self.npc
    }

    /// port: Rust.Ai.Gen2.BaseEntityTargettingExtensions.IsNpcPlayer
    pub fn npc_player(&self) -> bool {
        self.player && self.npc
    }

    /// port: Rust.Ai.Gen2.BaseEntityTargettingExtensions.ToNonNpcPlayer
    pub fn to_non_npc_player(&self) -> Option<u64> {
        self.non_npc_player().then_some(self.id)
    }
}

/// A memory entry (`VisibilityStatus`) as targeting reads it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    pub facts: Facts,
    pub clarity: f32,
    pub time_visible: f32,
    pub time_not_visible: f32,
    pub predicted: V3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Senses {
    pub team: Option<Team>,
    pub target: Option<u64>,
    pub last_target_time: Option<f64>,
    pub last_switch_to_aggressor: Option<f64>,
    /// `recentAttackers`, in insertion order.
    pub recent_attackers: Vec<(u64, f64)>,
    pub forget_after: f32,
    pub targeting_cooldown: f32,
    pub switch_cooldown: f32,
    /// `ai.ignoreplayers`.
    pub ignore_players: bool,
    /// `lockState`.
    pub locks: LockState,
    /// `_agent != null`: its lazy `Agent` getter ran (GetEyeTransform with an LKP).
    pub agent_cached: bool,
}

impl Default for Senses {
    fn default() -> Self {
        Self {
            team: None,
            target: None,
            last_target_time: None,
            last_switch_to_aggressor: None,
            recent_attackers: Vec::new(),
            forget_after: 30.0,
            targeting_cooldown: 5.0,
            switch_cooldown: 5.0,
            ignore_players: false,
            locks: LockState::default(),
            agent_cached: false,
        }
    }
}

impl Senses {
    /// port: Rust.Ai.Gen2.SenseComponent.HurtUsRecently
    pub fn hurt_us_recently(&self, id: u64, now: f64) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.HurtUsRecently");
        self.recent_attackers.iter().find(|a| a.0 == id).is_some_and(|a| now - a.1 < f64::from(self.forget_after))
    }

    /// port: Rust.Ai.Gen2.SenseComponent.InSameTeam
    /// `other.team` = its `SenseComponent`'s team (None: no component); teams compare by name.
    pub fn in_same_team(&self, other: &Facts) -> bool {
        self.in_same_team_as(other.team.as_deref())
    }

    /// `in_same_team` against the other's team name.
    pub fn in_same_team_as(&self, other: Option<&str>) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.InSameTeam");
        self.team.as_ref().is_some_and(|t| other == Some(t.name.as_str()))
    }

    /// port: Rust.Ai.Gen2.SenseComponent.ForgetOldAttackers
    /// `valid(id)` = the attacker `IsValid`.
    pub fn forget_old_attackers(&mut self, valid: impl Fn(u64) -> bool, now: f64) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.ForgetOldAttackers");
        let forget = f64::from(self.forget_after);
        self.recent_attackers.retain(|&(id, t)| valid(id) && now - t < forget);
    }

    /// port: Rust.Ai.Gen2.SenseComponent.LockCurrentTarget
    pub fn lock_current_target(&mut self) -> LockHandle {
        self.locks.add_lock()
    }

    /// port: Rust.Ai.Gen2.SenseComponent.UnlockTarget
    pub fn unlock_target(&mut self, handle: &mut Option<LockHandle>) -> bool {
        self.locks.remove_lock(handle)
    }

    /// port: Rust.Ai.Gen2.SenseComponent.NoteAttacker
    /// (`BaseNPC2.Hurt`, before the damage); `me` = our net id.
    pub fn note_attacker(&mut self, a: &Facts, me: u64, now: f64) {
        if a.id == me || self.in_same_team(a) {
            return;
        }
        match self.recent_attackers.iter_mut().find(|x| x.0 == a.id) {
            Some(x) => x.1 = now,
            None => self.recent_attackers.push((a.id, now)),
        }
    }

    /// port: Rust.Ai.Gen2.SenseComponent.StanceToward
    pub fn stance_toward(&self, e: &Facts, now: f64) -> Stance {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.StanceToward");
        let Some(team) = &self.team else { return Stance::Ignore };
        let s = if e.non_npc_player() { team.players } else { team.stance_toward(e.team.as_deref()) };
        if s == Stance::Ignore && self.hurt_us_recently(e.id, now) { team.attackers } else { s }
    }

    /// port: Rust.Ai.Gen2.SenseComponent.CanTarget
    /// `e` None = not valid (null, or no `net`).
    pub fn can_target(&self, e: Option<&Facts>, now: f64) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.CanTarget");
        let Some(e) = e else { return false };
        if e.transfer_protected || e.destroyed || !(e.non_npc_player() || e.npc) || (e.player && e.npc) || e.dead {
            return false;
        }
        if self.stance_toward(e, now) == Stance::Ignore || (e.npc && e.in_safe_zone) {
            return false;
        }
        !(e.player && self.ignore_players) && !e.ignored && !e.plugin_refused
    }

    /// `ClearTarget` without the validity check or `forget` (full port: `Sight::clear_target`).
    pub fn clear_target(&mut self) {
        if self.target.is_some() {
            self.last_target_time = None;
            self.target = None;
        }
    }

    /// `FindTarget` over the facts alone (full port: `Sight::find_target`); `facts` = the target's.
    pub fn find_target(&mut self, facts: Option<&Facts>, now: f64) -> Option<u64> {
        if !self.can_target(facts, now) {
            self.clear_target();
            return None;
        }
        self.target
    }

    /// port: Rust.Ai.Gen2.SenseComponent.get_ShouldRefreshFast
    pub fn should_refresh_fast(&self, has_player_in_vicinity: bool, target_is_non_npc_player: bool) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.get_ShouldRefreshFast");
        has_player_in_vicinity || (self.target.is_some() && target_is_non_npc_player)
    }

    /// port: Rust.Ai.Gen2.SenseComponent.get_ChangedTargetRecently
    pub fn changed_recently(&self, now: f64) -> bool {
        self.target.is_some() && self.last_target_time.is_some_and(|t| now - t < f64::from(self.targeting_cooldown))
    }

    /// port: Rust.Ai.Gen2.SenseComponent.get_SwitchedTargetToFocusAggressorRecently
    pub fn switched_recently(&self, now: f64) -> bool {
        self.target.is_some() && self.last_switch_to_aggressor.is_some_and(|t| now - t < f64::from(self.switch_cooldown))
    }

    /// port: Rust.Ai.Gen2.SenseComponent.TrySetTarget
    pub fn try_set_target(&mut self, new: Option<&Facts>, bypass_cooldown: bool, now: f64) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.TrySetTarget");
        if self.locks.is_locked() {
            return false;
        }
        let Some(n) = new else {
            self.clear_target();
            return true;
        };
        if self.target == Some(n.id) {
            return true;
        }
        if !self.can_target(Some(n), now) || (self.target.is_some() && !bypass_cooldown && self.changed_recently(now)) {
            return false;
        }
        self.last_target_time = Some(now);
        self.target = Some(n.id);
        true
    }

    /// port: Rust.Ai.Gen2.SenseComponent.TickTargeting
    /// `target` = the current target's facts; `memory` in the dictionary's order; `distance` =
    /// `baseEntity.Distance(p)` (to the closest point of our bounds).
    pub fn tick_targeting(&mut self, target: Option<&Facts>, memory: &[Seen], distance: impl Fn(V3) -> f32, now: f64) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.TickTargeting");
        if self.target.is_some() && !self.can_target(target, now) {
            self.clear_target();
        }
        if self.switched_recently(now) || self.changed_recently(now) {
            return;
        }
        let mut best: Option<&Seen> = None;
        let mut best_score = f32::NEG_INFINITY;
        // Gotcha: vanilla scores every aware entity and TrySetTarget refuses an untargetable best; no fallback to the next
        for m in memory {
            if m.clarity < 1.0 {
                continue;
            }
            let visible = m.time_visible > 0.0;
            let lkp = if visible { m.facts.position } else { m.predicted };
            let d = distance(lkp);
            let mut s = 0.0f32;
            if visible && d < 3.0 {
                s += 1000.0;
            }
            s = (f64::from(s) + f64::from(math::remap_clamped(m.time_not_visible, 0.0, 10.0, 1.0, 0.0)) * 100.0) as f32;
            s += math::remap_clamped(d, 0.0, 50.0, 1.0, 0.0);
            if s > best_score {
                best_score = s;
                best = Some(m);
            }
        }
        if let Some(b) = best {
            let f = b.facts.clone();
            self.try_set_target(Some(&f), false, now);
        }
    }
}
