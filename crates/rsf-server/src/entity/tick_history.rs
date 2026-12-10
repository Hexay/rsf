//! `BasePlayer.tickHistory`: the positions of the player's last accepted ticks (about
//! `antihack.tickhistorytime` seconds of them), which melee validation measures hits against.
//! Seam for W4: every moving tick counts as a valid position change until rsf-antihack's
//! verdicts gate it (BasePlayer.GatherPlayersPosChanged adds only `PositionChange.Valid`).

use std::collections::VecDeque;

use crate::math::cast::MonoClamp;

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::{Bounds, Obb};
use rsf_physics::{Quat, Vec3 as PVec3};

use super::Transform;
use super::time_average::TimeAverage;
use crate::sim::SimTime;

/// `antihack.tickhistorytime`.
const TICK_HISTORY_TIME: f32 = 0.5;
/// `BasePlayer.tickHistory = new TickHistory(16)`.
const INITIAL_CAPACITY: usize = 16;

#[derive(Component, Debug, Clone)]
pub struct TickHistory {
    points: VecDeque<PVec3>,
    /// `BasePlayer.ticksPerSecond`.
    rate: TimeAverage,
}

impl Default for TickHistory {
    fn default() -> Self {
        Self {
            points: VecDeque::with_capacity(INITIAL_CAPACITY),
            rate: TimeAverage::default(),
        }
    }
}

impl TickHistory {
    /// port: TickHistory.AddPoint — drops the oldest beyond `limit` (`tickHistoryCapacity`).
    #[crate::probe::hit]
    fn add_point(&mut self, p: PVec3, limit: usize) {
        while limit > 0 && self.points.len() >= limit {
            self.points.pop_front();
        }
        self.points.push_back(p);
    }

    /// port: TickHistory.Distance — the nearest the player's bounds came to `point` along the
    /// segments between recorded ticks and its current position (no parent: identity matrix).
    /// Empty: `player.Distance(point)`, the caller's.
    #[crate::probe::hit]
    pub fn distance(&self, position: PVec3, rotation: Quat, bounds: Bounds, point: PVec3) -> f32 {
        let at = |p: PVec3| Obb::new(p, PVec3::ONE, rotation, bounds).distance(point);
        if self.points.is_empty() {
            return at(position);
        }
        let mut best = f32::MAX;
        for (i, &a) in self.points.iter().enumerate() {
            let b = self.points.get(i + 1).copied().unwrap_or(position);
            best = best.min(at(closest_on_segment(a, b, point)));
        }
        best
    }
}

/// port: Line.ClosestPoint(Vector3)
#[crate::probe::hit]
pub fn closest_on_segment(a: PVec3, b: PVec3, p: PVec3) -> PVec3 {
    let d = b - a;
    let len = magnitude(d);
    if len < 0.001 {
        return a;
    }
    let dir = rsf_physics::v3(d.x / len, d.y / len, d.z / len);
    a + dir * (p - a).dot(dir).mono_clamp(0.0, len)
}

/// `Vector3.magnitude` (Mono: summed and rooted wide).
pub fn magnitude(v: PVec3) -> f32 {
    let (x, y, z) = (f64::from(v.x), f64::from(v.y), f64::from(v.z));
    (x * x + y * y + z * z).sqrt() as f32
}

/// port: TickHistory.Reset(Vector3) — on spawn and teleport.
#[crate::probe::hit]
pub fn reset(world: &mut World, e: Entity) {
    let Some(pos) = world.get::<Transform>(e).map(|t| t.position) else {
        return;
    };
    let mut h = world.get::<TickHistory>(e).cloned().unwrap_or_default();
    h.points.clear();
    h.points.push_back(pos.into());
    world.entity_mut(e).insert(h);
}

/// port: BasePlayer.GatherPlayersPosChanged (one valid position change) — `ticksPerSecond`
/// counts it, the point joins the history capped at `ceil(ticksPerSecond × tickhistorytime)`.
#[crate::probe::hit]
pub fn record(world: &mut World, e: Entity) {
    let now = f64::from(world.resource::<SimTime>().seconds());
    let Some(pos) = world.get::<Transform>(e).map(|t| t.position) else {
        return;
    };
    let mut h = world.get::<TickHistory>(e).cloned().unwrap_or_default();
    h.rate.increment();
    let per_second = h.rate.calculate(now) as f32;
    let capacity = crate::math::mathf::ceil_to_int(per_second * TICK_HISTORY_TIME).max(1) as usize;
    h.add_point(pos.into(), capacity);
    world.entity_mut(e).insert(h);
}
