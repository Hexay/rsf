//! A `LivestockAnimal` `PersistentTimer` run as its pending `Fire` invoke (milk.rs' shape): running =
//! the invoke pending, `timeLeft` = its due time.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::PersistentTimer;

use crate::entity::invoke::{Invoke, due_at, schedule_from};

/// `PersistentTimerSet.Register` order: ServerInit's pregnancy (2) and breed cooldown (3), InitAging's
/// age (1), InitDung's dung (4), then Cow's milk (5) / Sheep's shear (6).
const REGISTERED: [i32; 6] = [2, 3, 1, 4, 5, 6];

pub struct Persistent {
    pub id: i32,
    pub fire: Invoke,
}

fn rank(id: i32) -> usize {
    REGISTERED.iter().position(|&r| r == id).unwrap_or(REGISTERED.len())
}

impl Persistent {
    /// port: PersistentTimer.Start — `CancelInvoke(Fire)`, `timeLeft = TimeUntil(max(0, duration))`
    /// from the caller's `Time.time` `now`, `Invoke(Fire)`. `onStarted` is the caller's.
    #[crate::probe::hit]
    pub fn start(&self, world: &mut World, e: Entity, now: f32, duration: f32) {
        schedule_from(world, e, self.fire, now, duration.max(0.0));
    }

    /// `IsRunning`.
    pub fn is_running(&self, world: &World, e: Entity) -> bool {
        due_at(world, e, self.fire).is_some()
    }

    /// port: PersistentTimerSet.CopyTo of this timer from `from` onto `to` at `now`: a running one
    /// starts on `to` for its `Remaining`, else `to`'s stops. `onStarted` is the caller's.
    #[crate::probe::hit]
    pub fn copy(&self, world: &mut World, from: Entity, to: Entity, now: f32) -> bool {
        match due_at(world, from, self.fire) {
            Some(at) => {
                self.start(world, to, now, (at - now).max(0.0));
                true
            }
            None => {
                crate::entity::invoke::cancel(world, to, self.fire);
                false
            }
        }
    }

    /// port: PersistentTimerSet.Save — this timer's entry while running (`RemainingFrom(time)`), in
    /// registration order among `timers`.
    #[crate::probe::hit]
    pub fn save(&self, world: &World, e: Entity, time: f32, timers: &mut Vec<PersistentTimer>) {
        let Some(at) = due_at(world, e, self.fire) else { return };
        timers.retain(|t| t.id != self.id);
        let i = timers.iter().position(|t| rank(t.id) > rank(self.id)).unwrap_or(timers.len());
        timers.insert(i, PersistentTimer { id: self.id, remaining: (at - time).max(0.0) });
    }
}
