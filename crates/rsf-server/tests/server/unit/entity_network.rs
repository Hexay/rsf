use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_server::entity::network::*;
use rsf_server::gather::pins::SpawnPins;
use rsf_server::sim::SimTime;

/// A replay at `now` s whose window opened at 100 s, vanilla's `Time.time` 20, with these frames recorded.
fn replay(frames: &[f32], now: f64) -> World {
    let mut pins = SpawnPins::default();
    pins.clocks.frame_origin = Some(20.0);
    pins.clocks.frame_tts = frames.iter().map(|t| t.to_bits()).collect();
    pins.clocks.frames = vec![0.01f32.to_bits(); frames.len()];
    let mut world = World::new();
    world.insert_resource(pins);
    world.insert_resource(rsf_server::ServerConfig::new("x.map"));
    world.insert_resource(SimTime { now: Duration::from_secs(100), ..Default::default() });
    rsf_server::clocks::grid::start(&mut world);
    world.resource_mut::<SimTime>().now = Duration::from_secs_f64(now);
    world
}

fn scheduled(world: &mut World) -> f32 {
    let now = world.resource::<SimTime>().seconds();
    let e = world.spawn_empty().id();
    try_schedule_group_update(&mut world.entity_mut(e), now);
    world.get::<PendingGroupUpdate>(e).and_then(|p| p.at).unwrap()
}

/// accept-fire-v1's player 1: due at 26.4655, inside a 25 ms frame.
#[test]
fn a_replayed_group_update_runs_in_vanillas_first_frame_past_its_due_time() {
    let frames = [21.4569, 21.4655, 21.4738, 26.4566, 26.4812, 26.4896];
    for now in [101.4656, 101.4703] {
        let at = scheduled(&mut replay(&frames, now));
        assert!((at - 106.4812).abs() < 1e-4, "set at {now}: {at}");
    }
}

#[test]
fn a_group_update_past_the_recorded_frames_runs_at_its_due_time() {
    assert_eq!(scheduled(&mut replay(&[21.4569, 21.4655, 21.4738], 101.4703)), 106.4703);
}

#[test]
fn direct_group_update_lets_the_next_move_reschedule() {
    let mut world = World::new();
    let e = world.spawn_empty().id();
    let at = |w: &World| w.get::<PendingGroupUpdate>(e).and_then(|p| p.at);
    try_schedule_group_update(&mut world.entity_mut(e), 1.0);
    try_schedule_group_update(&mut world.entity_mut(e), 2.0);
    assert_eq!(at(&world), Some(6.0));
    group_update_ran(&mut world, e);
    assert_eq!(at(&world), Some(6.0), "the queued invoke stays");
    try_schedule_group_update(&mut world.entity_mut(e), 3.0);
    assert_eq!(at(&world), Some(8.0));
}
