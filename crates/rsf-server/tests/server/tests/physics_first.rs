//! The physics step's place in a frame: FixedUpdate, the step and its callbacks, Update (messages, player
//! positions), then `InvokeHandler.LateUpdate` (`NetworkPositionTick`).

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::Packet;

use super::gather::{Player, player};
use super::harness::*;
use super::item_physics::{SCRAP, drop_cmd};
use crate::determinism::start::{StartFrame, frame_time};
use crate::entity::world_item::{WorldItem, drop};
use crate::entity::{NetId, NetIndex, Networkable, PositionDirty, Transform};
use crate::gather::give::create;
use crate::item_physics::{FIXED_DT, PhysicsClock};
use crate::math::Vec3;
use crate::sim::SimTime;

const DT: f64 = 0.03125;
/// `SignalFromServerEx`.
const SIGNAL: u32 = 2_406_343_387;

fn lockstep() -> Player {
    let mut p = player();
    let w = p.h.sim.world_mut();
    let frame = w.resource::<SimTime>().frame;
    w.insert_resource(StartFrame { frame, dt: DT });
    w.insert_resource(PhysicsClock::default());
    p
}

fn drop_above(p: &mut Player, height: f32) -> (Entity, u64) {
    let at = Vec3::new(p.pos.x + 1.0, p.pos.y + height, p.pos.z);
    let w = p.h.sim.world_mut();
    let item = create(w, SCRAP, 3).unwrap();
    let e = drop(w, item, at).unwrap();
    (e, w.get::<Networkable>(e).unwrap().id.0)
}

/// Every frame the player has moved; the packets of each until `done`.
fn frames(p: &mut Player, mut done: impl FnMut(&[Packet]) -> bool) -> Vec<Packet> {
    for _ in 0..200 {
        let w = p.h.sim.world_mut();
        let me = w.resource::<NetIndex>().0[&NetId(A_ID)];
        w.entity_mut(me).insert(PositionDirty);
        let out = p.h.advance(Duration::from_secs_f64(DT));
        let sent = packets(&out, 1);
        if done(&sent) {
            return sent;
        }
    }
    panic!("not within 200 frames");
}

fn position_of(sent: &[Packet], id: u64) -> Option<usize> {
    sent.iter().position(|p| matches!(p, Packet::EntityPosition(m) if m.id == id))
}

fn signal_of(sent: &[Packet], id: u64) -> Option<usize> {
    sent.iter().position(|p| matches!(p, Packet::RpcMessage(m) if m.entity == id && m.name_id == SIGNAL))
}

/// det-gather-backpack f824.
#[test]
fn a_landing_signals_before_the_frames_player_positions() {
    let mut p = lockstep();
    let (_, item) = drop_above(&mut p, 1.5);
    let sent = frames(&mut p, |s| signal_of(s, item).is_some());
    let player = position_of(&sent, A_ID).expect("the player's position");
    assert!(signal_of(&sent, item).unwrap() < player, "{:?}", names(&sent));
}

#[test]
fn a_bodys_position_tick_follows_the_player_positions() {
    for mut p in [lockstep(), player()] {
        let (_, item) = drop_above(&mut p, 3.0);
        let sent = frames(&mut p, |s| position_of(s, item).is_some());
        let player = position_of(&sent, A_ID).expect("the player's position");
        assert!(player < position_of(&sent, item).unwrap(), "{:?}", names(&sent));
    }
}

/// A body made by a message is first stepped at the next frame with a fixed step.
#[test]
fn an_item_dropped_in_a_step_frame_waits_for_the_next_step() {
    let mut p = lockstep();
    p.h.advance(Duration::from_secs_f64(DT));
    while f64::from(p.h.sim.world().resource::<PhysicsClock>().0 + FIXED_DT) > f64::from(frame_time(p.h.sim.world())) + DT {
        p.h.advance(Duration::from_secs_f64(DT));
    }
    let clock = p.h.sim.world().resource::<PhysicsClock>().0;
    p.h.now += Duration::from_secs_f64(DT);
    p.h.send(1, drop_cmd(A_ID + 4));
    let w = p.h.sim.world_mut();
    assert_eq!(w.resource::<PhysicsClock>().0, clock + FIXED_DT, "a step frame");
    let e = w.query::<(Entity, &WorldItem)>().iter(w).find(|(_, i)| i.0.uid == A_ID + 4).unwrap().0;
    let y = |p: &Player| p.h.sim.world().get::<Transform>(e).unwrap().position.y;
    let dropped = y(&p);
    p.h.advance(Duration::from_secs_f64(DT));
    assert_eq!(y(&p), dropped);
    p.h.advance(Duration::from_secs_f64(DT));
    let g = 9.81 * FIXED_DT * FIXED_DT;
    let fallen = dropped - y(&p);
    assert!((fallen - g).abs() < 0.01, "one step: fell {fallen}, not {g}");
}
