//! `LivestockAnimal`'s life cycle: `ServerInit`, aging, condition, dung, day budget, home, sleep
//! and frailty. Timers start and stop through the host (`PersistentTimer.Start`/`Stop` invoke on
//! the owner), which mirrors them into the animal's `PersistentTimer` fields.

use super::names::{NameEnv, Names};
use super::specials::Specials;
use super::sync::SyncQueue;
use super::{AgeStage, Convars, DAY_ACTIVITY_COUNT, Gene, Livestock, LivestockEnv, Need, Population, SexForm, genome};
use crate::math::{self, V3};
use crate::rng::Draws;
use crate::timer::{PersistentTimer, TimeSince};

/// `LivestockAnimal.AgeTimerId` … `DungTimerId`.
pub const AGE_TIMER_ID: i32 = 1;
pub const PREGNANCY_TIMER_ID: i32 = 2;
pub const BREED_COOLDOWN_TIMER_ID: i32 = 3;
pub const DUNG_TIMER_ID: i32 = 4;
/// `LivestockAnimal.ConditionHealthStep`.
const CONDITION_HEALTH_STEP: f32 = 0.05;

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
    pub is_being_purchased: bool,
}

/// What the life cycle does to the entity and the world.
pub trait LifeEnv: LivestockEnv + NameEnv + Draws + SyncQueue {
    fn own_id(&self) -> u64;
    /// `BaseCombatEntity.MaxHealth()` / `Health()` / `SetHealth`.
    fn max_health(&mut self) -> f32;
    fn health(&mut self) -> f32;
    fn set_health(&mut self, v: f32);
    /// `Die(hitInfo)`; `hunger` = `DamageType.Hunger` amount of `DieOfNeglect`'s hit, None = `Die()`.
    fn die(&mut self, hunger: Option<f32>);
    /// `LogEntry(RustLog.EntryType.Combat, level, msg)`.
    fn log_combat(&mut self, level: i32, msg: &str);
    /// `PersistentTimer.Start(seconds)` / `Stop()` of timer `id`.
    fn start_timer(&mut self, id: i32, seconds: f32);
    fn stop_timer(&mut self, id: i32);
    /// `TryGetComponent<Spawnable>` with a `Population`.
    fn is_population_spawn(&mut self) -> bool;
    /// `AdultForm?.isValid` (`Species.AdultFor(IsMale)`).
    fn has_adult_form(&mut self) -> bool;
    /// `GrowIntoAdult() != null`: `ReplaceWith(AdultForm.resourcePath, GrowEffect)`.
    // TODO(exact): ReplaceWith/TransferStateTo (spawn the next prefab and hand over every subsystem) are the host's.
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
    /// port: Rust.Ai.Gen2.LivestockAnimal.ServerInit — after `base.ServerInit()`, the timer set and
    /// `NeedsQueue.Add` (the host's).
    pub fn server_init(&mut self, env: &mut impl LifeEnv, st: Statics, cv: &Convars) {
        self.join_population(st.population);
        let now = env.time();
        self.last_loud_noise.set(now, 100.0);
        self.last_herd_distress.set(now, 100.0);
        self.last_aggression.set(now, f32::MAX);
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
        self.head_coming_up_for.set(now, f32::MAX);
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
        let p = self.age_gait_penalty(env, cv);
        env.set_gait_penalty(p);
        let s = math::lerp(1.0, self.params.old_age_range_factor, self.age_fraction(env, cv));
        env.set_roam_home_radius_scale(s);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_Contentment
    pub fn contentment(&self) -> f32 {
        self.need(Need::Fullness).min(self.need(Need::PersonalSpace).min(self.need(Need::Hydration)))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_Condition
    pub fn condition(&self, env: &mut impl LifeEnv) -> f32 {
        let max = env.max_health();
        let h = (f64::from(env.health()) + f64::from(self.life.condition_unsent_health)) as f32;
        if !(max > 0.0) {
            return 0.0;
        }
        math::clamp01((f64::from(h) / f64::from(max)) as f32)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.InitCondition
    fn init_condition(&mut self, env: &impl LifeEnv) {
        if !env.is_loading_save() {
            self.breeding_paused = false;
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ConditionTarget
    pub fn condition_target(&self, cv: &Convars) -> f32 {
        let hard = genome::gene_scale(self.genes, Gene::Hardiness, cv);
        let b = 0.01f32.max((f64::from(cv.condition_full_contentment) / f64::from(hard)) as f32);
        let mut n = math::inverse_lerp(0.0, b, self.contentment());
        if !self.decay_started {
            n = n.max(math::clamp01(cv.wild_condition_floor));
        }
        n
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TickCondition
    pub fn tick_condition(&mut self, env: &mut impl LifeEnv, cv: &Convars, dt: f32) {
        if dt <= 0.0 || env.own_is_dead() {
            return;
        }
        self.update_breeding_pause(env, cv);
        if env.is_night() || Self::is_sleeping(env) {
            self.life.condition_seconds_skipped += dt;
            return;
        }
        let max = env.max_health();
        if max <= 0.0 {
            self.life.condition_seconds_skipped += dt;
            return;
        }
        let target = (f64::from(self.condition_target(cv)) * f64::from(max)) as f32;
        let mut h = (f64::from(env.health()) + f64::from(self.life.condition_unsent_health)) as f32;
        if math::approximately(target, h) {
            self.life.condition_seconds_skipped += dt;
            return;
        }
        let secs = if target < h { cv.condition_fall_seconds } else { cv.condition_rise_seconds };
        if secs <= 0.0 {
            self.life.condition_seconds_skipped += dt;
            return;
        }
        self.life.condition_seconds_spent += dt;
        h = math::move_towards(h, target, (f64::from(max) / f64::from(secs) * f64::from(dt)) as f32);
        self.life.condition_unsent_health = (f64::from(h) - f64::from(env.health())) as f32;
        let step = (f64::from(max) * f64::from(CONDITION_HEALTH_STEP)) as f32;
        if !(self.life.condition_unsent_health.abs() < step) || !(h > 0.0) || !(h < max) {
            self.life.condition_unsent_health = 0.0;
            env.set_health(h);
            if env.health() <= 0.0 {
                Self::die_of_neglect(env);
            }
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.DieOfNeglect
    fn die_of_neglect(env: &mut impl LifeEnv) {
        let max = env.max_health();
        env.die(Some(max));
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.UpdateBreedingPause
    fn update_breeding_pause(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
        let c = self.condition(env);
        if c <= cv.breed_pause_condition {
            self.breeding_paused = true;
        } else if c >= cv.breed_resume_condition {
            self.breeding_paused = false;
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SetCondition
    pub fn set_condition(&mut self, env: &mut impl LifeEnv, cv: &Convars, value: f32) {
        self.life.condition_unsent_health = 0.0;
        let max = env.max_health();
        env.set_health((f64::from(math::clamp01(value)) * f64::from(max)) as f32);
        self.update_breeding_pause(env, cv);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.InitDayBudget
    fn init_day_budget(&mut self) {
        self.activity_weights = Some(vec![0.0; DAY_ACTIVITY_COUNT]);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ShareOfDay
    pub fn share_of_day(&self, activity: super::DayActivity) -> f32 {
        let Some(w) = &self.activity_weights else { return 0.0 };
        let mut sum = 0.0f32;
        for x in w {
            sum += x;
        }
        if !(sum > 0.0) {
            return 0.0;
        }
        (f64::from(w[activity as usize]) / f64::from(sum)) as f32
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_DungEnabled
    pub fn dung_enabled(&self) -> bool {
        self.params.has_dung_item && self.params.dung_interval > 0.0
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsLeadable
    pub fn is_leadable(&self, cv: &Convars) -> bool {
        self.any_acquaintance_at(cv.trust_to_lead)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_CanDung
    pub fn can_dung(&self, env: &mut impl LifeEnv, cv: &Convars) -> bool {
        self.is_leadable(cv) && !self.is_starving() && self.condition(env) >= cv.dung_condition_floor
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.InitDung (the timer's callback: `drop_dung`).
    fn init_dung(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
        if self.dung_enabled() {
            self.start_dung_timer(env, cv);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.RestartDungForGenes
    pub fn restart_dung_for_genes(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
        if self.dung_enabled() {
            self.start_dung_timer(env, cv);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.StartDungTimer
    fn start_dung_timer(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
        let base = self.dung_base(env, cv);
        let v = self.params.dung_interval_variance;
        let r = env.draw_range("LivestockAnimal.StartDungTimer", 1.0 - v, 1.0 + v);
        env.start_timer(DUNG_TIMER_ID, (base * f64::from(r)) as f32);
    }

    /// `DungInterval / GeneScale(Dung) * DungIntervalConditionScale()`, unrounded.
    fn dung_base(&self, env: &mut impl LifeEnv, cv: &Convars) -> f64 {
        let g = genome::gene_scale(self.genes, Gene::Dung, cv);
        f64::from(self.params.dung_interval) / f64::from(g) * f64::from(self.dung_interval_condition_scale(env, cv))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.DungIntervalConditionScale
    fn dung_interval_condition_scale(&self, env: &mut impl LifeEnv, cv: &Convars) -> f32 {
        let floor = cv.dung_condition_floor;
        let b = ((f64::from(floor) + 0.01) as f32).max(cv.dung_condition_full);
        math::lerp(cv.dung_slowest_scale.max(1.0), 1.0, math::inverse_lerp(floor, b, self.condition(env)))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.NextDungInterval
    pub fn next_dung_interval(&self, env: &mut impl LifeEnv, cv: &Convars) -> f32 {
        self.dung_base(env, cv) as f32
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.DungBestOfBreed
    pub fn dung_best_of_breed(&self, env: &mut impl LifeEnv, cv: &Convars) -> f32 {
        let best = (f64::from(self.params.dung_interval) / f64::from(0.01f32.max(cv.gene_dung_good))) as f32;
        let next = self.next_dung_interval(env, cv);
        if !(next > 0.0) {
            return 0.0;
        }
        math::clamp01((f64::from(best) / f64::from(next)) as f32)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.DropDung
    pub fn drop_dung(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
        if env.own_is_dead() {
            return;
        }
        if self.can_dung(env, cv) {
            self.spawn_dung(env);
        }
        self.start_dung_timer(env, cv);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TryDropDung
    pub fn try_drop_dung(&mut self, env: &mut impl LifeEnv, cv: &Convars) -> bool {
        if env.own_is_dead() || !self.dung_enabled() || !self.can_dung(env, cv) {
            return false;
        }
        self.spawn_dung(env);
        self.start_dung_timer(env, cv);
        true
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SpawnDung
    pub fn spawn_dung(&mut self, env: &mut impl LifeEnv) {
        if !self.params.has_dung_item {
            return;
        }
        let owner = match self.animal_name.as_deref() {
            Some(n) if !n.is_empty() => n.to_string(),
            _ => env.categorize(),
        };
        if !env.create_dung(&owner) {
            return;
        }
        let pos = match env.dung_spawn_point() {
            Some(p) => p,
            None => env.own_position(),
        };
        const SITE: &str = "LivestockAnimal.SpawnDung";
        let vel = [env.draw_range(SITE, -0.5, 0.5), env.draw_range(SITE, -3.0, -1.0), env.draw_range(SITE, -0.5, 0.5)];
        let s = env.draw_inside_unit_sphere(SITE);
        let at = [
            (f64::from(pos[0]) + f64::from(s[0]) * 0.1) as f32,
            (f64::from(pos[1]) + f64::from(s[1]) * 0.1) as f32,
            (f64::from(pos[2]) + f64::from(s[2]) * 0.1) as f32,
        ];
        let rot = env.draw_rotation_uniform(SITE);
        env.drop_dung(at, vel, rot);
        env.record_dung(pos);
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

    /// port: Rust.Ai.Gen2.LivestockAnimal.NeedsWater
    pub fn needs_water(&self) -> bool {
        self.need(Need::Hydration) <= self.params.consume_threshold
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.WaterForADrink
    pub fn water_for_a_drink(&self) -> i32 {
        let n = (1.0 - f64::from(self.need(Need::Hydration))) as f32;
        1.max(math::round_to_int((f64::from(self.params.barrel_water_per_drink as f32) * f64::from(n)) as f32))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.InitSleep
    fn init_sleep(&mut self, env: &mut impl LifeEnv) {
        self.life.sleep_fraction = env.draw_value("LivestockAnimal.InitSleep");
        let now = env.time();
        self.pose_held_for.set(now, f32::MAX);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SetSleepFraction
    pub fn set_sleep_fraction(&mut self, f: f32) {
        self.life.sleep_fraction = math::clamp01(f);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_SleepOffset
    pub fn sleep_offset(&self) -> f32 {
        (f64::from(self.life.sleep_fraction) * f64::from(self.params.sleep_time_variance.max(0.0))) as f32
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.LitterSize
    pub fn litter_size(&self, rng: &mut impl Draws, cv: &Convars) -> i32 {
        let n = 0.0f32.max((f64::from(genome::gene_scale(self.genes, Gene::Fertility, cv)) - 1.0) as f32);
        let mut k = math::floor_to_int(n);
        if f64::from(rng.draw_value("LivestockAnimal.LitterSize")) < f64::from(n) - f64::from(k as f32) {
            k += 1;
        }
        (1 + k).clamp(1, 1.max(cv.max_litter_size))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.HerdLoadTarget
    pub fn herd_load_target(&self, herd_mates: i32) -> f32 {
        let a = self.params.comfortable_herd_size.max(0);
        let b = (a + 1).max(self.params.crowded_herd_size);
        if herd_mates <= a {
            return 1.0;
        }
        math::lerp(1.0, 0.3, math::inverse_lerp(a as f32, b as f32, herd_mates as f32))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.PackingTarget
    pub fn packing_target(&self, neighbours: f32) -> f32 {
        let a = self.params.comfortable_packing.max(0.0);
        let b = ((f64::from(a) + 0.01) as f32).max(self.params.crowded_packing);
        let c = ((f64::from(b) + 0.01) as f32).max(self.params.severe_packing);
        if neighbours <= a {
            return 1.0;
        }
        if neighbours <= b {
            return math::lerp(1.0, 0.3, math::inverse_lerp(a, b, neighbours));
        }
        math::lerp(0.3, 0.0, math::inverse_lerp(b, c, neighbours))
    }
}
