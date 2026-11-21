//! `LivestockAnimal`'s pose flags and the timers that hold or break a pose.

use super::{Livestock, LivestockEnv, flags};

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.IsGrazing
    pub fn is_grazing(env: &impl LivestockEnv) -> bool {
        env.has_flag(flags::GRAZING)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsDrinking
    pub fn is_drinking(env: &impl LivestockEnv) -> bool {
        env.has_flag(flags::DRINKING)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsSleeping
    pub fn is_sleeping(env: &impl LivestockEnv) -> bool {
        env.has_flag(flags::SLEEPING)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsResting
    pub fn is_resting(env: &impl LivestockEnv) -> bool {
        env.has_flag(flags::RESTING)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsLyingIn
    pub fn is_lying_in(env: &impl LivestockEnv) -> bool {
        env.has_flag(flags::LYING_IN)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsHoldingAPoseFlag
    pub fn is_holding_a_pose_flag(env: &impl LivestockEnv) -> bool {
        if !Self::is_sleeping(env) && !Self::is_resting(env) {
            return Self::is_lying_in(env);
        }
        true
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsLeading
    pub fn is_leading(env: &impl LivestockEnv) -> bool {
        env.has_flag(flags::LEADING)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsOffItsFeet
    pub fn is_off_its_feet(&self, env: &impl LivestockEnv) -> bool {
        if !Self::is_holding_a_pose_flag(env) {
            return self.on_its_feet_in.get(env.time()) > 0.0;
        }
        true
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsSettlingDown
    pub fn is_settling_down(&self, env: &impl LivestockEnv) -> bool {
        Self::is_holding_a_pose_flag(env) && !self.is_lying_down(env)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsLyingDown
    pub fn is_lying_down(&self, env: &impl LivestockEnv) -> bool {
        let held = self.pose_held_for.get(env.time());
        if Self::is_sleeping(env) {
            return held >= self.params.bed_down_duration.max(0.0);
        }
        if Self::is_resting(env) || Self::is_lying_in(env) {
            return held >= self.params.lie_down_duration.max(0.0);
        }
        false
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsHeadDown
    pub fn is_head_down(&self, env: &impl LivestockEnv) -> bool {
        if !Self::is_grazing(env) && !Self::is_drinking(env) {
            return self.head_coming_up_for.get(env.time()) < self.params.raise_head_duration.max(0.0);
        }
        true
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.StartGettingUp
    pub fn start_getting_up(&mut self, now: f32, settle_duration: f32, rise_duration: f32) {
        let settle = (f64::from(settle_duration.max(0.0)) - f64::from(self.pose_held_for.get(now))) as f32;
        let num = settle.max(0.0);
        self.on_its_feet_in.set(now, (f64::from(num) + f64::from(rise_duration.max(0.0))) as f32);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TakeStartle
    pub fn take_startle(&mut self) -> bool {
        std::mem::take(&mut self.startled)
    }
}
