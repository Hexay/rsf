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

    /// `SetResting` / `SetSleeping` (`SetLyingIn`: gates.rs): a pose flag; lowering it starts getting up
    /// (`settle`, `rise`: Lie/StandUp or BedDown/WakeUp durations).
    fn set_pose_flag(&mut self, env: &mut impl LivestockEnv, flag: u32, on: bool, settle: f32, rise: f32) {
        if env.has_flag(flag) == on {
            return;
        }
        if on {
            self.pose_held_for.set(env.time(), 0.0);
        } else {
            self.start_getting_up(env.time(), settle, rise);
        }
        Self::set_networked_flag(env, flag, on);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SetResting
    pub fn set_resting(&mut self, env: &mut impl LivestockEnv, on: bool) {
        let (s, r) = (self.params.lie_down_duration, self.params.stand_up_duration);
        self.set_pose_flag(env, flags::RESTING, on, s, r);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SetSleeping
    pub fn set_sleeping(&mut self, env: &mut impl LivestockEnv, on: bool) {
        let (s, r) = (self.params.bed_down_duration, self.params.wake_up_duration);
        self.set_pose_flag(env, flags::SLEEPING, on, s, r);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.SetFrisky
    pub fn set_frisky(env: &mut impl LivestockEnv, on: bool) {
        if env.has_flag(flags::FRISKY) != on {
            Self::set_networked_flag(env, flags::FRISKY, on);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.MarkOnItsFeet
    pub fn mark_on_its_feet(&mut self, now: f32) {
        self.on_its_feet_in.set(now, 0.0);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TakeStartle
    pub fn take_startle(&mut self) -> bool {
        std::mem::take(&mut self.startled)
    }
}
