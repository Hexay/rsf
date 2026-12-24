//! Stalled clients (`entity::player_stall`): no tick for over 0.8 s drops the player's RPCs and the positions sent to
//! it; its ticks move nothing until 2.5 s after the stall.

use std::time::Duration;

use rsf_net::{Packet, Payload, RpcMessage, TickStream};

use super::harness::*;
use super::movement::{position_of, positions, two_players};
use crate::entity::groups::SubscriberIndex;
use crate::entity::player::Player;
use crate::entity::player_stall as stall;
use crate::entity::rpc_server::ids;
use crate::math::Vec3;
use crate::net::ConnId;

fn ms(t: u64) -> Duration {
    Duration::from_millis(t)
}

/// Its clients tick only when the test says so.
fn silent() -> Harness {
    Harness { ticking: false, ..Harness::new() }
}

fn a(h: &Harness) -> bevy_ecs::entity::Entity {
    h.sim.world().resource::<SubscriberIndex>().0[&ConnId(1)]
}

/// A sends an RPC now: whether it was answered.
fn answered(h: &mut Harness, name_id: u32) -> bool {
    let rpc = RpcMessage { entity: A_ID, name_id, args: Vec::new() }.encode().unwrap();
    let reply = [crate::entity::rpc::CLIENT_RECEIVE_MARKERS, crate::entity::rpc::ON_RESPAWN_INFORMATION];
    packets(&h.send(1, rpc), 1).iter().any(|p| matches!(p, Packet::RpcMessage(r) if reply.contains(&r.name_id)))
}

/// A steps `dx` along x from where the server has it, `after` its last message.
fn step_x(h: &mut Harness, s: &mut TickStream, after: Duration, dx: f32) -> (Vec3, Vec<Packet>) {
    let at = position_of(h, 1);
    h.now += after;
    let out = h.send(1, tick(s, Vec3::new(at.x + dx, at.y, at.z), Vec3::ZERO));
    (position_of(h, 1), packets(&out, 1))
}

#[test]
fn a_stall_starts_0_8_s_after_the_last_tick_and_drops_every_rpc() {
    let mut h = silent();
    let (spawn, mut s) = two_players(&mut h);
    h.send(1, tick(&mut s, spawn, Vec3::ZERO));
    h.now += ms(750);
    assert!(answered(&mut h, ids::SERVER_REQUEST_MARKERS));
    h.now += ms(100);
    assert!(!answered(&mut h, ids::REQUEST_RESPAWN_INFORMATION));
    let alive = RpcMessage { entity: A_ID, name_id: ids::CLIENT_KEEP_CONNECTION_ALIVE, args: Vec::new() };
    h.send(1, alive.encode().unwrap());
    assert!(!answered(&mut h, ids::REQUEST_RESPAWN_INFORMATION), "its keep-alive was dropped too");
    h.send(1, tick(&mut s, spawn, Vec3::new(0.0, 5.0, 0.0)));
    assert!(answered(&mut h, ids::REQUEST_RESPAWN_INFORMATION), "wasStalled drops none (rpcstallmode 1)");
}

#[test]
fn a_stalled_viewer_gets_no_positions() {
    let mut h = silent();
    let (spawn, mut s) = two_players(&mut h);
    let mut b = TickStream::default();
    let mut b_steps = |h: &mut Harness, x: f32| {
        let out = h.send(2, tick(&mut b, Vec3::new(spawn.x + x, spawn.y, spawn.z), Vec3::ZERO));
        [1, 2].map(|c| positions(&packets(&out, c), B_ID).len())
    };
    h.send(1, tick(&mut s, spawn, Vec3::ZERO));
    h.send(2, tick(&mut TickStream::default(), spawn, Vec3::ZERO));
    h.now += ms(700);
    assert_eq!(b_steps(&mut h, 0.2), [1, 1]);
    h.now += ms(200);
    assert_eq!(b_steps(&mut h, 0.4), [0, 1]);
    h.send(1, tick(&mut s, spawn, Vec3::new(0.0, 5.0, 0.0)));
    assert_eq!(b_steps(&mut h, 0.6), [1, 1]);
}

#[test]
fn ticks_move_nothing_until_2_5_s_after_the_stall() {
    let mut h = silent();
    let (spawn, mut s) = two_players(&mut h);
    h.send(1, tick(&mut s, spawn, Vec3::ZERO));
    let forced = |ps: &[Packet]| {
        ps.iter().any(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == crate::entity::antihack::FORCE_POSITION_TO_PARENT_OFFSET))
    };
    let (at, out) = step_x(&mut h, &mut s, ms(1000), 0.3);
    assert_eq!((at, forced(&out)), (spawn, false), "within 0.5 m: dropped");
    let (at, out) = step_x(&mut h, &mut s, ms(400), 0.7);
    assert_eq!((at, forced(&out)), (spawn, true), "past it: sent back");
    for _ in 0..5 {
        assert_eq!(step_x(&mut h, &mut s, ms(400), 0.3).0, spawn);
    }
    assert_ne!(step_x(&mut h, &mut s, ms(200), 0.3).0, spawn, "2.6 s after it");
}

#[test]
fn stall_protection_counts_down_and_only_grows_when_applied() {
    let mut h = silent();
    let (spawn, mut s) = two_players(&mut h);
    h.send(1, tick(&mut s, spawn, Vec3::ZERO));
    let e = a(&h);
    let left = |h: &Harness| h.sim.world().get::<Player>(e).unwrap().stall_protection_time;
    stall::apply_stall_protection(h.sim.world_mut(), e, 0.25);
    stall::apply_stall_protection(h.sim.world_mut(), e, 0.1);
    assert_eq!(left(&h), 0.25);
    h.now += ms(1000);
    assert!(answered(&mut h, ids::SERVER_REQUEST_MARKERS), "protected");
    stall::apply_stall_protection(h.sim.world_mut(), e, 0.25);
    let mut steps = 0;
    while left(&h) > 0.0 {
        let before = left(&h);
        h.advance(NET);
        let gone = before - left(&h);
        assert!(gone == 0.0 || (gone - 0.1).abs() < 1e-6, "{gone}");
        steps += 1;
        assert!(steps < 20);
    }
    assert!(steps >= 3);
    assert!(!answered(&mut h, ids::REQUEST_RESPAWN_INFORMATION), "stalled once it ran out");
}

#[test]
fn a_sleeper_never_stalls_and_forgets_its_stall() {
    let mut h = silent();
    h.join(1, 11);
    h.advance(NET);
    let at = position_of(&h, 1);
    h.send(1, tick(&mut TickStream::default(), at, Vec3::ZERO));
    h.advance(ms(2000));
    let e = a(&h);
    let w = h.sim.world_mut();
    w.get_mut::<Player>(e).unwrap().last_stall_time = 1.0;
    assert!(!stall::was_stalled(w, e));
    assert_eq!(w.get::<Player>(e).unwrap().last_stall_time, 0.0);
}
