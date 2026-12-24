//! `LivestockAnimal` (Gen2 farm animals): the state its queries and small mutators read. The
//! needs queue, FSM states, breeding and the genome are not ported; the host answers entity reads
//! through [`LivestockEnv`].

pub mod census;
mod config;
pub mod corpse;
pub mod defence;
pub mod footprint;
pub mod gates;
pub mod genome;
pub mod herd;
mod herd_tick;
mod husbandry;
pub mod life;
pub mod lineage;
pub mod names;
pub mod overgrazing;
pub mod persist;
pub mod produce;
pub mod shear;
pub mod syncvars;
mod pose;
mod social;
pub mod specials;
pub mod sync;
pub mod transfer;
pub mod trust;

pub use config::*;
pub use life::{ConditionEnv, Life, LifeEnv};
pub use lineage::Lineage;

use std::collections::HashMap;

use crate::math::V3;
use crate::timer::{PersistentTimer, TimeSince, TimeUntil};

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
    /// The animal's own net id.
    fn own_id(&self) -> u64;
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Livestock {
    pub params: Params,
    pub age: AgeStage,
    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsMale — the setter also queues the syncvar (the host's).
    pub is_male: bool,
    pub species: Option<Species>,
    /// port: Rust.Ai.Gen2.LivestockAnimal.get_DecayStarted
    /// port: Rust.Ai.Gen2.LivestockAnimal.set_DecayStarted
    pub decay_started: bool,
    /// port: Rust.Ai.Gen2.LivestockAnimal.get_BreedingPaused
    pub breeding_paused: bool,
    pub startled: bool,
    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsCurious
    /// port: Rust.Ai.Gen2.LivestockAnimal.set_IsCurious
    pub is_curious: bool,
    pub calf_ever_threatened: bool,
    /// `needs[i].NeedValue`.
    pub needs: Vec<f32>,
    /// `needs[i].NextTick`.
    pub need_ticks: Vec<f32>,
    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsFindingItsFeet
    pub finding_its_feet: bool,
    pub breed_cooldown: PersistentTimer,
    pub penalty_charged: f32,
    /// `lastDefendedAttack`; None = its initial `float.NegativeInfinity`.
    pub last_defended_attack: Option<f32>,
    pub trusted_nearby_distance_sqr: f32,
    /// `Father` (`EntityRef` uid; 0 = unset).
    pub father: u64,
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
    pub trough_fullness_stored: f32,
    /// `__sync_*` (setters in `sync.rs`).
    /// port: Rust.Ai.Gen2.LivestockAnimal.Genes
    pub genes: i32,
    /// port: Rust.Ai.Gen2.LivestockAnimal.AnimalName
    pub animal_name: Option<String>,
    pub pregnant_partner: Option<u64>,
    pub pregnant_partner_genes: i32,
    pub leading_player: Option<u64>,
    pub lineage: Lineage,
    pub life: Life,
    pub herd: herd::Herd,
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
    pub fn lifespan_scale(&self, cv: &Convars) -> f32 {
        if !self.is_adult() {
            return 1.0;
        }
        genome::gene_scale(self.genes, Gene::Longevity, cv)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_AgeLifetime
    pub fn age_lifetime(&self, cv: &Convars) -> f32 {
        let scale = self.lifespan_scale(cv);
        (f64::from(self.params.time_to_grow) * f64::from(scale) * f64::from(cv.age_scale)) as f32
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_AgeFraction
    pub fn age_fraction(&self, env: &mut impl LivestockEnv, cv: &Convars) -> f32 {
        if !self.aging_enabled(cv) || !self.is_adult() || !self.age_timer.is_running() {
            return 0.0;
        }
        let life = self.age_lifetime(cv);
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
