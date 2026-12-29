//! The live server's frames: a packet or a timer waits for the next one. docs/server/SERVER-NET.md § Architecture.

use std::time::Duration;

use super::{Sim, frame_period};
use crate::net::{NetCommand, NetEvent};

impl Sim {
    /// When the live loop steps next: a frame after the last one, whatever falls due before.
    pub fn next_frame(&self) -> Duration {
        self.free_from + frame_period(&self.world)
    }

    /// The live loop at `now`: `waiting` goes into the frame if one is due, else stays.
    /// Gotcha: a step per packet gave bunched ticks a `TickDeltaTime` of microseconds, so `estimatedVelocity` (a
    /// leaving player's fall speed, a throw's) came out many times too high.
    pub fn live_frame(&mut self, now: Duration, waiting: &mut Vec<NetEvent>) -> Option<Vec<NetCommand>> {
        (now >= self.next_frame()).then(|| self.step(now, std::mem::take(waiting)))
    }
}
