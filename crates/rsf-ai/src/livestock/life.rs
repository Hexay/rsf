//! `LivestockAnimal`'s life cycle: `ServerInit`, aging, frailty, familiarity, home and sleep
//! (condition and dung: `husbandry.rs`). Timers start and stop through the host
//! (`PersistentTimer.Start`/`Stop` invoke on the owner), which mirrors them into the animal's
//! `PersistentTimer` fields.

use super::names::{NameEnv, Names};
use super::specials::Specials;
use super::sync::SyncQueue;
use super::{AgeStage, Convars, Livestock, LivestockEnv, Population, SexForm, genome};
use crate::math::{self, V3};
use crate::rng::Draws;
use crate::timer::{PersistentTimer, TimeSince};

/// `LivestockAnimal.AgeTimerId` … `DungTimerId`.
pub const AGE_TIMER_ID: i32 = 1;
pub const PREGNANCY_TIMER_ID: i32 = 2;
pub const BREED_COOLDOWN_TIMER_ID: i32 = 3;
pub const DUNG_TIMER_ID: i32 = 4;

/// The life-cycle fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Life {
    pub condition_seconds_spent: f32,
    pub condition_seconds_skipped: f32,
    pub condition_unsent_health: f32,
    pub dung_timer: PersistentTimer,
    pub sleep_fraction: f32,
    pub last_needs_tick: TimeSince,
    pub last_adoption_check: TimeSince,
    pub probation_credited: TimeSince,
    pub last_familiarity_tick: TimeSince,
    /// port: Rust.Ai.Gen2.LivestockAnimal.IsBeingPurchased
    pub is_being_purchased: bool,
}

/// What the condition tick (`TickCondition`, `SetCondition`) touches: the entity's health.
pub trait ConditionEnv: LivestockEnv {
    /// `BaseCombatEntity.MaxHealth()` / `Health()` / `SetHealth`.
    fn max_health(&mut self) -> f32;
    fn health(&mut self) -> f32;
    fn set_health(&mut self, v: f32);
    /// `Die(hitInfo)`; `hunger` = `DamageType.Hunger` amount of `DieOfNeglect`'s hit, None = `Die()`.
    fn die(&mut self, hunger: Option<f32>);
}

/// What the life cycle does to the entity and the world.
pub trait LifeEnv: ConditionEnv + NameEnv + Draws + SyncQueue {
    /// `LogEntry(RustLog.EntryType.Combat, level, msg)`.
    fn log_combat(&mut self, level: i32, msg: &str);
    /// `PersistentTimer.Start(seconds)` / `Stop()` of timer `id`.
    fn start_timer(&mut self, id: i32, seconds: f32);
    fn stop_timer(&mut self, id: i32);
    /// `TryGetComponent<Spawnable>` with a `Population`.
    fn is_population_spawn(&mut self) -> bool;
    /// `AdultForm?.isValid` (`Species.AdultFor(IsMale)`).
    fn has_adult_form(&mut self) -> bool;
    /// `GrowIntoAdult() != null`: `ReplaceWith(AdultForm.resourcePath, GrowEffect)` (the host's
    /// spawn and kill around [`super::transfer`]'s TransferStateTo).
    fn grow_into_adult(&mut self) -> bool;
    /// `frailtyAgent.gaitPenalty = v` (no agent: nothing).
    fn set_gait_penalty(&mut self, v: i32);
    /// `frailtyFsm.roam.SetHomeRadiusScale(v)` (no FSM: nothing).
    fn set_roam_home_radius_scale(&mut self, v: f32);
    /// `DungSpawnPoint.position`, None = unset.
    fn dung_spawn_point(&mut self) -> Option<V3>;
    /// `Random.insideUnitSphere` / `Random.rotationUniform` at `site`.
    fn draw_inside_unit_sphere(&mut self, site: &'static str) -> V3;
    fn draw_rotation_uniform(&mut self, site: &'static str) -> [f32; 4];
    /// `ItemManager.Create(DungItem, 1)` + `SetItemOwnership(owner, Pooped)` + `Drop(pos, vel, rot)`;
    /// false = Create returned null (then nothing is drawn).
    fn create_dung(&mut self, owner: &str) -> bool;
    fn drop_dung(&mut self, pos: V3, velocity: V3, rotation: [f32; 4]);
    /// `LivestockCensus.RecordDung`.
    fn record_dung(&mut self, pos: V3);
    /// `BaseEntity.Categorize()`.
    fn categorize(&mut self) -> String;
}

/// The statics `ServerInit` touches.
pub struct Statics<'a> {
    pub population: &'a mut Population,
    pub names: &'a mut Names,
    pub specials: &'a mut Specials,
}

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.ServerInit — the unsaved clocks it sets (InitSleep's
    /// `poseHeldFor` and the closing `headComingUpFor` included), at `now`: a loaded animal's FSM
    /// restore takes them too (no save keeps them).
    pub fn server_init_clocks(&mut self, now: f32) {
        self.last_loud_noise.set(now, 100.0);
        self.last_herd_distress.set(now, 100.0);
        self.last_aggression.set(now, f32::MAX);
        self.pose_held_for.set(now, f32::MAX);
        self.head_coming_up_for.set(now, f32::MAX);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ServerInit — after `base.ServerInit()`, the timer set and
    /// `NeedsQueue.Add` (the host's).
    pub fn server_init(&mut self, env: &mut impl LifeEnv, st: Statics, cv: &Convars) {
        self.join_population(st.population);
        let now = env.time();
        self.server_init_clocks(now);
        if self.params.form != SexForm::Either {
            let m = self.params.form == SexForm::Male;
            self.set_is_male(env, m);
        } else if !env.is_loading_save() && !self.life.is_being_purchased {
            let m = env.draw_range("LivestockAnimal.ServerInit", 0.0, 1.0) > 0.5;
            self.set_is_male(env, m);
        }
        self.init_genes(env, cv);
        self.try_grant_special(env, st.names, st.specials, cv);
        self.init_name(env, st.names, cv);
        self.init_aging(env, cv);
        self.init_dung(env, cv);
        self.init_sleep(env);
        self.init_frailty(env, cv);
        self.init_day_budget();
        self.init_familiarity(env, cv);
        self.init_home(env);
        self.init_condition(env);
        let now = env.time();
        self.life.last_needs_tick.set(now, 0.0);
        self.life.is_being_purchased = false;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.JoinPopulation
    pub fn join_population(&self, pop: &mut Population) {
        if let Some(s) = self.species {
            *pop.0.entry(s).or_insert(0) += 1;
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.LeavePopulation
    pub fn leave_population(&self, pop: &mut Population) {
        if let Some(n) = self.species.and_then(|s| pop.0.get_mut(&s)) {
            *n = (*n - 1).max(0);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.InitGenes
    fn init_genes(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
        let g = Self::roll_genome(env, cv);
        self.set_genes(env, g);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.RollGenome
    pub fn roll_genome(rng: &mut impl Draws, cv: &Convars) -> i32 {
        genome::roll(rng, cv)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsInfant
    pub fn is_infant(&self) -> bool {
        self.age == AgeStage::Infant
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsAging
    pub fn is_aging(&self, cv: &Convars) -> bool {
        self.aging_enabled(cv) && self.decay_started
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.InitAging (the timer's callbacks: `on_age_timer_*`).
    fn init_aging(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
        if self.is_aging(cv) {
            self.start_age_timer(env, cv);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.StartAgeTimerIfIdle
    pub fn start_age_timer_if_idle(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
        if self.is_aging(cv) && !self.age_timer.is_running() {
            self.start_age_timer(env, cv);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.StartAgeTimer
    fn start_age_timer(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
        let v = self.params.grow_time_variance;
        let r = env.draw_range("LivestockAnimal.StartAgeTimer", 1.0 - v, 1.0 + v);
        let secs = f64::from(self.params.time_to_grow) * f64::from(self.lifespan_scale(cv)) * f64::from(r) * f64::from(cv.age_scale);
        env.start_timer(AGE_TIMER_ID, secs as f32);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.RestartLifespanForGenes
    pub fn restart_lifespan_for_genes(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
        if self.is_aging(cv) && self.is_adult() {
            self.start_age_timer(env, cv);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.OnAgeTimerStarted
    pub fn on_age_timer_started(&mut self) {
        self.decay_started = true;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.OnAgeTimerElapsed (the missing-adult-form warning is a log).
    pub fn on_age_timer_elapsed(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
        self.decay_started = true;
        if !env.own_is_dead() && self.aging_enabled(cv) {
            self.advance_age_stage(env);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ForceAgeUp
    pub fn force_age_up(&mut self, env: &mut impl LifeEnv) -> bool {
        if env.own_is_dead() {
            return false;
        }
        env.stop_timer(AGE_TIMER_ID);
        self.advance_age_stage(env)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.AdvanceAgeStage
    fn advance_age_stage(&mut self, env: &mut impl LifeEnv) -> bool {
        if self.is_infant() {
            return env.has_adult_form() && env.grow_into_adult();
        }
        Self::die_of_old_age(env);
        true
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.DieOfOldAge
    fn die_of_old_age(env: &mut impl LifeEnv) {
        env.log_combat(2, "died of old age");
        env.die(None);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_AgeSeconds
    pub fn age_seconds(&self, env: &impl LivestockEnv, cv: &Convars) -> f32 {
        if !self.aging_enabled(cv) || !self.age_timer.is_running() {
            return 0.0;
        }
        0.0f32.max((f64::from(self.age_lifetime(cv)) - f64::from(self.age_timer.remaining(env.time()))) as f32)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_AgeGaitPenalty
    pub fn age_gait_penalty(&self, env: &mut impl LivestockEnv, cv: &Convars) -> i32 {
        if self.is_infant() {
            return -1;
        }
        let f = self.age_fraction(env, cv);
        if f >= self.params.old_age_slow_fraction.max(self.params.old_age_very_slow_fraction) {
            return 2;
        }
        if f >= self.params.old_age_slow_fraction { 1 } else { 0 }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.InitFrailty (the component lookups are the host's).
    fn init_frailty(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
        self.tick_frailty(env, cv);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TickFrailty
    pub fn tick_frailty(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
        let (p, s) = self.frailty(env, cv);
        env.set_gait_penalty(p);
        env.set_roam_home_radius_scale(s);
    }

    /// `TickFrailty`'s (gaitPenalty, roam home radius scale), for a host without a [`LifeEnv`].
    pub fn frailty(&self, env: &mut impl LivestockEnv, cv: &Convars) -> (i32, f32) {
        let p = self.age_gait_penalty(env, cv);
        (p, math::lerp(1.0, self.params.old_age_range_factor, self.age_fraction(env, cv)))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.InitFamiliarity
    fn init_familiarity(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
        let now = env.time();
        self.life.probation_credited.set(now, f32::MAX);
        self.trusted_nearby_seen.set(now, f32::MAX);
        self.life.last_familiarity_tick.set(now, 0.0);
        if !env.is_loading_save() {
            self.is_curious = env.draw_value("LivestockAnimal.InitFamiliarity") < cv.curious_chance;
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SetCurious
    pub fn set_curious(&mut self, curious: bool) {
        self.is_curious = curious;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.InitHome
    fn init_home(&mut self, env: &mut impl LifeEnv) {
        let now = env.time();
        self.life.last_adoption_check.set(now, f32::MAX);
        if !env.is_loading_save() {
            self.home_position = env.own_position();
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TakeHomeFrom
    pub fn take_home_from(&mut self, q: &mut impl SyncQueue, other: &Livestock) {
        self.home_position = other.home_position;
        self.set_home_tc(q, other.home_tc);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TryGetBedtimeHome — (wants to walk home, home).
    pub fn try_get_bedtime_home(&self, env: &mut impl LivestockEnv) -> (bool, V3) {
        let home = self.home_position(env);
        let d = self.params.herd_gather_distance.max(0.0);
        let v = math::sub(home, env.own_position());
        let sq = (f64::from(v[0]) * f64::from(v[0]) + f64::from(v[1]) * f64::from(v[1]) + f64::from(v[2]) * f64::from(v[2])) as f32;
        (sq > (f64::from(d) * f64::from(d)) as f32, home)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.InitSleep — its `poseHeldFor` is [`Self::server_init_clocks`]'.
    fn init_sleep(&mut self, env: &mut impl LifeEnv) {
        self.life.sleep_fraction = env.draw_value("LivestockAnimal.InitSleep");
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SetSleepFraction
    pub fn set_sleep_fraction(&mut self, f: f32) {
        self.life.sleep_fraction = math::clamp01(f);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_SleepOffset
    pub fn sleep_offset(&self) -> f32 {
        (f64::from(self.life.sleep_fraction) * f64::from(self.params.sleep_time_variance.max(0.0))) as f32
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsPopulationSpawn
    pub fn is_population_spawn(env: &mut impl LifeEnv) -> bool {
        env.is_population_spawn()
    }
}
