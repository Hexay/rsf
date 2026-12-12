//! `LivestockAnimal`'s condition (health drifting toward contentment), day budget and dung.

use super::life::DUNG_TIMER_ID;
use rsf_unity::cast::MonoClamp;
use super::{ConditionEnv, Convars, DAY_ACTIVITY_COUNT, DayActivity, Gene, LifeEnv, Livestock, Need, genome};
use crate::math;
use crate::rng::Draws;

/// `LivestockAnimal.ConditionHealthStep`.
const CONDITION_HEALTH_STEP: f32 = 0.05;

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.get_Contentment
    pub fn contentment(&self) -> f32 {
        self.need(Need::Fullness).min(self.need(Need::PersonalSpace).min(self.need(Need::Hydration)))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_Condition
    pub fn condition(&self, env: &mut impl ConditionEnv) -> f32 {
        let max = env.max_health();
        let h = (f64::from(env.health()) + f64::from(self.life.condition_unsent_health)) as f32;
        if max.is_nan() || max <= 0.0 {
            return 0.0;
        }
        math::clamp01((f64::from(h) / f64::from(max)) as f32)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.InitCondition
    pub(super) fn init_condition(&mut self, env: &impl LifeEnv) {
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
    pub fn tick_condition(&mut self, env: &mut impl ConditionEnv, cv: &Convars, dt: f32) {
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
        // TODO(exact): livestock-herd-cond-r11 cow 12639 saves 0x439d800a, vanilla 0x439d800e (suspect: per-tick dt summation order)
        h = math::move_towards(h, target, (f64::from(max) / f64::from(secs) * f64::from(dt)) as f32);
        self.life.condition_unsent_health = (f64::from(h) - f64::from(env.health())) as f32;
        let step = (f64::from(max) * f64::from(CONDITION_HEALTH_STEP)) as f32;
        let held = self.life.condition_unsent_health.abs() < step && h > 0.0 && h < max;
        if !held {
            self.life.condition_unsent_health = 0.0;
            env.set_health(h);
            if env.health() <= 0.0 {
                Self::die_of_neglect(env);
            }
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.DieOfNeglect
    fn die_of_neglect(env: &mut impl ConditionEnv) {
        let max = env.max_health();
        env.die(Some(max));
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.UpdateBreedingPause
    fn update_breeding_pause(&mut self, env: &mut impl ConditionEnv, cv: &Convars) {
        let c = self.condition(env);
        if c <= cv.breed_pause_condition {
            self.breeding_paused = true;
        } else if c >= cv.breed_resume_condition {
            self.breeding_paused = false;
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SetCondition
    pub fn set_condition(&mut self, env: &mut impl ConditionEnv, cv: &Convars, value: f32) {
        self.life.condition_unsent_health = 0.0;
        let max = env.max_health();
        env.set_health((f64::from(math::clamp01(value)) * f64::from(max)) as f32);
        self.update_breeding_pause(env, cv);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.InitDayBudget
    pub(super) fn init_day_budget(&mut self) {
        self.activity_weights = Some(vec![0.0; DAY_ACTIVITY_COUNT]);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ShareOfDay
    pub fn share_of_day(&self, activity: DayActivity) -> f32 {
        let Some(w) = &self.activity_weights else { return 0.0 };
        let mut sum = 0.0f32;
        for x in w {
            sum += x;
        }
        if sum.is_nan() || sum <= 0.0 {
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
    pub(super) fn init_dung(&mut self, env: &mut impl LifeEnv, cv: &Convars) {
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
        if next.is_nan() || next <= 0.0 {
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
        let at = math::add(pos, math::scale(s, 0.1));
        let rot = env.draw_rotation_uniform(SITE);
        env.drop_dung(at, vel, rot);
        env.record_dung(pos);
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

    /// port: Rust.Ai.Gen2.LivestockAnimal.LitterSize
    pub fn litter_size(&self, rng: &mut impl Draws, cv: &Convars) -> i32 {
        let n = 0.0f32.max((f64::from(genome::gene_scale(self.genes, Gene::Fertility, cv)) - 1.0) as f32);
        let mut k = math::floor_to_int(n);
        if f64::from(rng.draw_value("LivestockAnimal.LitterSize")) < f64::from(n) - f64::from(k as f32) {
            k += 1;
        }
        (1 + k).mono_clamp(1, 1.max(cv.max_litter_size))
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
