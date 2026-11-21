//! `LivestockAnimal`'s herd state: the shared flee heading, packing and personal space, the calf
//! threat, needs helpers and head-down flags.

use super::footprint::sqr_magnitude;
use super::herd::HerdEnv;
use super::{Convars, Livestock, LivestockEnv, Need, flags};
use crate::math::{self, V3};

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.TryGetHerdFleeHeading
    pub fn try_get_herd_flee_heading(&self, now: f32) -> (bool, V3) {
        let h = self.herd.herd_flee_heading;
        (self.herd.has_herd_flee_heading && self.herd.herd_flee_heading_set.get(now) < 10.0, h)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.PublishHerdFleeHeading — returns the herd mates (ids)
    /// that must `adopt_herd_flee_heading` the same heading.
    pub fn publish_herd_flee_heading(&mut self, env: &mut impl HerdEnv, heading: V3) -> Vec<u64> {
        let h = [heading[0], 0.0, heading[2]];
        if sqr_magnitude(h) < 0.0001 {
            return Vec::new();
        }
        let h = math::normalized(h);
        self.adopt_herd_flee_heading(env.time(), h);
        if self.params.social_search_radius <= 0.0 {
            return Vec::new();
        }
        let here = env.own_position();
        let mates = env.brains_in_sphere(here, self.params.social_search_radius);
        mates.into_iter().filter(|m| self.is_herd_mate(env, m)).map(|m| m.id).collect()
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.AdoptHerdFleeHeading
    pub fn adopt_herd_flee_heading(&mut self, now: f32, heading: V3) {
        self.herd.herd_flee_heading = heading;
        self.herd.herd_flee_heading_set.set(now, 0.0);
        self.herd.has_herd_flee_heading = true;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.CountPackingNeighbours
    pub fn count_packing_neighbours(&self, env: &mut impl HerdEnv) -> f32 {
        let r = self.params.packing_radius;
        if r <= 0.0 {
            return 0.0;
        }
        let here = env.own_position();
        let mates = env.brains_in_sphere(here, r);
        let r2 = (f64::from(r) * f64::from(r)) as f32;
        let mut n = 0.0f32;
        for m in mates {
            if m.id == env.own_id() || m.destroyed || m.dead {
                continue;
            }
            let v = math::sub(m.position, here);
            let other_storey = v[1].abs() > self.params.packing_height;
            if !other_storey && sqr_magnitude([v[0], 0.0, v[2]]) <= r2 {
                n += m.adult_equivalent.max(0.0);
            }
        }
        n
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TickPersonalSpace — `need` = `needs[PersonalSpace]`.
    pub fn tick_personal_space(&mut self, env: &mut impl HerdEnv, cv: &Convars, seconds: f32) {
        let mates = self.count_herd_mates(env, cv);
        if self.params.personal_space_change_rate <= 0.0 || env.is_night() || Self::is_sleeping(env) {
            return;
        }
        self.herd.last_herd_load_target = self.herd_load_target(mates);
        let packing = self.count_packing_neighbours(env);
        self.herd.last_packing_target = self.packing_target(packing);
        let target = self.herd.last_herd_load_target.min(self.herd.last_packing_target);
        let i = Need::PersonalSpace as usize;
        if let Some(v) = self.needs.get_mut(i) {
            let step = (f64::from(self.params.personal_space_change_rate) * f64::from(seconds)) as f32;
            *v = math::move_towards(*v, target, step);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.OnCalfThreatened
    pub fn on_calf_threatened(&mut self, now: f32) {
        self.last_calf_threat.set(now, 0.0);
        self.calf_ever_threatened = true;
        self.clear_spook(now);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ForgetCalfThreat
    pub fn forget_calf_threat(&mut self) {
        self.calf_ever_threatened = false;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TryGetHerdDistressAttacker
    pub fn try_get_herd_distress_attacker(&self, env: &mut impl HerdEnv) -> Option<u64> {
        if !self.herd_mate_recently_hurt(env.time()) {
            return None;
        }
        let a = self.herd.herd_distress_attacker.filter(|&a| env.entity_exists(a))?;
        if env.is_dead(a) { None } else { Some(a) }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_WantsToBeAlone
    pub fn wants_to_be_alone(&self, env: &mut impl HerdEnv) -> bool {
        Self::is_pregnant(env) || env.fsm_wants_to_be_alone()
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsPregnant
    pub fn is_pregnant(env: &impl LivestockEnv) -> bool {
        env.has_flag(flags::CALVING)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsVeryHappy
    pub fn is_very_happy(&self, cv: &Convars) -> bool {
        self.contentment() >= cv.frisky_threshold
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_ExpectedFullnessCeiling
    pub fn expected_fullness_ceiling(&self) -> f32 {
        if !self.herd.last_helping_from_trough {
            return 1.0;
        }
        math::clamp01(self.params.trough_fullness_ceiling)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.NeedsFood
    pub fn needs_food(&self) -> bool {
        self.need(Need::Fullness) <= (f64::from(self.params.consume_threshold) * f64::from(self.expected_fullness_ceiling())) as f32
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.RecordHelpingSource
    pub fn record_helping_source(&mut self, from_trough: bool) {
        self.herd.last_helping_from_trough = from_trough;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.DecayRatePerSecond
    pub fn decay_rate_per_second(&self, need: Need) -> f32 {
        match need {
            Need::Fullness => self.params.fullness_decay_rate.max(0.0),
            Need::Hydration => self.params.hydration_decay_rate.max(0.0),
            Need::PersonalSpace => 0.0,
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SetHeadDownFlag
    pub fn set_head_down_flag(&mut self, env: &mut impl LivestockEnv, flag: u32, down: bool) {
        if env.has_flag(flag) != down {
            if !down {
                self.head_coming_up_for.set(env.time(), 0.0);
            }
            env.set_flag_networked(flag, down);
        }
    }
}
