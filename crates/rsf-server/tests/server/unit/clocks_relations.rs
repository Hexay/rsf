use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_server::clocks::relation_runs;
use rsf_server::clocks::tick::TickData;
use rsf_server::gather::pins::SpawnPins;
use rsf_server::sim::SimTime;

const LATENCY: f64 = 0.001;
const USER: u64 = 76_561_190_000_000_003;

/// accept-more-v6's frame 62260: `Time.time` 45.2197, a `teleportpos` handled in it, then player 3's contact run.
#[test]
fn a_recorded_contact_run_waits_for_its_frames_packets() {
    let (frame, next) = (45.2197_f32, 45.2236_f32);
    let run = TickData { tt: Some(frame.to_bits()), dt: Some(1.004_f32.to_bits()), ..Default::default() };
    let mut pins = SpawnPins::default();
    pins.clocks.relations.insert(USER.to_string(), [run.into()].into());
    pins.clocks.frame_origin = Some(20.0);
    pins.clocks.frame_lag = LATENCY;
    pins.clocks.frame_tts = vec![frame.to_bits(), next.to_bits()];
    let mut world = World::new();
    world.insert_resource(pins);
    world.insert_resource(SimTime { now: Duration::from_secs(100), ..Default::default() });
    world.insert_resource(rsf_server::ServerConfig::new("x.map"));
    world.insert_resource(rsf_server::populate::pinned::Delayed::default());
    rsf_server::populate::pinned::start_clock(&mut world);

    let mut runs_at = |after: f64| {
        world.resource_mut::<SimTime>().now = Duration::from_secs_f64(100.0 + f64::from(frame) - 20.0 + after);
        relation_runs(&mut world).unwrap().len()
    };
    assert_eq!(runs_at(0.0002), 0, "the frame's packets are still to come");
    assert_eq!(runs_at(LATENCY), 1);
}
