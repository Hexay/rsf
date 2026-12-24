//! Tick ingestion, waking, position broadcast at the network rate, and group moves.

use std::time::Duration;

use rsf_net::{Packet, TickStream};

use super::harness::*;
use crate::entity::Transform;
use crate::entity::groups::SubscriberIndex;
use crate::entity::player::{Player, flags};
use crate::math::Vec3;
use crate::net::ConnId;

pub(super) fn position_of(h: &Harness, conn: u64) -> Vec3 {
    let w = h.sim.world();
    let e = w.resource::<SubscriberIndex>().0[&ConnId(conn)];
    w.get::<Transform>(e).unwrap().position
}

fn sleeping(h: &Harness, conn: u64) -> bool {
    let w = h.sim.world();
    let e = w.resource::<SubscriberIndex>().0[&ConnId(conn)];
    w.get::<Player>(e).unwrap().has(flags::SLEEPING)
}

pub(super) fn positions(ps: &[Packet], id: u64) -> Vec<Vec3> {
    ps.iter()
        .filter_map(|p| match p {
            Packet::EntityPosition(e) if e.id == id => Some(Vec3::from_proto(&e.position)),
            _ => None,
        })
        .collect()
}

/// A and B joined at the same spawn, entered and woke; returns A's spawn and tick stream.
pub(super) fn two_players(h: &mut Harness) -> (Vec3, TickStream) {
    h.join(1, 11);
    h.join(2, 22);
    h.advance(NET);
    let spawn = position_of(h, 1);
    let (a, _) = h.wake(1, spawn);
    h.wake(2, spawn);
    h.advance(NET);
    (spawn, a)
}

#[test]
fn a_sleeper_ignores_movement_until_jump_wakes_it() {
    let mut h = Harness::new();
    h.join(1, 11);
    h.join(2, 22);
    h.advance(NET);
    let spawn = position_of(&h, 1);
    let mut s = TickStream::default();
    let to = Vec3::new(spawn.x + 1.0, spawn.y, spawn.z);
    h.send(1, tick(&mut s, to, Vec3::ZERO));
    assert_eq!(position_of(&h, 1), spawn, "sleeping: position ignored");
    let out = h.send(1, tick_with(&mut s, to, Vec3::ZERO, 0x20));
    assert!(!sleeping(&h, 1), "a just-pressed JUMP ends sleeping");
    let to_b = packets(&out, 2);
    assert!(
        to_b.iter().any(|p| matches!(p, Packet::Entities(e)
            if e.entity.base_player.as_ref().is_some_and(|b| b.userid == 11 && b.player_flags & flags::SLEEPING == 0))),
        "SendNetworkUpdateImmediate reaches B at once"
    );
    assert_eq!(position_of(&h, 1), spawn, "the waking tick does not move");
}

#[test]
fn tick_moves_the_player_and_its_position_goes_out_that_frame() {
    let mut h = Harness::new();
    let (spawn, mut a) = two_players(&mut h);
    let to = Vec3::new(spawn.x + 1.0, spawn.y, spawn.z);
    let out = h.send(1, tick(&mut a, to, Vec3::new(0.0, 90.0, 0.0)));
    assert_eq!(position_of(&h, 1), to);
    assert_eq!(positions(&packets(&out, 2), A_ID), vec![to]);
    assert_eq!(
        positions(&packets(&out, 1), A_ID),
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
        positions(&packets(&h.advance(NET), 2), A_ID).is_empty(),
        "only when moved"
    );
}

#[test]
fn tick_aim_goes_out_raw_and_snapshots_carry_its_euler_angles() {
    let mut h = Harness::new();
    let (spawn, mut a) = two_players(&mut h);
    let to = Vec3::new(spawn.x + 1.0, spawn.y, spawn.z);
    let aim = Vec3::new(-10.0, -30.0, 0.0);
    let out = h.send(1, tick(&mut a, to, aim));
    let rot = packets(&out, 2).into_iter().find_map(|p| match p {
        Packet::EntityPosition(e) => Some(Vec3::from_proto(&e.rotation)),
        _ => None,
    });
    assert_eq!(rot, Some(aim), "NetworkPositionTick sends viewAngles unwrapped");
    let w = h.sim.world();
    let e = w.resource::<SubscriberIndex>().0[&ConnId(1)];
    let p = w.get::<Player>(e).unwrap();
    assert_eq!(p.transform_yaw, 0.0, "transform.rotation is reset to identity");
    let net = p.network_rotation();
    assert!((net.x - 350.0).abs() < 1e-3 && (net.y - 330.0).abs() < 1e-3, "{net:?}");
}

#[test]
fn a_tick_without_position_keeps_the_player_in_place() {
    let mut h = Harness::new();
    let (spawn, mut a) = two_players(&mut h);
    h.send(1, tick(&mut a, spawn, Vec3::ZERO));
    // Same position again: the delta omits it.
    h.send(1, tick(&mut a, spawn, Vec3::new(0.0, 10.0, 0.0)));
    assert_eq!(position_of(&h, 1), spawn);
}

#[test]
fn standing_still_zeroes_the_estimated_velocity() {
    let mut h = Harness::new();
    let (spawn, mut a) = two_players(&mut h);
    let velocity = |h: &Harness| {
        let w = h.sim.world();
        crate::entity::estimated::get(w, w.resource::<SubscriberIndex>().0[&ConnId(1)]).velocity
    };
    let to = Vec3::new(spawn.x + 0.1, spawn.y, spawn.z);
    h.now += Duration::from_millis(31);
    h.send(1, tick(&mut a, to, Vec3::ZERO));
    assert!(velocity(&h).x > 0.0, "{:?}", velocity(&h));
    // The 2026-10-27 M5 C4 throws: a still player's unmoved ticks finalize too.
    h.now += Duration::from_millis(31);
    h.send(1, tick(&mut a, to, Vec3::new(0.0, 10.0, 0.0)));
    assert_eq!(velocity(&h), rsf_physics::Vec3::ZERO);
}

#[test]
fn every_moving_tick_is_broadcast_not_the_player_tickrate() {
    let mut h = Harness::new();
    let (spawn, mut a) = two_players(&mut h);
    let mut sent = 0;
    for i in 1..=100 {
        h.now += Duration::from_millis(10);
        let to = Vec3::new(spawn.x + 0.01 * i as f32, spawn.y, spawn.z);
        let out = h.send(1, tick(&mut a, to, Vec3::ZERO));
        sent += positions(&packets(&out, 2), A_ID).len();
    }
    assert_eq!(
        sent, 100,
        "one per frame with a moving tick (FinalizeTickParallel)"
    );
}

#[test]
fn moving_far_switches_group_after_the_delay() {
    let mut h = Harness::new();
    let (spawn, mut a) = two_players(&mut h);
    let x = spawn.x + 300.0;
    let ground = h
        .sim
        .world()
        .resource::<crate::world::WorldInfo>()
        .height
        .height(x, spawn.z);
    let far = Vec3::new(x, ground + 0.5, spawn.z);
    // A 300 m tick is AntiHack's: beyond `tick_max_distance`, rejected and forced back.
    let out = h.send(1, tick(&mut a, far, Vec3::ZERO));
    assert_eq!(position_of(&h, 1), spawn);
    let forced = packets(&out, 1).into_iter().any(|p| {
        matches!(p, Packet::RpcMessage(r)
            if r.name_id == crate::entity::antihack::FORCE_POSITION_TO_PARENT_OFFSET)
    });
    assert!(forced, "ForcePositionToParentOffset");
    // A server teleport moves it (BasePlayer.Teleport); the group follows 5 s later.
    {
        let w = h.sim.world_mut();
        let e = w.resource::<SubscriberIndex>().0[&ConnId(1)];
        crate::entity::antihack::teleport(w, e, far);
    }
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
            .any(|p| matches!(p, Packet::EntityDestroy(d) if d.id == A_ID)),
        "B lost sight of A: {}",
        names(&to_b).join(",")
    );
    let to_a = names(&packets(&after, 1));
    assert!(to_a.iter().any(|n| n == "GroupLeave") && to_a.iter().any(|n| n == "GroupDestroy"));
    // A drops B with the groups it leaves; vanilla sends no EntityDestroy for that.
    assert!(to_a.iter().any(|n| n == "GroupEnter"));
}
