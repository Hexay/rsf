use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_server::gather::pins::SpawnPins;
use rsf_server::populate::pinned::{Delayed, start_clock};
use rsf_server::sim::SimTime;
use rsf_server::sim::heartbeat::Heartbeat;

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn beats_one_period_after_the_start_and_keeps_its_phase_over_a_hitch() {
    let mut h = Heartbeat::new(ms(300));
    assert_eq!(h.due(ms(1299)), None);
    assert_eq!(h.due(ms(1300)), Some(ms(1300)));
    assert_eq!(h.due(ms(2299)), None);
    assert_eq!(h.due(ms(4900)), Some(ms(2300)), "a hitch of 2.6 s: once");
    assert_eq!(h.due(ms(4950)), None);
    assert_eq!(h.next(), ms(5300));
}

fn opened(heartbeat: Option<f64>) -> World {
    let mut w = World::new();
    let mut pins = SpawnPins::default();
    pins.clocks.heartbeat = heartbeat;
    w.insert_resource(pins);
    w.insert_resource(Delayed::default());
    w.insert_resource(SimTime { now: ms(10_000), ..Default::default() });
    w
}

#[test]
fn a_window_takes_the_recordings_phase_when_it_opens() {
    for beat in [0.25, 7.25, -2.75] {
        let mut w = opened(Some(beat));
        let mut h = Heartbeat::new(ms(9_600));
        h.follow_pins(&w);
        assert_eq!(h.next(), ms(10_600), "not before the window opens");
        start_clock(&mut w);
        w.resource_mut::<SimTime>().now = ms(10_100);
        h.follow_pins(&w);
        assert!(h.next().abs_diff(ms(10_250)) < Duration::from_micros(10), "{beat}: {:?}", h.next());
        assert_eq!(h.due(ms(10_249)), None);
        assert!(h.due(ms(10_250) - Duration::from_micros(100)).is_some(), "the frame's start, but for f32 rounding");
        let next = h.next();
        assert!(next.abs_diff(ms(11_250)) < Duration::from_micros(10), "{next:?}");
        h.follow_pins(&w);
        assert_eq!(h.next(), next, "taken once");
    }
}

#[test]
fn without_a_recorded_phase_the_servers_own_stays() {
    let mut w = opened(None);
    start_clock(&mut w);
    let mut h = Heartbeat::new(ms(9_600));
    h.follow_pins(&w);
    assert_eq!(h.next(), ms(10_600));
}
