//! A step at a recorded `BasePlayer.InventoryUpdate` run alone. docs/net/replay/SESSIONS.md § Inventory runs.

use std::time::Duration;

use super::{Sim, SimTime, frame_period};
use crate::entity::inventory_tick;
use crate::net::{NetCommand, Outbox};

impl Sim {
    /// Whether nothing but a recorded run brings the step at `now`.
    pub(super) fn only_a_run(&self, now: Duration) -> bool {
        now < self.free_from + frame_period(&self.world)
            && !crate::clocks::grid::steps(&self.world)
            && !self.world.contains_resource::<crate::determinism::start::StartFrame>()
            && inventory_tick::next_due(&self.world) == Some(now)
    }

    /// Vanilla's run is late in a frame (`InvokeHandler.LateUpdate`), its `ServerMgr.Update` and timers already
    /// past: the runs go alone, and whatever fell due since the frame's start waits for the next frame, after
    /// its packets. The clock goes back to the last frame's, so that next frame gets its whole `deltaTime`.
    pub(super) fn run_step(&mut self, now: Duration) -> Vec<NetCommand> {
        let frame = *self.world.resource::<SimTime>();
        {
            let mut time = self.world.resource_mut::<SimTime>();
            time.grid_tt = None;
            time.set_delta(now.saturating_sub(frame.now).as_secs_f32());
            time.now = now;
        }
        let _probes = crate::probe::scope(&self.world);
        inventory_tick::run_due_updates(&mut self.world);
        self.world.flush();
        *self.world.resource_mut::<SimTime>() = frame;
        self.ran_to = now;
        crate::probe::trace::flush(&self.world);
        self.world.resource_mut::<Outbox>().take()
    }
}
