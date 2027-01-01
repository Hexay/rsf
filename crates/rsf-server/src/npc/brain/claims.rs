//! The zones' `AIPoint` users (`rsf_npc::ai_point`) and the `ClearUsed` invoke a timed
//! `SetUsedBy` leaves on the point; an untimed one or `ClearIfUsedBy` leaves that invoke pending.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_npc::ai_point::{AiPoint, PointHost};

use super::data::split;
use super::overrides::VIRTUAL;
use super::{Live, NpcAi};
use crate::entity::invoke_handler::{InvokeHandler, Key, cancel_invoke, invoke_keyed};
use crate::entity::invoke_sender::Sender;

pub const CLEAR_USED: &str = "AIPoint.ClearUsed";

#[derive(Debug, Default)]
pub struct Claims {
    points: HashMap<u64, AiPoint>,
    /// `ClearUsed`'s due time where no lockstep handler runs it.
    dues: HashMap<u64, f32>,
}

impl Claims {
    fn clear(&mut self, point: u64) {
        self.dues.remove(&point);
        if let Some(p) = self.points.get_mut(&point) {
            p.clear_used();
        }
    }

    /// `point` once a `ClearUsed` that ran before `now` is applied.
    pub(crate) fn at(&mut self, point: u64, now: f32) -> AiPoint {
        if self.dues.get(&point).is_some_and(|&due| due < now) {
            self.clear(point);
        }
        self.points.get(&point).copied().unwrap_or(AiPoint::new(point))
    }

    pub(crate) fn put(&mut self, p: AiPoint) {
        self.points.insert(p.id, p);
    }
}

/// `ClearUsed`, from the handler.
pub fn clear_used(world: &mut World, sender: Sender) {
    let Sender::AiPoint { point, .. } = sender else { return };
    if let Some(mut ai) = world.get_resource_mut::<NpcAi>() {
        ai.used.clear(point);
    }
}

/// A map zone's point is there still (a dwelling takes its own with it).
pub fn point_exists(world: &World, point: u64) -> bool {
    let (zone, cover, i) = split(point);
    let Some(z) = world.get_resource::<NpcAi>().and_then(|ai| ai.data.zones.get(zone)) else { return false };
    if cover { z.cover_points.get(i).is_some_and(|c| !c.gone) } else { z.move_points.get(i).is_some_and(|m| !m.gone) }
}

/// The component type of `point`.
pub fn point_type(point: u64) -> &'static str {
    if split(point).1 { "AICoverPoint" } else { "AIMovePoint" }
}

impl Live<'_> {
    fn point_sender(&self, point: u64) -> Sender {
        let zone = split(point).0;
        let parent = (zone >= VIRTUAL).then(|| self.virtual_parent(zone)).flatten();
        Sender::AiPoint { point, parent }
    }

    fn with_point(&mut self, point: u64, f: impl FnOnce(&mut AiPoint, &mut Self)) {
        let now = self.now();
        let mut p = self.used.at(point, now);
        f(&mut p, self);
        self.used.put(p);
    }

    pub(super) fn claim(&mut self, point: u64, duration: Option<f32>) {
        let me = Some(self.uid);
        self.with_point(point, |p, h| match duration {
            Some(d) => p.set_used_by_for(h, me, d),
            None => p.set_used_by(me),
        });
    }

    pub(super) fn release(&mut self, point: u64) {
        let me = Some(self.uid);
        self.with_point(point, |p, h| p.clear_if_used_by(h, me));
    }

    /// `currentUser`, unless destroyed.
    pub(super) fn user_of(&mut self, point: u64) -> Option<u64> {
        let now = self.now();
        self.used.at(point, now).current_user.filter(|&u| self.alive(u))
    }
}

impl PointHost for Live<'_> {
    fn alive(&mut self, ent: u64) -> bool {
        self.ent(ent).is_some()
    }
    fn cancel_clear_used(&mut self, point: u64) {
        self.used.dues.remove(&point);
        let sender = self.point_sender(point);
        cancel_invoke(self.w, sender, CLEAR_USED);
    }
    fn invoke_clear_used(&mut self, point: u64, delay: f32) {
        if self.w.contains_resource::<InvokeHandler>() {
            let sender = self.point_sender(point);
            invoke_keyed(self.w, Key::named(sender, CLEAR_USED), delay, -1.0, 0.0);
        } else {
            let due = self.now() + delay;
            self.used.dues.insert(point, due);
        }
    }
}
