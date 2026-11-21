//! `LivestockAnimal` (Gen2 farm animals): the state its queries and small mutators read. The
//! needs queue, FSM states, breeding and the genome are not ported; the host answers entity reads
//! through [`LivestockEnv`].

mod pose;
mod social;

use std::collections::HashMap;

use crate::math::V3;
use crate::timer::{PersistentTimer, TimeSince, TimeUntil};

/// `BaseEntity.Flags` the class reads.
pub mod flags {
    pub const LEADING: u32 = 0x8000; // Reserved7
    pub const GRAZING: u32 = 0x10000; // Reserved8
    pub const CALVING: u32 = 0x40000; // Reserved10
    pub const SLEEPING: u32 = 0x80000; // Reserved11
    pub const DRINKING: u32 = 0x400000; // Reserved13
    pub const RESTING: u32 = 0x4000000; // Reserved14
    pub const LEADABLE: u32 = 0x10000000; // Reserved16
    pub const LYING_IN: u32 = 0x20000000; // Reserved17
}

/// `LivestockAnimal.DayActivity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayActivity {
    Idling,
    Grazing,
    Resting,
    Other,
}

/// `LivestockAnimal.AgeStage`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AgeStage {
    Infant,
    #[default]
    Adult,
}

/// `LivestockAnimal.Need` (index into `needs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Fullness,
    PersonalSpace,
    Hydration,
}

/// `LivestockGene` (only those the ported reads name).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gene {
    Longevity,
}

/// `ConVar.Livestock` (defaults).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Convars {
    pub age_scale: f32,
    pub max_per_species: i32,
    pub breed_only_at_home: bool,
    pub grudge_duration: f32,
    pub motherly_duration: f32,
    pub max_trust: f32,
    /// `SenseComponent.maxRefreshIntervalSeconds`.
    pub sense_max_refresh_interval: f32,
    pub trust_to_follow: f32,
    pub curious_break_distance: f32,
}

impl Default for Convars {
    fn default() -> Self {
        Self {
            age_scale: 1.0,
            max_per_species: 300,
            breed_only_at_home: false,
            grudge_duration: 45.0,
            motherly_duration: 300.0,
            max_trust: 900.0,
            sense_max_refresh_interval: 1.0,
            trust_to_follow: 5.0,
            curious_break_distance: 20.0,
        }
    }
}

/// The prefab's serialized fields (class defaults).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    pub starving_threshold: f32,
    pub day_budget_window: f32,
    pub old_age_rest_duration_scale: f32,
    pub lie_down_duration: f32,
    pub bed_down_duration: f32,
    pub raise_head_duration: f32,
    pub calving_lie_down_seconds: f32,
    pub time_to_grow: f32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            starving_threshold: 0.2,
            day_budget_window: 300.0,
            old_age_rest_duration_scale: 4.0,
            lie_down_duration: 5.2,
            bed_down_duration: 8.2,
            raise_head_duration: 1.7,
            calving_lie_down_seconds: 45.0,
            time_to_grow: 0.0,
        }
    }
}

/// `LivestockSpecies` asset, by the host's handle.
pub type Species = u32;

/// `LivestockAnimal.populationBySpecies`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Population(pub HashMap<Species, i32>);

impl Population {
    /// port: Rust.Ai.Gen2.LivestockAnimal.PopulationOf
    pub fn of(&self, species: Option<Species>) -> i32 {
        species.and_then(|s| self.0.get(&s).copied()).unwrap_or(0)
    }
}

/// `LivestockAnimal.Acquaintance`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Acquaintance {
    pub user_id: u64,
    pub seconds: f32,
}

/// What the ported members read beyond the animal's own fields. Entity ids are net ids;
/// `EntityRef.Get` = `entity_exists`.
pub trait LivestockEnv {
    /// `Time.time`.
    fn time(&self) -> f32;
    /// `BaseEntity.HasFlag`.
    fn has_flag(&self, flag: u32) -> bool;
    /// `StartSetFlags(FlagsUpdateMode.SendNetworkUpdate).Set(flag, value)`.
    fn set_flag_networked(&mut self, flag: u32, value: bool);
    /// `TOD_Sky.Instance.IsNight`.
    fn is_night(&self) -> bool;
    fn entity_exists(&mut self, id: u64) -> bool;
    /// `transform.position` of a live entity.
    fn entity_position(&mut self, id: u64) -> Option<V3>;
    /// `BaseNetworkable.IsDestroyed`.
    fn is_destroyed(&mut self, id: u64) -> bool;
    /// `BaseCombatEntity.IsDead`.
    fn is_dead(&mut self, id: u64) -> bool;
    /// The animal's own `IsDead()`.
    fn own_is_dead(&mut self) -> bool;
    fn own_position(&mut self) -> V3;
    /// `player.IsDead() || player.IsSleeping() || player.IsDestroyed`.
    fn player_dead_sleeping_or_destroyed(&mut self, id: u64) -> bool;
    /// `LivestockAnimal.GeneScale` of the animal's genome.
    // TODO(exact): GeneScale/GeneScaleOf/LivestockGeneRange.TraitFor unported (the genome).
    fn gene_scale(&mut self, gene: Gene) -> f32;
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Livestock {
    pub params: Params,
    pub age: AgeStage,
    pub is_male: bool,
    pub species: Option<Species>,
    pub decay_started: bool,
    pub breeding_paused: bool,
    pub startled: bool,
    pub is_curious: bool,
    pub calf_ever_threatened: bool,
    /// `needs[i].NeedValue`.
    pub needs: Vec<f32>,
    pub activity_weights: Option<Vec<f32>>,
    pub acquaintances: Option<Vec<Acquaintance>>,
    pub age_timer: PersistentTimer,
    pub pregnancy_timer: PersistentTimer,
    pub pose_held_for: TimeSince,
    pub on_its_feet_in: TimeUntil,
    pub head_coming_up_for: TimeSince,
    pub last_loud_noise: TimeSince,
    pub last_aggression: TimeSince,
    pub last_herd_distress: TimeSince,
    pub last_calf_threat: TimeSince,
    pub trusted_nearby_seen: TimeSince,
    pub trusted_nearby: Option<u64>,
    pub curious_about: Option<u64>,
    pub aggressor: Option<u64>,
    pub home_tc: Option<u64>,
    pub home_position: V3,
    pub grazing_trough: Option<u64>,
}

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.SetNetworkedFlag
    pub fn set_networked_flag(env: &mut impl LivestockEnv, flag: u32, value: bool) {
        env.set_flag_networked(flag, value);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.GetNeed
    pub fn need(&self, need: Need) -> f32 {
        self.needs.get(need as usize).copied().unwrap_or(0.0)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsStarving
    pub fn is_starving(&self) -> bool {
        self.need(Need::Fullness) <= self.params.starving_threshold
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TickDayBudget
    pub fn tick_day_budget(&mut self, env: &impl LivestockEnv, activity: DayActivity, delta_time: f32) {
        let window = self.params.day_budget_window.max(1.0);
        let Some(w) = self.activity_weights.as_mut() else { return };
        if delta_time <= 0.0 || env.is_night() || Self::is_sleeping(env) {
            return;
        }
        let decay = f64::from((f64::from(-delta_time) / f64::from(window)) as f32).exp() as f32;
        for x in w.iter_mut() {
            *x *= decay;
        }
        // Gotcha: vanilla indexes by the enum; a short array throws there.
        w[activity as usize] += delta_time;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsAdult
    pub fn is_adult(&self) -> bool {
        self.age == AgeStage::Adult
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsDependent
    pub fn is_dependent(&self) -> bool {
        if self.is_male {
            return !self.is_adult();
        }
        true
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_AgingEnabled
    pub fn aging_enabled(&self, cv: &Convars) -> bool {
        self.params.time_to_grow > 0.0 && cv.age_scale > 0.0
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_LifespanScale
    pub fn lifespan_scale(&self, env: &mut impl LivestockEnv) -> f32 {
        if !self.is_adult() {
            return 1.0;
        }
        env.gene_scale(Gene::Longevity)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_AgeLifetime
    pub fn age_lifetime(&self, env: &mut impl LivestockEnv, cv: &Convars) -> f32 {
        let scale = self.lifespan_scale(env);
        (f64::from(self.params.time_to_grow) * f64::from(scale) * f64::from(cv.age_scale)) as f32
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_AgeFraction
    pub fn age_fraction(&self, env: &mut impl LivestockEnv, cv: &Convars) -> f32 {
        if !self.aging_enabled(cv) || !self.is_adult() || !self.age_timer.is_running() {
            return 0.0;
        }
        let life = self.age_lifetime(env, cv);
        if life.is_nan() || life <= 0.0 {
            return 0.0;
        }
        let rem = self.age_timer.remaining(env.time());
        crate::math::clamp01((1.0 - f64::from(rem) / f64::from(life)) as f32)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_AgeRestDurationScale
    pub fn age_rest_duration_scale(&self, env: &mut impl LivestockEnv, cv: &Convars) -> f32 {
        let t = self.age_fraction(env, cv);
        crate::math::lerp(1.0, self.params.old_age_rest_duration_scale.max(1.0), t)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsCarrying
    pub fn is_carrying(&self) -> bool {
        self.pregnancy_timer.is_running()
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsAboutToCalve
    pub fn is_about_to_calve(&self, now: f32) -> bool {
        self.pregnancy_timer.is_running() && self.pregnancy_timer.remaining(now) <= self.params.calving_lie_down_seconds
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsCalving
    pub fn is_calving(&self, env: &impl LivestockEnv) -> bool {
        if env.has_flag(flags::CALVING) {
            if !self.is_about_to_calve(env.time()) {
                return !self.is_carrying();
            }
            return true;
        }
        false
    }
}
