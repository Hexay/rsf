//! `TimeCachedValue<float>`: a value refreshed after a jittered cooldown. `Get` is split so the
//! update (a traced engine leaf) runs with the farm borrowed: [`TimeCached::due`], then
//! [`TimeCached::begin_refresh`], then store the update's value in `cached`.

use crate::rng::UnityRandom;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeCached {
    pub refresh_cooldown: f32,
    pub refresh_random_range: f32,
    pub cached: f32,
    /// `TimeSince cooldown`'s stored `Time.time`.
    pub cooldown: f32,
    pub has_run: bool,
    pub force_next_run: bool,
}

impl TimeCached {
    pub fn new(refresh_cooldown: f32, refresh_random_range: f32) -> Self {
        Self { refresh_cooldown, refresh_random_range, cached: 0.0, cooldown: 0.0, has_run: false, force_next_run: false }
    }

    /// port: TimeCachedValue.Get (the cached-return test)
    #[rsf_port::track]
    pub fn due(&self, now: f32, force: bool) -> bool {
        !(now - self.cooldown < self.refresh_cooldown && !force && self.has_run && !self.force_next_run)
    }

    /// port: TimeCachedValue.Get (the refresh before `updateValue`): the cooldown draw. Unkeyed:
    /// the census can't patch the generic `Get`, so its draw is its caller's next one.
    #[rsf_port::track]
    pub fn begin_refresh(&mut self, now: f32, rng: &mut UnityRandom) {
        self.has_run = true;
        self.force_next_run = false;
        let r = 0.0 - rng.range(0.0, self.refresh_random_range);
        self.cooldown = now - r;
    }
}
