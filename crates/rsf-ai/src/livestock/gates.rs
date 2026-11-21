//! `LivestockAnimal`'s small state gates and setters (breeding, lying in, troughs), the mount
//! flag hook and the needs work queue's job.

use super::{Convars, Livestock, LivestockEnv, Population, flags};
use crate::math::V3;

pub trait GatesEnv: LivestockEnv {
    fn is_server(&self) -> bool;
    /// `StashLeadForMount()` / `RestoreLeadAfterMount()` (the lead's, rsf-server's).
    fn stash_lead_for_mount(&mut self);
    fn restore_lead_after_mount(&mut self);
    /// `Query.Server.GetInSphere<HitchTrough>(centre, radius)`, in its order.
    fn troughs_in_sphere(&mut self, centre: V3, radius: f32) -> Vec<u64>;
    /// `CanEatFrom(trough, out _)`.
    fn can_eat_from(&mut self, trough: u64) -> bool;
}

/// What `LivestockNeedsQueue.RunJob` drives; the ticks are rsf-server's / [`Livestock::tick_frailty`].
pub trait NeedsJob {
    /// `entity == null || entity.IsDestroyed`.
    fn gone(&mut self) -> bool;
    fn is_dead(&mut self) -> bool;
    fn tick_needs(&mut self);
    fn tick_familiarity(&mut self);
    fn tick_frailty(&mut self);
    fn tick_lead(&mut self);
}

/// port: Rust.Ai.Gen2.LivestockAnimal+LivestockNeedsQueue.RunJob
pub fn run_needs_job(job: &mut impl NeedsJob) {
    if job.gone() {
        return;
    }
    job.tick_needs();
    if !job.is_dead() {
        job.tick_familiarity();
        job.tick_frailty();
        job.tick_lead();
    }
}

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.get_OnBreedingCooldown
    pub fn on_breeding_cooldown(&self) -> bool {
        self.breed_cooldown.is_running()
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.CanBreed
    pub fn can_breed(&self, env: &mut impl LivestockEnv, cv: &Convars, pop: &Population) -> bool {
        if self.is_adult() && self.is_male && !env.own_is_dead() && !Self::is_leading(env) && !self.on_breeding_cooldown() {
            return self.may_breed(env, cv, pop);
        }
        false
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsFrisky
    pub fn is_frisky(env: &impl LivestockEnv) -> bool {
        env.has_flag(flags::FRISKY)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsHoldingPose
    pub fn is_holding_pose(&self, env: &impl LivestockEnv) -> bool {
        self.is_lying_down(env)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SetGrazingFromTrough
    pub fn set_grazing_from_trough(&mut self, trough: Option<u64>) {
        self.grazing_trough = trough;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SetLyingIn
    pub fn set_lying_in(&mut self, env: &mut impl LivestockEnv, lying_in: bool) {
        if Self::is_lying_in(env) == lying_in {
            return;
        }
        let now = env.time();
        if lying_in {
            self.pose_held_for.set(now, 0.0);
        } else {
            self.start_getting_up(now, self.params.lie_down_duration, self.params.stand_up_duration);
        }
        Self::set_networked_flag(env, flags::LYING_IN, lying_in);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.OnFlagsChanged — after `base.OnFlagsChanged`.
    pub fn on_flags_changed(env: &mut impl GatesEnv, old: u32, next: u32) {
        if env.is_server() && (old & flags::BUSY) != (next & flags::BUSY) {
            if next & flags::BUSY != 0 {
                env.stash_lead_for_mount();
            } else {
                env.restore_lead_after_mount();
            }
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.FindFoodTroughs
    pub fn find_food_troughs(&self, env: &mut impl GatesEnv, results: &mut Vec<u64>) {
        let r = self.params.consume_search_radius;
        if r <= 0.0 {
            return;
        }
        let here = env.own_position();
        for t in env.troughs_in_sphere(here, r) {
            if env.can_eat_from(t) {
                results.push(t);
            }
        }
    }
}
