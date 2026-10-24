//! `AntiHack.ShouldIgnore` in the tick path: an admin flying (the client's noclip sets
//! `modelState.flying`) is not corrected; a player doing the same is.

use std::time::Duration;

use rsf_net::{Packet, TickStream};
use rsf_proto::generated::global::{InputMessage, ModelState, PlayerTick};

use super::harness::*;
use crate::entity::Transform;
use crate::entity::groups::SubscriberIndex;
use crate::entity::player::{Player, flags};
use crate::math::Vec3;
use crate::net::ConnId;

const FLYING: i32 = 0x40;

fn flying_tick(stream: &mut TickStream, pos: Vec3) -> Vec<u8> {
    let t = PlayerTick {
        input_state: Some(Box::new(InputMessage::default())),
        position: pos.proto(),
        model_state: Some(Box::new(ModelState {
            flags: FLYING,
            ..Default::default()
        })),
        eye_pos: pos.proto(),
        delta_ms: 100,
        ..Default::default()
    };
    stream.encode(&t).unwrap()
}

fn player_position(h: &Harness) -> Vec3 {
    let w = h.sim.world();
    let e = w.resource::<SubscriberIndex>().0[&ConnId(1)];
    w.get::<Transform>(e).unwrap().position
}

/// Joins, wakes, flies 0.5 m up, waits out an admin's 2 s grace, then flies 6 m up.
fn fly_up(admin: bool) -> (Vec<Packet>, Vec3, Vec3) {
    let mut h = Harness::new();
    h.join(1, 11);
    h.advance(NET);
    let spawn = player_position(&h);
    let (mut s, _) = h.wake(1, spawn);
    if admin {
        let w = h.sim.world_mut();
        let e = w.resource::<SubscriberIndex>().0[&ConnId(1)];
        w.get_mut::<Player>(e).unwrap().flags |= flags::IS_ADMIN;
    }
    let up = Vec3::new(spawn.x, spawn.y + 0.5, spawn.z);
    h.send(1, flying_tick(&mut s, up));
    h.advance(Duration::from_secs(3));
    let to = Vec3::new(spawn.x, spawn.y + 6.5, spawn.z);
    let mut out = h.send(1, flying_tick(&mut s, to));
    out.extend(h.advance(NET));
    (packets(&out, 1), player_position(&h), to)
}

fn forced(ps: &[Packet]) -> bool {
    ps.iter().any(|p| {
        matches!(p, Packet::RpcMessage(r)
            if r.name_id == crate::entity::antihack::FORCE_POSITION_TO_PARENT_OFFSET)
    })
}

#[test]
fn a_flying_admin_moves_freely() {
    let (ps, at, to) = fly_up(true);
    assert!(!forced(&ps), "an admin's noclip is ignored");
    assert_eq!(at, to);
}

#[test]
fn a_flying_player_is_forced_back() {
    let (ps, at, to) = fly_up(false);
    assert!(forced(&ps), "ForcePositionToParentOffset");
    assert_ne!(at, to);
}
