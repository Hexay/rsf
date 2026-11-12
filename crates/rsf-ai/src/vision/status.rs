//! `SenseComponent.VisibilityStatus`: what the sense memory keeps per entity (clarity, how long
//! seen/unseen/watched/aimed at, last known and predicted position, surprise, camping).

use super::{Body, sight};
use crate::math::{self, V3};

fn w(x: f32) -> f64 {
    f64::from(x)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub is_first_aware: bool,
    pub clarity: f32,
    pub time_visible: f32,
    pub time_not_visible: f32,
    pub time_aware_and_visible: f32,
    pub time_not_aware_and_visible: f32,
    pub time_watched: f32,
    pub time_not_watched: f32,
    pub time_aimed_at: f32,
    pub time_not_aimed_at: f32,
    pub last_known: V3,
    pub predicted: V3,
    pub last_time_surprised: Option<f64>,
    pub is_camping: bool,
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
    pub fn is_aware(&self) -> bool {
        self.clarity >= 1.0
    }

    pub fn is_visible(&self) -> bool {
        self.time_visible > 0.0
    }

    /// port: Rust.Ai.Gen2.SenseComponent.VisibilityStatus.UpdateVisibility
    pub fn update(&mut self, u: &Update, visible: bool, dt: f32, gain: f32, lkp_override: Option<V3>, min_clarity: Option<f32>) {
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

    fn should_be_surprised(&self, u: &Update, prev_lkp: V3) -> bool {
        if self.time_not_aware_and_visible <= 4.0 {
            return false;
        }
        sight::angle(u.me_fwd, math::sub(self.last_known, u.me_pos)) > 45.0 || math::distance(prev_lkp, self.last_known) > 20.0
    }
}

/// A `Dictionary<BaseEntity, V>` in its enumeration order: slot order, a removed slot reused by
/// the next add (last freed first).
#[derive(Debug, Clone, PartialEq)]
pub struct Dict<V> {
    slots: Vec<Option<(u64, V)>>,
    free: Vec<usize>,
}

impl<V> Default for Dict<V> {
    fn default() -> Self {
        Self { slots: Vec::new(), free: Vec::new() }
    }
}

impl<V> Dict<V> {
    pub fn get(&self, k: u64) -> Option<&V> {
        self.slots.iter().flatten().find(|e| e.0 == k).map(|e| &e.1)
    }

    pub fn get_mut(&mut self, k: u64) -> Option<&mut V> {
        self.slots.iter_mut().flatten().find(|e| e.0 == k).map(|e| &mut e.1)
    }

    pub fn contains(&self, k: u64) -> bool {
        self.get(k).is_some()
    }

    /// `Add`/`[k] =`: overwrites in place, else takes the last freed slot.
    pub fn insert(&mut self, k: u64, v: V) {
        if let Some(e) = self.get_mut(k) {
            *e = v;
        } else if let Some(i) = self.free.pop() {
            self.slots[i] = Some((k, v));
        } else {
            self.slots.push(Some((k, v)));
        }
    }

    pub fn remove(&mut self, k: u64) -> Option<V> {
        let i = self.slots.iter().position(|e| e.as_ref().is_some_and(|e| e.0 == k))?;
        self.free.push(i);
        self.slots[i].take().map(|e| e.1)
    }

    pub fn keys(&self) -> Vec<u64> {
        self.slots.iter().flatten().map(|e| e.0).collect()
    }

    pub fn iter(&self) -> impl Iterator<Item = (u64, &V)> {
        self.slots.iter().flatten().map(|e| (e.0, &e.1))
    }

    pub fn len(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
