//! `LivestockAnimalFSM`'s daily-routine guards: breeding, staying with mother and herd, food
//! searches, rest and sleep. Guards with their own fields are structs.

use super::geo::nearest_beyond;
use super::states::Rest;
use super::{LivestockFsmEnv, MateView, Mind, time};
use crate::math;
use crate::timer::TimeSince;

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsNewborn.EvaluateInternal
pub fn is_newborn(env: &mut impl LivestockFsmEnv) -> bool {
    env.is_finding_its_feet()
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsPregnant.EvaluateInternal
pub fn is_pregnant(env: &mut impl LivestockFsmEnv) -> bool {
    env.is_calving()
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_HasMateRequest.EvaluateInternal
pub fn has_mate_request(env: &mut impl LivestockFsmEnv, mind: &Mind) -> bool {
    if mind.mate_request_expiry.get(time(env)) <= 0.0 {
        return false;
    }
    mind.mate_suitor.is_some_and(|s| env.entity_exists(s))
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_CanBreed.EvaluateAtInterval
/// `retry_delay` defaults to 15.
pub fn can_breed(env: &mut impl LivestockFsmEnv, mind: &mut Mind, retry_delay: f32) -> bool {
    if !env.breeding_enabled() {
        return false;
    }
    if !env.can_breed() || !env.is_happy() {
        return false;
    }
    if mind.next_mate_search.get(time(env)) > 0.0 {
        return false;
    }
    let here = env.position();
    let r = env.breed_search_radius();
    let mut list = env.mates_in_sphere(here, r);
    for i in (0..list.len()).rev() {
        if !is_valid_mate(env, &list[i]) {
            list.remove(i);
        }
    }
    let mut beyond = -1.0;
    for _ in 0..3 {
        let (found, d) = nearest_beyond(list.iter().map(|m| m.position).enumerate(), here, beyond);
        beyond = d;
        let Some(i) = found else { break };
        if let Some(p) = list[i].position
            && env.agent_can_reach(p)
        {
            mind.mate_target = Some(list[i].id);
            return true;
        }
    }
    mind.next_mate_search.set(time(env), retry_delay);
    false
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_CanBreed.IsValidMate
pub fn is_valid_mate(env: &mut impl LivestockFsmEnv, c: &MateView) -> bool {
    if !c.herd_mate {
        return false;
    }
    if !c.can_be_pregnant || c.leading {
        return false;
    }
    if !c.happy || !env.is_happy() {
        return false;
    }
    let Some(suitor) = c.suitor else { return false };
    match suitor.filter(|&s| env.entity_exists(s)) {
        Some(s) => s == env.own_id(),
        None => true,
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_StrayedFromHerd.EvaluateAtInterval
/// `stray_distance` defaults to 20; `in_rest` = `CurrentState == rest`.
pub fn strayed_from_herd(env: &mut impl LivestockFsmEnv, mind: &Mind, stray_distance: f32, in_rest: bool) -> bool {
    if env.is_dead() || env.is_leading() || env.is_infant() || env.is_pregnant() {
        return false;
    }
    if mind.next_companion_search.get(time(env)) > 0.0 || in_rest {
        return false;
    }
    let Some(mate) = env.find_herd_to_return_to() else { return false };
    math::distance(env.position(), env.entity_position(mate)) > stray_distance
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_StrayedFromMother.EvaluateInternal
/// `stray_distance` defaults to 15.
pub fn strayed_from_mother(env: &mut impl LivestockFsmEnv, mind: &Mind, stray_distance: f32) -> bool {
    if !env.is_infant() || env.is_sleeping() {
        return false;
    }
    if mind.next_companion_search.get(time(env)) > 0.0 {
        return false;
    }
    let Some(mother) = env.mother() else { return false };
    if env.entity_is_dead(mother) {
        return false;
    }
    math::distance(env.position(), env.entity_position(mother)) > stray_distance
}

/// `Trans_AfterFailedFoodSearch`'s subclass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FoodSearchKind {
    /// `Trans_FoodSearchFailed` (`starvingBelow`).
    Failed { starving_below: f32 },
    /// `Trans_LooksElsewhereForFood`.
    LooksElsewhere,
}

/// `Trans_AfterFailedFoodSearch`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AfterFailedFoodSearch {
    pub window: f32,
    pub minimum_interval: f32,
    pub last_taken: Option<f64>,
    pub kind: FoodSearchKind,
}

impl AfterFailedFoodSearch {
    /// `Trans_FoodSearchFailed()`: window 5, interval 60, `starvingBelow` 0.2.
    pub fn failed() -> Self {
        Self { window: 5.0, minimum_interval: 60.0, last_taken: None, kind: FoodSearchKind::Failed { starving_below: 0.2 } }
    }

    /// `Trans_LooksElsewhereForFood()`: window 20, interval 30.
    pub fn looks_elsewhere() -> Self {
        Self { window: 20.0, minimum_interval: 30.0, last_taken: None, kind: FoodSearchKind::LooksElsewhere }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_AfterFailedFoodSearch.EvaluateInternal
    /// `food_search_has_animation` = `foodSearch.HasAnimation`.
    pub fn evaluate(&self, env: &mut impl LivestockFsmEnv, mind: &Mind, food_search_has_animation: bool) -> bool {
        if let Some(t) = self.last_taken
            && env.now() - t < f64::from(self.minimum_interval)
        {
            return false;
        }
        if mind.last_food_search_failed.get(time(env)) < self.window {
            return self.still_wants(env, food_search_has_animation);
        }
        false
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_FoodSearchFailed.StillWants
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_LooksElsewhereForFood.StillWants
    pub fn still_wants(&self, env: &mut impl LivestockFsmEnv, food_search_has_animation: bool) -> bool {
        match self.kind {
            FoodSearchKind::Failed { starving_below } => env.fullness() <= starving_below && food_search_has_animation,
            FoodSearchKind::LooksElsewhere => env.needs_food(),
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_AfterFailedFoodSearch.OnTransitionTaken
    pub fn taken(&mut self, now: f64) {
        self.last_taken = Some(now);
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsVeryHappy.EvaluateInternal
/// `chance` defaults to 0.15; `has_frisky_canter` = `friskyCanter.HasFriskyCanter`.
pub fn is_very_happy(env: &mut impl LivestockFsmEnv, chance: f32, has_frisky_canter: bool) -> bool {
    if env.is_leading() || !has_frisky_canter {
        return false;
    }
    if env.is_night() || !env.is_very_happy() {
        return false;
    }
    if env.remembered_aggressor().is_some() {
        return false;
    }
    env.draw_value("LivestockAnimalFSM+Trans_IsVeryHappy.EvaluateInternal") < chance
}

/// `Trans_WantsBedtimeRest`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WantsBedtimeRest {
    pub chance: f32,
    pub rolled: bool,
    pub dozing: bool,
}

impl Default for WantsBedtimeRest {
    fn default() -> Self {
        Self { chance: 0.5, rolled: false, dozing: false }
    }
}

impl WantsBedtimeRest {
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_WantsBedtimeRest.EvaluateInternal
    pub fn evaluate(&mut self, env: &mut impl LivestockFsmEnv, rest: &Rest) -> bool {
        if env.is_sleeping() {
            return false;
        }
        if !env.is_night() {
            self.rolled = false;
            return false;
        }
        if !rest.has_resting_pose() {
            return false;
        }
        if !self.rolled {
            self.rolled = true;
            self.dozing = env.draw_value("LivestockAnimalFSM+Trans_WantsBedtimeRest.EvaluateInternal") <= self.chance;
        }
        self.dozing
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_WantsBedtimeRest.OnTransitionTaken
    pub fn taken(&mut self) {
        self.dozing = false;
    }
}

/// `Trans_WantsRest`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WantsRest {
    pub minimum_time_standing: f32,
    pub food_search_failed_memory: f32,
    pub around_bedtime_chance: f32,
    pub around_bedtime_duration: [f32; 2],
}

impl Default for WantsRest {
    fn default() -> Self {
        Self { minimum_time_standing: 30.0, food_search_failed_memory: 60.0, around_bedtime_chance: 0.5, around_bedtime_duration: [10.0, 20.0] }
    }
}

impl WantsRest {
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_WantsRest.EvaluateInternal
    pub fn evaluate(&self, env: &mut impl LivestockFsmEnv, mind: &Mind, rest: &Rest) -> bool {
        if env.is_night() || !rest.has_resting_pose() {
            return false;
        }
        if rest.since_stood_up(time(env)) < self.minimum_time_standing {
            return false;
        }
        if env.needs_food() && mind.last_food_search_failed.get(time(env)) >= self.food_search_failed_memory {
            return false;
        }
        true
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_WantsRest.RollBedtimeRest
    /// (whether to rest, the duration).
    pub fn roll_bedtime_rest(&self, env: &mut impl LivestockFsmEnv) -> (bool, f32) {
        let site = "LivestockAnimalFSM+Trans_WantsRest.RollBedtimeRest";
        let duration = env.draw_range(site, self.around_bedtime_duration[0], self.around_bedtime_duration[1]);
        (env.draw_value(site) <= self.around_bedtime_chance, duration)
    }
}

/// `Trans_WantsSleep`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WantsSleep {
    pub dusk_seen: TimeSince,
    pub saw_dusk: bool,
}

impl WantsSleep {
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_WantsSleep.EvaluateInternal
    pub fn evaluate(&mut self, env: &mut impl LivestockFsmEnv) -> bool {
        if env.is_sleeping() {
            return false;
        }
        if !env.is_night() {
            self.saw_dusk = false;
            return false;
        }
        let now = time(env);
        if !self.saw_dusk {
            self.saw_dusk = true;
            self.dusk_seen.set(now, 0.0);
        }
        self.dusk_seen.get(now) >= env.sleep_offset()
    }
}
