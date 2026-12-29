use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_server::clocks::fixed::{begin_frame, each_step, grid_below};
use rsf_server::clocks::pins::Tick;
use rsf_server::gather::pins::SpawnPins;
use rsf_server::sim::SimTime;

/// A replay whose recording's first marker read `fixed` from `Time.fixedTime`.
fn replay(fixed: Option<f32>, origin: Option<f64>) -> World {
    let mut pins = SpawnPins::default();
    pins.clocks.frame_origin = origin;
    if let Some(t) = fixed {
        let mut row = Tick::default();
        row.dt = Some(t.to_bits());
        pins.clocks.fixed.insert("0".into(), [row].into());
    }
    let mut w = World::new();
    w.insert_resource(pins);
    w
}

/// The steps of 1/64 s frames from 41.39 s.
fn steps(mut w: World) -> Vec<f32> {
    let mut out = Vec::new();
    for k in 0..16 {
        let now = Duration::from_secs_f64(41.39 + f64::from(k) / 64.0);
        w.insert_resource(SimTime { now, ..Default::default() });
        begin_frame(&mut w);
        each_step(&mut w, |_, t| out.push(t));
    }
    out
}

#[test]
fn a_replay_steps_on_the_recordings_fixed_time() {
    assert_eq!(steps(replay(Some(41.34375), Some(41.0))), [41.40625, 41.46875, 41.53125, 41.59375]);
    assert_eq!(steps(replay(Some(18.1875), Some(41.0))), [41.4375, 41.5, 41.5625]);
}

#[test]
fn without_a_record_the_grid_stays() {
    let own = [41.4375, 41.5, 41.5625];
    assert_eq!(steps(World::new()), own, "live");
    assert_eq!(steps(replay(None, Some(41.0))), own);
    assert_eq!(steps(replay(Some(41.34375), None)), own, "Time.time unknown");
}

#[test]
fn a_frame_on_the_grid_still_has_its_step_ahead() {
    let live = World::new();
    assert_eq!(grid_below(&live, 41.5), 41.4375);
    assert_eq!(grid_below(&live, 41.51), 41.5);
    assert_eq!(grid_below(&replay(Some(41.34375), Some(41.0)), 41.5), 41.46875);
}
