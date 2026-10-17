//! Tick ingestion, position broadcast at the network rate, and group moves.

use std::time::Duration;

use rsf_net::{Packet, TickStream};

use super::harness::*;
use crate::entity::Transform;
use crate::entity::groups::SubscriberIndex;
use crate::math::Vec3;
use crate::net::ConnId;

fn position_of(h: &Harness, conn: u64) -> Vec3 {
    let w = h.sim.world();
    let e = w.resource::<SubscriberIndex>().0[&ConnId(conn)];
    w.get::<Transform>(e).unwrap().position
}

fn positions(ps: &[Packet], id: u64) -> Vec<Vec3> {
    ps.iter()
        .filter_map(|p| match p {
            Packet::EntityPosition(e) if e.id == id => Some(Vec3::from_proto(&e.position)),
            _ => None,
        })
        .collect()
}

/// A and B joined at the same spawn; returns A's spawn position.
fn two_players(h: &mut Harness) -> Vec3 {
    h.join(1, 11);
    h.join(2, 22);
    h.advance(NET);
    position_of(h, 1)
}

#[test]
fn tick_moves_the_player_and_positions_go_out_on_the_network_tick() {
    let mut h = Harness::new();
    let spawn = two_players(&mut h);
    let mut a = TickStream::default();
    let to = Vec3::new(spawn.x + 1.0, spawn.y, spawn.z);
    let out = h.send(1, tick(&mut a, to, Vec3::new(0.0, 90.0, 0.0)));
    assert_eq!(position_of(&h, 1), to);
    assert!(
        positions(&packets(&out, 2), 1025).is_empty(),
        "Inbound does not broadcast"
    );
    let out = h.advance(NET);
    assert_eq!(positions(&packets(&out, 2), 1025), vec![to]);
    assert_eq!(
        positions(&packets(&out, 1), 1025),
        vec![to],
        "vanilla includes the owner"
    );
    let rot = packets(&out, 2).into_iter().find_map(|p| match p {
        Packet::EntityPosition(e) => Some(Vec3::from_proto(&e.rotation)),
        _ => None,
    });
    assert_eq!(
        rot,
        Some(Vec3::new(0.0, 90.0, 0.0)),
        "rotation is the view angles"
    );
    assert!(
        positions(&packets(&h.advance(NET), 2), 1025).is_empty(),
        "only when moved"
    );
}

#[test]
fn a_tick_without_position_keeps_the_player_in_place() {
    let mut h = Harness::new();
    let spawn = two_players(&mut h);
    let mut a = TickStream::default();
    h.send(1, tick(&mut a, spawn, Vec3::ZERO));
    // Same position again: the delta omits it.
    h.send(1, tick(&mut a, spawn, Vec3::new(0.0, 10.0, 0.0)));
    assert_eq!(position_of(&h, 1), spawn);
}

#[test]
fn positions_are_sent_at_the_tickrate() {
    let mut h = Harness::new();
    let spawn = two_players(&mut h);
    let mut a = TickStream::default();
    let mut sent = 0;
    for i in 0..100 {
        h.now += Duration::from_millis(10);
        let to = Vec3::new(spawn.x + 0.01 * i as f32, spawn.y, spawn.z);
        let out = h.send(1, tick(&mut a, to, Vec3::ZERO));
        sent += positions(&packets(&out, 2), 1025).len();
    }
    assert_eq!(sent, 10, "100 ticks over 1 s at server.tickrate 10");
}

#[test]
fn moving_far_switches_group_after_the_delay() {
    let mut h = Harness::new();
    let spawn = two_players(&mut h);
    let mut a = TickStream::default();
    let x = spawn.x + 300.0;
    let ground = h
        .sim
        .world()
        .resource::<crate::world::WorldInfo>()
        .height
        .height(x, spawn.z);
    let far = Vec3::new(x, ground + 0.5, spawn.z);
    h.send(1, tick(&mut a, far, Vec3::ZERO));
    let mut before = Vec::new();
    for _ in 0..45 {
        before.extend(h.advance(NET));
    }
    assert!(
        !packets(&before, 2)
            .iter()
            .any(|p| matches!(p, Packet::EntityDestroy(_))),
        "no group move before 5 s"
    );
    let mut after = Vec::new();
    for _ in 0..10 {
        after.extend(h.advance(NET));
    }
    let to_b = packets(&after, 2);
    assert!(
        to_b.iter()
            .any(|p| matches!(p, Packet::EntityDestroy(d) if d.id == 1025)),
        "B lost sight of A: {}",
        names(&to_b).join(",")
    );
    let to_a = names(&packets(&after, 1));
    assert!(to_a.iter().any(|n| n == "GroupLeave") && to_a.iter().any(|n| n == "GroupDestroy"));
    // A drops B with the groups it leaves; vanilla sends no EntityDestroy for that.
    assert!(to_a.iter().any(|n| n == "GroupEnter"));
}
