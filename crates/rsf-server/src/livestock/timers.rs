//! A `LivestockAnimal` `PersistentTimer` on ours' clock (milk.rs' shape): running = its entry
//! pending, `timeLeft` = its due time. Under lockstep the `InvokeHandler` runs [`FIRE`] instead and
//! the entry only holds `timeLeft`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::PersistentTimer;

use super::Timer;
use crate::entity::invoke::{Invoke, cancel, due_at, schedule_from};
use crate::entity::invoke_handler::{InvokeHandler, Key, invoke_keyed};
use crate::entity::invoke_lockstep;

pub const FIRE: &str = "PersistentTimer.Fire";

/// `PersistentTimerSet.Register` order: ServerInit's pregnancy (2) and breed cooldown (3), InitAging's
/// age (1), InitDung's dung (4), then Cow's milk (5) / Sheep's shear (6).
const REGISTERED: [i32; 6] = [2, 3, 1, 4, 5, 6];

const RUN: [&Persistent; 3] = [&super::age::TIMER, &super::dung::TIMER, &super::milk::TIMER];

pub struct Persistent {
    pub id: i32,
    pub fire: Timer,
}

fn rank(id: i32) -> usize {
    REGISTERED.iter().position(|&r| r == id).unwrap_or(REGISTERED.len())
}

/// port: PersistentTimer.Fire on lockstep's handler, of the timer whose id is the action's `seq`.
#[crate::probe::hit]
pub fn fire(world: &mut World, e: Entity, seq: u32) {
    let Some(t) = RUN.iter().find(|t| t.id as u32 == seq) else { return };
    cancel(world, e, t.entry());
    super::run_timer(world, e, t.fire);
}

/// Timer `t`'s entry came due on ours' clock.
pub fn ran_out(world: &mut World, e: Entity, t: Timer) {
    if !world.contains_resource::<InvokeHandler>() {
        super::run_timer(world, e, t);
    }
}

impl Persistent {
    fn entry(&self) -> Invoke {
        Invoke::Livestock(self.fire)
    }

    fn key(&self, e: Entity) -> Key {
        Key { sender: e.into(), method: FIRE, seq: self.id as u32 }
    }

    /// port: PersistentTimer.Start — `CancelInvoke(Fire)`, `timeLeft = TimeUntil(max(0, duration))`
    /// from the caller's `Time.time` `now`, `Invoke(Fire)`. `onStarted` is the caller's.
    #[crate::probe::hit]
    pub fn start(&self, world: &mut World, e: Entity, now: f32, duration: f32) {
        let duration = duration.max(0.0);
        schedule_from(world, e, self.entry(), now, duration);
        if invoke_lockstep::on_handler(world) {
            invoke_keyed(world, self.key(e), duration, -1.0, 0.0);
        }
    }

    /// port: PersistentTimer.Stop
    #[crate::probe::hit]
    fn stop(&self, world: &mut World, e: Entity) {
        cancel(world, e, self.entry());
        if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
            h.cancel_running(self.key(e));
        }
    }

    /// `timeLeft`'s end while `IsRunning`.
    pub fn due(&self, world: &World, e: Entity) -> Option<f32> {
        due_at(world, e, self.entry())
    }

    /// `IsRunning`.
    pub fn is_running(&self, world: &World, e: Entity) -> bool {
        self.due(world, e).is_some()
    }

    /// port: PersistentTimerSet.CopyTo of this timer from `from` onto `to` at `now`: a running one
    /// starts on `to` for its `Remaining`, else `to`'s stops. `onStarted` is the caller's.
    #[crate::probe::hit]
    pub fn copy(&self, world: &mut World, from: Entity, to: Entity, now: f32) -> bool {
        match self.due(world, from) {
            Some(at) => {
                self.start(world, to, now, (at - now).max(0.0));
                true
            }
            None => {
                self.stop(world, to);
                false
            }
        }
    }

    /// port: PersistentTimerSet.Save — this timer's entry while running (`RemainingFrom(time)`), in
    /// registration order among `timers`.
    #[crate::probe::hit]
    pub fn save(&self, world: &World, e: Entity, time: f32, timers: &mut Vec<PersistentTimer>) {
        let Some(at) = self.due(world, e) else { return };
        timers.retain(|t| t.id != self.id);
        let i = timers.iter().position(|t| rank(t.id) > rank(self.id)).unwrap_or(timers.len());
        timers.insert(i, PersistentTimer { id: self.id, remaining: (at - time).max(0.0) });
    }
}
