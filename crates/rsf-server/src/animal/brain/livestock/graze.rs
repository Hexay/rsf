//! Live mode's `OvergrazedArea.RegisterGraze` (rsf-ai `GrazedCells`): an animal's grazes this
//! tick, tallied after its FSM tick; the cells that tip return their `MarkOvergrazed` positions,
//! which live.rs spawns before the next animal ticks.

use bevy_ecs::prelude::*;
use rsf_ai::livestock::overgrazing::{GrazeConvars, GrazeEnv, GrazedCells};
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

/// `grazes` (drained) through `cells`; the positions to mark overgrazed.
// TODO(exact): vanilla tallies inside the FSM tick (later reads that tick see the area); GrazedCells at the window start is not an input (static, never saved)
pub(super) fn tally(world: &World, cells: &mut GrazedCells, now: f64, grazes: &mut Vec<V3>) -> Vec<V3> {
    let mut env = Env { world, now: now as f32, marks: Vec::new() };
    let cv = GrazeConvars::default();
    for p in grazes.drain(..) {
        cells.register_graze(&mut env, &cv, p);
    }
    env.marks
}
