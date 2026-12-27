//! The sky clock as an invoke in one of vanilla's frames reads it: `TOD_Time.Update` is an `Update`, invokes run in
//! `InvokeHandlerBase.LateUpdate`, so the frame's own `deltaTime` is in and no later one, whichever step of ours takes the invoke.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;

use super::tod::{Cycle, TodClock, day_length};
use crate::clocks::frames;
use crate::sim::SimTime;

/// The clock before each of the latest advances, oldest first, with the seconds that advance ran.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Past(VecDeque<(f32, Cycle, f32, f32)>);

impl Past {
    /// Kept as far back as a run can come after its frame's start (`Time.time` moves by `MAX_DELTA` a frame at most), and a step.
    fn push(&mut self, at: (f32, Cycle, f32, f32)) {
        self.0.push_back(at);
        let mut kept: f32 = self.0.iter().map(|p| p.0).sum();
        while let Some(first) = self.0.front().map(|p| p.0).filter(|first| kept - first > 2.0 * SimTime::MAX_DELTA) {
            kept -= first;
            self.0.pop_front();
        }
    }
}

impl TodClock {
    /// [`TodClock::advance`], the clock before it kept in `past`.
    pub(super) fn advance_kept(&mut self, delta: f32, day_length: f32) -> u32 {
        self.past.push((delta, self.cycle, self.fraction, self.hold));
        self.advance(delta, day_length)
    }

    /// The clock `n` kept advances ago (the oldest kept, if fewer).
    fn rewound(&self, n: usize) -> TodClock {
        let mut c = self.clone();
        if let Some(&(_, cycle, fraction, hold)) = self.past.0.get(self.past.0.len().saturating_sub(n)) {
            (c.cycle, c.fraction, c.hold) = (cycle, fraction, hold);
        }
        c
    }

    /// The clock `since` seconds after now, before now when negative.
    fn moved(&self, since: f64, length: f32) -> TodClock {
        let (mut since, mut n) = (since, 0);
        for &(ran, ..) in self.past.0.iter().rev() {
            if since >= 0.0 {
                break;
            }
            since += f64::from(ran);
            n += 1;
        }
        let mut c = self.rewound(n);
        if since > 0.0 {
            c.advance(since as f32, length);
        }
        c
    }
}

/// `Cycle.Hour` as an invoke in vanilla's frame at `Time.time` `frame` reads it.
pub fn hour_in_frame(world: &World, frame: f32) -> Option<f32> {
    let c = world.get_resource::<TodClock>()?;
    let length = day_length(world, c.day_length)?;
    let read = match frames::through(world, frame) {
        Some(t) => {
            let mut read = c.rewound(t.past);
            t.pending.into_iter().for_each(|dt| _ = read.advance(dt, length));
            read
        }
        None => {
            // The clock stands at the last step's time: this step's update comes after the invokes.
            let step = f64::from(world.resource::<SimTime>().delta);
            frames::vanilla_now(world).map_or_else(|| c.clone(), |now| c.moved(f64::from(frame) - (now - step), length))
        }
    };
    Some(read.cycle.hour)
}
