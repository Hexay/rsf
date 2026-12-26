//! `ServerMgr.DoHeartbeat`'s timer: `InvokeRepeating("DoHeartbeat", 1f, 1f)` from the server's start. Its
//! phase is that start's, constant for the whole run. A replay takes vanilla's from its recording
//! (`rsf.pins` `clocks.heartbeat`, tools/replay `heartbeat`).

use std::time::Duration;

use bevy_ecs::prelude::*;

use crate::gather::pins::SpawnPins;
use crate::sim::SimTime;

const PERIOD: Duration = Duration::from_secs(1);

#[derive(Debug, Clone)]
pub struct Heartbeat {
    next: Duration,
    /// The recording's phase was taken over.
    pinned: bool,
}

impl Heartbeat {
    /// The server starts at `start`: the first beat is one period later.
    pub fn new(start: Duration) -> Self {
        Self::first_at(start + PERIOD)
    }

    pub fn first_at(next: Duration) -> Self {
        Self { next, pinned: false }
    }

    pub fn next(&self) -> Duration {
        self.next
    }

    /// When the beat due by `now` fell due. Beats missed in a long frame run once; the phase stays. Gotcha: a
    /// recorded phase is a frame's start, which `now` misses by the f32 `Time.time`'s rounding.
    pub fn due(&mut self, now: Duration) -> Option<Duration> {
        let by = if self.pinned { now + crate::clocks::grid::REACH } else { now };
        let at = self.next;
        if by < at {
            return None;
        }
        self.next = first_after(at, by);
        Some(at)
    }

    /// From the window's opening on, the beats of the recording's phase.
    pub fn follow_pins(&mut self, world: &World) {
        if self.pinned {
            return;
        }
        let Some(clocks) = world.get_resource::<SpawnPins>().map(|p| &p.clocks) else { return };
        let (Some(beat), Some(open)) = (clocks.heartbeat, crate::populate::pinned::clock(world)) else { return };
        let now = world.resource::<SimTime>().now;
        let ahead = (beat + clocks.frame_lag - open).rem_euclid(PERIOD.as_secs_f64());
        self.next = now + Duration::from_secs_f64(ahead);
        self.pinned = true;
        tracing::info!("heartbeat: the recording's phase, next beat in {ahead:.4}s");
    }
}

fn first_after(mut next: Duration, now: Duration) -> Duration {
    while next <= now {
        next += PERIOD;
    }
    next
}
