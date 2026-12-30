//! `InvokeRepeating` on ours' clock: the start, and each run's next one.

use bevy_ecs::prelude::*;

use super::{Invoke, Invokes, next_seq, schedule_at};
use crate::sim::SimTime;

/// A call the running tick fired.
#[derive(Debug, Clone)]
pub(super) struct Run {
    pub kind: Invoke,
    pub at: f32,
    pub seq: u64,
    /// Cancelled since it fired, and not started again.
    pub cancelled: bool,
    pub repeating: bool,
}

/// `InvokeRepeating(action, delay, …)`: each run calls [`repeat_at`] for the next.
pub fn schedule_repeating(world: &mut World, e: Entity, kind: Invoke, delay: f32) {
    let at = world.resource::<SimTime>().seconds() + delay;
    schedule_at(world, e, kind, at, true, next_seq());
}

/// The next run of a repeating `kind`, from its run: `DoTick` moves its due time in place, so it keeps its slot among the
/// calls, and a cancel or a new start of the same tick stands.
pub fn repeat_at(world: &mut World, e: Entity, kind: Invoke, at: f32) {
    let inv = world.get::<Invokes>(e);
    let run = inv.and_then(|inv| inv.2.0.iter().find(|f| f.kind == kind));
    if run.is_some_and(|f| f.cancelled) || inv.is_some_and(|inv| inv.0.iter().any(|(_, k, _)| *k == kind)) {
        return;
    }
    let seq = run.map_or_else(next_seq, |f| f.seq);
    schedule_at(world, e, kind, at, true, seq);
}

/// [`repeat_at`], `delay` from now.
pub fn repeat_in(world: &mut World, e: Entity, kind: Invoke, delay: f32) {
    let at = world.resource::<SimTime>().seconds() + delay;
    repeat_at(world, e, kind, at);
}
