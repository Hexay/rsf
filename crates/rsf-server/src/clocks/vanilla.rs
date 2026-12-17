//! Vanilla's `Time.time` in a replayed window. From the opening ours' clock runs `open − origin +
//! lag` ahead of vanilla's (the frame grid's offset, `grid::start`): ~0 since the replay runs the
//! save gap's end part after the mark (docs/net/replay/STATEDIFF.md § World-state diff (Clocks)); before the opening
//! vanilla's stands at `frame_origin`. Frame-phase ports (Gen2 brains) read this, not `SimTime`. Live: `SimTime`; lockstep: `determinism::start::time`.

use bevy_ecs::prelude::*;

use crate::gather::pins::SpawnPins;
use crate::sim::SimTime;

/// Ours' clock minus vanilla's from the window's opening.
#[derive(Resource, Debug, Clone, Copy)]
pub struct Shift(pub f64);

/// At the window's opening (`populate::pinned::start_clock`), when the pins carry vanilla's origin.
pub fn start(world: &mut World) {
    let Some(c) = world.get_resource::<SpawnPins>().map(|p| &p.clocks) else { return };
    let Some(origin) = c.frame_origin else { return };
    let shift = world.resource::<SimTime>().now.as_secs_f64() - origin + c.frame_lag;
    tracing::info!("vanilla clock: ours runs {shift:.4}s ahead from the opening");
    world.insert_resource(Shift(shift));
}

/// Vanilla's `Time.time` now: under lockstep, `determinism::start::time`.
pub fn time(world: &World) -> f64 {
    if world.contains_resource::<crate::determinism::start::StartFrame>() {
        return f64::from(crate::determinism::start::time(world));
    }
    let sim = world.resource::<SimTime>();
    if let Some(t) = sim.grid_tt {
        return f64::from(t);
    }
    let now = sim.now.as_secs_f64();
    if let Some(s) = world.get_resource::<Shift>() {
        return now - s.0;
    }
    match world.get_resource::<SpawnPins>().and_then(|p| p.clocks.frame_origin) {
        Some(origin) => now.min(origin),
        None => now,
    }
}

/// A `determinism::start::time` stamp (another system's) on vanilla's clock; they differ only by a
/// window's `Shift`.
pub fn at(world: &World, sim: f64) -> f64 {
    world.get_resource::<Shift>().map_or(sim, |s| sim - s.0)
}

/// [`at`]'s inverse: a vanilla `Time.time` instant on ours' `SimTime` (invokes, timers).
pub fn sim_at(world: &World, vanilla: f64) -> f64 {
    world.get_resource::<Shift>().map_or(vanilla, |s| vanilla + s.0)
}
