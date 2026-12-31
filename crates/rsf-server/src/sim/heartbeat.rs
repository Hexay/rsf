//! `ServerMgr.DoHeartbeat`'s timer: `InvokeRepeating("DoHeartbeat", 1f, 1f)` from the server's start. Its
//! phase is that start's, constant for the whole run. A replay takes vanilla's from its recording
//! (`rsf.pins` `clocks.heartbeat`, tools/replay `heartbeat`), and runs each beat in vanilla's frame.

use std::time::Duration;

use bevy_ecs::prelude::*;

use crate::clocks::grid::TimerFrame;
use crate::gather::pins::SpawnPins;
use crate::sim::SimTime;

const PERIOD: Duration = Duration::from_secs(1);

#[derive(Debug, Clone)]
pub struct Heartbeat {
    next: Duration,
    /// The recording's phase was taken over.
    pinned: bool,
    /// The recorded frames, empty without them.
    frames: Vec<TimerFrame>,
}

impl Heartbeat {
    /// The server starts at `start`: the first beat is one period later.
    pub fn new(start: Duration) -> Self {
        Self::first_at(start + PERIOD)
    }

    pub fn first_at(next: Duration) -> Self {
        Self { next, pinned: false, frames: Vec::new() }
    }

    /// When the next beat runs: the start of vanilla's first frame it is due in, else when it falls due.
    /// Gotcha: the frame before can still have packets and an inventory run after the due time (accept-more-v1 596887#22).
    pub fn next(&self) -> Duration {
        self.frames.get(self.frames.partition_point(|f| f.takes < self.next)).map_or(self.next, |f| f.start)
    }

    /// When the beat to run by `now` runs ([`Self::next`]). Beats missed in a long frame run once; the phase stays. `frame`:
    /// the recorded `Time.time` of the frame stepped at `now`, if one is known. Gotcha: Unity's timer compares the
    /// double it was rounded from; any other step (a packet's) takes no later beat (mount-staletick 9502#35).
    pub fn due(&mut self, now: Duration, frame: Option<f32>) -> Option<Duration> {
        let rounding = frame.filter(|_| self.pinned).map_or(0.0, crate::clocks::grid::half_step);
        let by = now + Duration::from_secs_f64(rounding);
        let at = self.next();
        if by < at {
            return None;
        }
        self.next = first_after(self.next, by);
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
        self.frames = crate::clocks::grid::timer_frames(world);
        tracing::info!("heartbeat: the recording's phase, next beat in {ahead:.4}s");
    }
}

fn first_after(mut next: Duration, now: Duration) -> Duration {
    while next <= now {
        next += PERIOD;
    }
    next
}
