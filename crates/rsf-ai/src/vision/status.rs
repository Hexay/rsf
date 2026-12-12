//! `SenseComponent.VisibilityStatus`: what the sense memory keeps per entity (clarity, how long
//! seen/unseen/watched/aimed at, last known and predicted position, surprise, camping).

use super::{Body, sight};
use crate::math::{self, V3};

fn w(x: f32) -> f64 {
    f64::from(x)
}

/// The `WaterLevel.WaterInfo` fields sense code reads.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WaterInfo {
    pub current_depth: f32,
    pub surface_level: f32,
    pub terrain_height: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub is_first_aware: bool,
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.get_clarity
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.set_clarity
    pub clarity: f32,
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.get_timeVisible
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.set_timeVisible
    pub time_visible: f32,
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.get_timeNotVisible
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.set_timeNotVisible
    pub time_not_visible: f32,
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.get_timeAwareAndVisible
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.set_timeAwareAndVisible
    pub time_aware_and_visible: f32,
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.get_timeNotAwareAndVisible
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.set_timeNotAwareAndVisible
    pub time_not_aware_and_visible: f32,
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.get_timeWatched
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.set_timeWatched
    pub time_watched: f32,
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.get_timeNotWatched
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.set_timeNotWatched
    pub time_not_watched: f32,
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.get_timeAimedAt
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.set_timeAimedAt
    pub time_aimed_at: f32,
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.get_timeNotAimedAt
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.set_timeNotAimedAt
    pub time_not_aimed_at: f32,
    pub last_known: V3,
    pub predicted: V3,
    pub last_time_surprised: Option<f64>,
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.get_IsCamping
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.set_IsCamping
    pub is_camping: bool,
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.get_lastWaterInfo
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.set_lastWaterInfo
    pub last_water_info: Option<WaterInfo>,
    pub last_time_in_water_updated: Option<f64>,
}

/// What `isInWaterCached` reads of the target: `ToNonNpcPlayer` (else false) and, per refresh,
/// `GetMounted() is BaseMountable` and `WaterLevel.GetWaterInfo(position + offset, false, false)`.
pub trait WaterProbe {
    fn non_npc_player(&self) -> bool;
    fn mounted(&self) -> bool;
    fn position(&self) -> V3;
    fn water_info(&mut self, at: V3) -> WaterInfo;
}

impl Status {
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.Reset
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.EnterPool
    pub fn enter_pool(&mut self) {
        self.reset();
    }

    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.LeavePool
    pub fn leave_pool(&mut self) {
        self.reset();
    }

    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.GetFromPool
    /// A fresh (reset) status for `u`'s pair, updated once. `valid` as [`Status::check_valid`].
    pub fn get_from_pool(u: &Update, valid: bool, visible: bool, dt: f32, gain: f32, lkp_override: Option<V3>, min_clarity: Option<f32>) -> Self {
        let mut st = Self::default();
        if valid {
            st.update(u, visible, dt, gain, lkp_override, min_clarity);
        }
        st
    }

    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.CheckValid
    /// `UpdateVisibility` does nothing when this is false (owner or target not `IsValid`).
    pub fn check_valid(owner_valid: bool, target_valid: bool, log_issues: bool, log_error: impl FnOnce(&str)) -> bool {
        if !owner_valid || !target_valid {
            if log_issues {
                // TODO(exact): vanilla formats both entities' ToString(); ours has no names here.
                log_error("SenseComponent:UpdateVisibility NRE");
            }
            return false;
        }
        true
    }

    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.get_isInWaterCached
    /// `now` = `Time.timeAsDouble`; refreshes `last_water_info` at most once a second.
    pub fn is_in_water_cached(&mut self, target: &mut impl WaterProbe, now: f64) -> bool {
        if !target.non_npc_player() {
            return false;
        }
        let stale = self.last_time_in_water_updated.is_none_or(|t| now - t > 1.0);
        if self.last_water_info.is_none() || stale {
            let off = if target.mounted() { [0.0, -0.5, 0.0] } else { [0.0; 3] };
            self.last_water_info = Some(target.water_info(math::add(target.position(), off)));
            self.last_time_in_water_updated = Some(now);
        }
        self.last_water_info.is_some_and(|w| w.current_depth >= 0.3)
    }

    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.Accuracy
    pub fn accuracy(&self) -> f32 {
        if !self.is_aware() { 0.0 } else { math::remap_clamped(self.clarity, 1.0, 2.0, 0.0, 1.0) }
    }

    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.TryConsumeSurprise
    pub fn try_consume_surprise(&mut self) -> bool {
        self.last_time_surprised.take().is_some()
    }
}

impl Default for Status {
    /// `Reset`.
    fn default() -> Self {
        Self {
            is_first_aware: true,
            clarity: 0.0,
            time_visible: 0.0,
            time_not_visible: 100.0,
            time_aware_and_visible: 0.0,
            time_not_aware_and_visible: 100.0,
            time_watched: 0.0,
            time_not_watched: 100.0,
            time_aimed_at: 0.0,
            time_not_aimed_at: 100.0,
            last_known: [0.0; 3],
            predicted: [0.0; 3],
            last_time_surprised: None,
            is_camping: false,
            last_water_info: None,
            last_time_in_water_updated: None,
        }
    }
}

/// What an update reads of the owner and the entity.
pub struct Update<'a> {
    pub me_pos: V3,
    pub me_fwd: V3,
    pub target: &'a Body,
    pub now: f64,
    pub watched_angle: f32,
    pub aimed_at_angle: f32,
}

impl Status {
    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.get_IsAware
    pub fn is_aware(&self) -> bool {
        self.clarity >= 1.0
    }

    pub fn is_visible(&self) -> bool {
        self.time_visible > 0.0
    }

    /// port: Rust.Ai.Gen2.SenseComponent.VisibilityStatus.UpdateVisibility
    pub fn update(&mut self, u: &Update, visible: bool, dt: f32, gain: f32, lkp_override: Option<V3>, min_clarity: Option<f32>) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.SenseComponent.VisibilityStatus.UpdateVisibility");
        let was_aware = self.is_aware();
        let prev_lkp = self.last_known;
        if let Some(m) = min_clarity {
            self.clarity = self.clarity.max(m);
        } else if gain > 0.0 {
            self.clarity = (w(self.clarity) + w(gain) * (w(dt) / 1.0)) as f32;
        } else {
            self.clarity = (w(self.clarity) - w(dt) / 3.0) as f32;
        }
        self.clarity = self.clarity.clamp(0.0, 2.0);
        let aware = self.clarity >= 1.0;
        let at = u.target.position;
        if let Some(p) = lkp_override {
            self.last_known = p;
            self.predicted = p;
        } else if visible && aware {
            self.last_known = at;
            self.predicted = at;
        }
        if self.time_not_aware_and_visible < 1.0 {
            self.predicted = at;
        }
        if self.is_first_aware || (!was_aware && aware && self.should_be_surprised(u, prev_lkp)) {
            self.last_time_surprised = Some(u.now);
        }
        if self.last_time_surprised.is_some_and(|t| u.now - t > 3.0) {
            self.last_time_surprised = None;
        }
        if !self.is_first_aware && !was_aware && aware && self.time_not_visible >= 2.0 && self.time_not_visible < 15.0 {
            self.is_camping = math::distance(prev_lkp, self.last_known) < 6.0;
        }
        if visible {
            self.time_not_visible = 0.0;
            self.time_visible += dt;
        } else {
            self.time_visible = 0.0;
            self.time_not_visible += dt;
            self.time_aware_and_visible = 0.0;
            self.time_not_aware_and_visible += dt;
        }
        if !aware {
            self.time_watched = 0.0;
            self.time_not_watched += dt;
            self.time_aimed_at = 0.0;
            self.time_not_aimed_at += dt;
            return;
        }
        if visible {
            self.time_not_aware_and_visible = 0.0;
            self.time_aware_and_visible += dt;
        }
        let (look, from) = match &u.target.player {
            Some(p) => (p.head_forward, p.eyes),
            None => (math::rotate(u.target.rotation, [0.0, 0.0, 1.0]), at),
        };
        let cos = math::dot(look, math::normalized(math::sub(u.me_pos, from)));
        let angle = (w((w(cos)).acos() as f32) * w(57.29578f32) * 2.0) as f32;
        let watched = angle < u.watched_angle;
        if watched {
            self.time_not_watched = 0.0;
            self.time_watched += dt;
        } else {
            self.time_watched = 0.0;
            self.time_not_watched += dt;
        }
        let aimed = watched && u.target.player.as_ref().is_some_and(|p| p.aiming && angle < u.aimed_at_angle && p.scares_when_aimed);
        if aimed {
            self.time_not_aimed_at = 0.0;
            self.time_aimed_at += dt;
        } else {
            self.time_aimed_at = 0.0;
            self.time_not_aimed_at += dt;
        }
        self.is_first_aware = false;
    }

    /// port: Rust.Ai.Gen2.SenseComponent+VisibilityStatus.ShouldBeSurprised
    fn should_be_surprised(&self, u: &Update, prev_lkp: V3) -> bool {
        if self.time_not_aware_and_visible <= 4.0 {
            return false;
        }
        sight::angle(u.me_fwd, math::sub(self.last_known, u.me_pos)) > 45.0 || math::distance(prev_lkp, self.last_known) > 20.0
    }
}

pub use super::dict::Dict;
