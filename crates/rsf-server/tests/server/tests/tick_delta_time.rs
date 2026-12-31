//! `PlayerStates.TickDeltaTime` as a tick reads it in a replay: the frame that read the tick is not in it yet.

use std::time::Duration;

use bevy_ecs::prelude::*;
use serde_json::json;

use super::harness::*;
use crate::clocks::frames::VanillaFrames;
use crate::entity::Transform;
use crate::entity::antihack::AntiHack;
use crate::entity::groups::SubscriberIndex;
use crate::net::ConnId;

const FRAME: Duration = Duration::from_millis(100);

fn pause(h: &Harness, e: Entity) -> f32 {
    h.sim.world().get::<AntiHack>(e).unwrap().state.player.tick_distance_pausetime
}

#[test]
fn a_tick_loses_the_running_frame_when_an_earlier_packet_of_it_was_handled_first() {
    let mut h = Harness::new();
    h.join(1, 7);
    h.advance(NET);
    let e = h.sim.world().resource::<SubscriberIndex>().0[&ConnId(1)];
    let pos = h.sim.world().get::<Transform>(e).unwrap().position;
    let (mut s, _) = h.wake(1, pos);

    let w = h.sim.world_mut();
    let now = w.resource::<crate::sim::SimTime>().seconds();
    let (tt, dt) = (now.to_bits(), 0.1f32.to_bits());
    let ticks = json!({"clock_ticks": {
        "frames": [dt, dt, dt, dt, dt, dt, dt, dt], "frame_runs": [[0, tt]], "save_rt": {"1": [{"tt": tt, "fi": 0}]},
    }});
    w.insert_resource(super::pins::load(&ticks.to_string()));
    w.insert_resource(crate::persist::clocks::LoadedAt { time: now, ..Default::default() });
    w.remove_resource::<VanillaFrames>();

    h.advance(FRAME + Duration::from_millis(1));
    h.send(1, tick(&mut s, pos, crate::math::Vec3::ZERO));
    h.sim.world_mut().get_mut::<AntiHack>(e).unwrap().state.player.tick_distance_pausetime = 5.0;

    // the step stands for another player's packet, read in the same vanilla frame
    h.advance(FRAME);
    h.send(1, tick(&mut s, pos, crate::math::Vec3::ZERO));
    assert_eq!(pause(&h, e), 5.0, "no whole frame since the last tick's");

    h.advance(FRAME);
    h.advance(FRAME);
    h.send(1, tick(&mut s, pos, crate::math::Vec3::ZERO));
    assert_eq!(pause(&h, e), 5.0 - 0.1, "the first of two frames");
}
