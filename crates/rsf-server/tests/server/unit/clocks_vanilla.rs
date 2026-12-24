use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_server::clocks::vanilla;
use rsf_server::combat::hurt::{LastAttacked, seconds_since_attacked};
use rsf_server::determinism::start::{self, StartFrame};
use rsf_server::sim::SimTime;

fn world() -> (World, Entity) {
    let mut w = World::new();
    w.insert_resource(SimTime { now: Duration::from_secs(100), frame: 50, delta: 0.03125, ..Default::default() });
    let e = w.spawn_empty().id();
    (w, e)
}

/// Off lockstep both read `SimTime`.
#[test]
fn time_is_sim_time_off_lockstep() {
    let (mut w, e) = world();
    w.entity_mut(e).insert(LastAttacked(90.0));
    assert_eq!(vanilla::time(&w), 100.0);
    assert_eq!(seconds_since_attacked(&w, e), 10.0);
}

/// Under lockstep both read `Time.time` from the start frame, not `SimTime`'s boot-relative clock.
#[test]
fn time_is_start_time_under_lockstep() {
    let (mut w, e) = world();
    w.insert_resource(StartFrame { frame: 10, dt: 0.03125 });
    w.entity_mut(e).insert(LastAttacked(1.0));
    assert_eq!(start::time(&w), 1.25);
    assert_eq!(vanilla::time(&w), 1.25);
    assert_eq!(seconds_since_attacked(&w, e), 0.25);
}
