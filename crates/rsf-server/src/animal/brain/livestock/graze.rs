//! Live mode's `OvergrazedArea.RegisterGraze` (rsf-ai `GrazedCells`): an animal's grazes this
//! tick, tallied after its FSM tick; the cells that tip return their `MarkOvergrazed` positions,
//! which live.rs spawns before the next animal ticks.

use bevy_ecs::prelude::*;
use rsf_ai::livestock::overgrazing::{GrazeEnv, GrazedCell, GrazedCells};
use rsf_ai::math::V3;

use crate::livestock::overgrazed::is_overgrazed_read;
use crate::math::Vec3;

struct Env<'a> {
    world: &'a World,
    now: f32,
    marks: Vec<V3>,
}

impl GrazeEnv for Env<'_> {
    fn time(&self) -> f32 {
        self.now
    }
    fn overgrazed_area_at(&mut self, p: V3, radius: f32) -> bool {
        let near = |q: &V3| ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)).sqrt() < radius;
        is_overgrazed_read(self.world, Vec3 { x: p[0], y: p[1], z: p[2] }) || self.marks.iter().any(near)
    }
    fn spawn_overgrazed_area(&mut self, p: V3) -> bool {
        self.marks.push(p);
        true
    }
    fn log(&mut self, _message: &str) {}
}

/// GrazedCells at the window's start mark (`overgraze_cell`, a static never saved); empty where the
/// capture predates the pin.
pub(super) fn start_cells(world: &World) -> GrazedCells {
    let pinned = world.get_resource::<crate::gather::pins::SpawnPins>().map_or(&[][..], |p| p.clocks.overgraze_cell.as_slice());
    if pinned.is_empty() {
        tracing::debug!(target: "rsf_server::validate", "livestock: no overgraze_cell at the window start; GrazedCells starts empty");
    }
    let cells = pinned.iter().map(|&([x, z], count, t)| ((x, z), GrazedCell { count, last_grazed: f32::from_bits(t) }));
    GrazedCells(cells.collect())
}

/// Whether a replay's `overgraze` pins still carry the herd's marks: they name no grazer, so only
/// `rsf.livestock.live` drops them (live.rs `drop_pins`), and a fresh animal's marks would land twice.
/// A det run records none: its herd marks its own.
pub(super) fn pinned(world: &World, herd_live: bool) -> bool {
    !herd_live && !crate::determinism::det(world) && world.contains_resource::<crate::gather::pins::SpawnPins>()
}

/// `grazes` (drained) through `cells`; the positions to mark overgrazed.
// TODO(exact): vanilla tallies inside the FSM tick (later reads that tick see the area)
pub(super) fn tally(world: &World, cells: &mut GrazedCells, now: f64, grazes: &mut Vec<V3>) -> Vec<V3> {
    let mut env = Env { world, now: now as f32, marks: Vec::new() };
    if grazes.is_empty() {
        return Vec::new();
    }
    let cv = crate::livestock::convars::graze(world);
    for p in grazes.drain(..) {
        cells.register_graze(&mut env, &cv, p);
    }
    env.marks
}
