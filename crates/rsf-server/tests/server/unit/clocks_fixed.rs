use std::time::Duration;

use bevy_ecs::prelude::*;
use bevy_ecs::system::RunSystemOnce;
use rsf_server::clocks::fixed::{begin_frame, each_step, first_step_after_commands, frame_before_step, grid_below, order_steps, steps_first};
use rsf_server::clocks::pins::Tick;
use rsf_server::gather::pins::SpawnPins;
use rsf_server::populate::pinned::{start_clock, Delayed};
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

/// accept-boats-v6b: the frame at 85.00935 was long, so the step at 85.03125 still met that frame's waves.
#[test]
fn a_step_after_a_long_frame_follows_the_recordings_last_frame() {
    let mut w = replay(Some(41.34375), Some(41.0));
    w.resource_mut::<SpawnPins>().clocks.frame_tts = [84.96, 84.97, 85.00544, 85.00935, 85.0626, 85.07].map(f32::to_bits).to_vec();
    let mut before = |now: f64| {
        w.insert_resource(SimTime { now: Duration::from_secs_f64(now), ..Default::default() });
        begin_frame(&mut w);
        frame_before_step(&w)
    };
    assert_eq!(before(85.0), Some(84.96), "the step at 84.96875");
    assert_eq!(before(85.0315), Some(85.00935));
    let mut live = World::new();
    live.insert_resource(SimTime { now: Duration::from_secs_f64(85.04), ..Default::default() });
    begin_frame(&mut live);
    assert_eq!(frame_before_step(&live), None);
}

/// accept-boats-v6b: the skew of the frame that finished the boat was read 43 ms into it.
#[test]
fn a_long_frame_began_at_the_skew_of_the_frames_after_it() {
    let mut w = replay(None, Some(41.0));
    w.resource_mut::<SpawnPins>().clocks.rt_steps = [(80.0, 39.5), (85.00931, 39.75), (85.07198, 39.625), (90.0, 39.6875)].map(|(t, s): (f32, f32)| (t.to_bits(), s)).to_vec();
    assert_eq!(rsf_server::sim::real_time(&w, 85.00935), 85.00935 + 39.75);
    assert_eq!(rsf_server::sim::frame_start_real_time(&w, 85.00935), 85.00935 + 39.625);
    assert_eq!(rsf_server::sim::frame_start_real_time(&w, 84.0), 84.0 + 39.5);
    assert_eq!(rsf_server::sim::frame_start_real_time(&w, 91.0), 91.0 + 39.6875);
}

#[test]
fn a_commands_first_step_lies_past_its_frame() {
    let at = |now: f64| {
        let mut w = World::new();
        w.insert_resource(SimTime { now: Duration::from_secs_f64(now), ..Default::default() });
        first_step_after_commands(&w)
    };
    assert_eq!(at(84.0646), 84.125, "the step at 84.0625 ran before the frame's commands");
    assert_eq!(at(84.0625), 84.125);
    assert_eq!(at(84.06), 84.0625);
}

/// accept-more-v4: the frame at 110.6277 ran its step at 110.625, then the command that let a car go.
#[test]
fn a_recorded_frames_step_runs_before_its_messages() {
    let first = |frames: &[f32]| {
        let mut w = replay(Some(41.34375), Some(41.0));
        w.resource_mut::<SpawnPins>().clocks.frame_tts = frames.iter().map(|t| t.to_bits()).collect();
        w.insert_resource(Delayed::default());
        w.insert_resource(SimTime { now: Duration::from_secs_f64(41.0), ..Default::default() });
        start_clock(&mut w);
        w.insert_resource(SimTime { now: Duration::from_secs_f64(41.40), ..Default::default() });
        begin_frame(&mut w);
        w.insert_resource(SimTime { now: Duration::from_secs_f64(41.41), ..Default::default() });
        order_steps(&mut w);
        w.run_system_once(steps_first).unwrap()
    };
    assert!(first(&[41.39, 41.408, 41.42]), "the frame at 41.408 had reached the step at 41.40625");
    assert!(!first(&[41.39, 41.405, 41.42]), "the messages came in the frame before the step's");
    assert!(!first(&[]), "no recorded frames");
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
