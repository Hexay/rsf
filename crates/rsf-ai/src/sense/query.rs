//! `SenseComponent`'s queries over the sense memory: a target's status, last known position,
//! the seen / once-perceived lists, and the refresh clock.

use crate::math::V3;
use crate::senses::Senses;
use crate::vision::{Sight, SightWorld, Status, sight};

impl Sight {
    /// port: Rust.Ai.Gen2.SenseComponent.GetVisibilityStatus
    pub fn visibility_status(&self, senses: &Senses, w: &impl SightWorld, id: u64, now: f64) -> Option<&Status> {
        if !senses.can_target(w.facts(id).as_ref(), now) {
            return None;
        }
        self.memory.get(id)
    }

    /// port: Rust.Ai.Gen2.SenseComponent.IsVisible
    pub fn is_visible(&self, senses: &Senses, w: &impl SightWorld, id: u64, now: f64) -> bool {
        self.visibility_status(senses, w, id, now).is_some_and(Status::is_visible)
    }

    /// port: Rust.Ai.Gen2.SenseComponent.GetSeenEntities
    pub fn seen_entities(&self, senses: &Senses, w: &impl SightWorld, now: f64, out: &mut Vec<u64>) {
        out.extend(self.memory.keys().into_iter().filter(|&id| self.is_visible(senses, w, id, now)));
    }

    /// port: Rust.Ai.Gen2.SenseComponent.GetOncePerceivedEntities
    pub fn once_perceived_entities(&self, senses: &Senses, w: &impl SightWorld, now: f64, out: &mut Vec<u64>) {
        out.extend(self.memory.keys().into_iter().filter(|&id| self.visibility_status(senses, w, id, now).is_some()));
    }

    /// port: Rust.Ai.Gen2.SenseComponent.ClearTarget
    /// With `forget`, the target's memory entry goes too.
    pub fn clear_target(&mut self, senses: &mut Senses, w: &impl SightWorld, forget: bool) {
        let Some(t) = senses.target.filter(|&t| w.facts(t).is_some()) else { return };
        if forget {
            self.forget(t);
        }
        senses.last_target_time = None;
        senses.target = None;
    }

    /// port: Rust.Ai.Gen2.SenseComponent.FindTarget
    /// An untargetable target is cleared and forgotten.
    pub fn find_target(&mut self, senses: &mut Senses, w: &impl SightWorld, now: f64) -> Option<u64> {
        if !senses.can_target(senses.target.and_then(|t| w.facts(t)).as_ref(), now) {
            self.clear_target(senses, w, true);
            return None;
        }
        senses.target
    }

    /// port: Rust.Ai.Gen2.SenseComponent.FindLKP
    #[allow(clippy::too_many_arguments)]
    pub fn find_lkp(&self, senses: &Senses, w: &impl SightWorld, id: u64, height_offset: bool, predict: bool, ignore_crouch: bool, now: f64) -> Option<V3> {
        let st = self.visibility_status(senses, w, id, now)?;
        let body = w.body(id)?;
        let lkp = if st.is_visible() && st.is_aware() {
            body.position
        } else if predict {
            st.predicted
        } else {
            st.last_known
        };
        Some(if height_offset { sight::los_point(&body, lkp, ignore_crouch) } else { lkp })
    }

    /// port: Rust.Ai.Gen2.SenseComponent.FindTargetLKP
    pub fn find_target_lkp(&mut self, senses: &mut Senses, w: &impl SightWorld, height_offset: bool, predict: bool, ignore_crouch: bool, now: f64) -> Option<V3> {
        let t = self.find_target(senses, w, now)?;
        self.find_lkp(senses, w, t, height_offset, predict, ignore_crouch, now)
    }

    /// port: Rust.Ai.Gen2.SenseComponent.FindTargetPosition
    pub fn find_target_position(&mut self, senses: &mut Senses, w: &impl SightWorld, now: f64) -> Option<V3> {
        let t = self.find_target(senses, w, now)?;
        w.body(t).map(|b| b.position)
    }

    /// port: Rust.Ai.Gen2.SenseComponent.FindTargetStatus
    pub fn find_target_status(&mut self, senses: &mut Senses, w: &impl SightWorld, now: f64) -> Option<&Status> {
        let t = self.find_target(senses, w, now)?;
        self.visibility_status(senses, w, t, now)
    }

    /// port: Rust.Ai.Gen2.SenseComponent.get_LastTickTime
    /// The getter: an unset time becomes `now` (and is stored).
    pub fn last_tick_time(&mut self, now: f64) -> f64 {
        *self.last_tick.get_or_insert(now)
    }

    /// port: Rust.Ai.Gen2.SenseComponent.set_LastTickTime
    pub fn set_last_tick_time(&mut self, t: f64) {
        self.last_tick = Some(t);
    }

    /// port: Rust.Ai.Gen2.SenseComponent.get_RefreshInterval
    /// `fast` = `ShouldRefreshFast`.
    pub fn refresh_interval(&self, fast: bool) -> f32 {
        if fast { self.params.min_refresh } else { self.params.max_refresh }
    }
}
