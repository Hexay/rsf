//! `TriggerPlayerForce` without a recording: a hull's `PlayerPush` on the finished boat of `boat_aboard`.

use std::time::Duration;

use super::boat_aboard::{Aboard, finished, make_admin};
use super::boat_block::SET_INHERITED_VELOCITY;
use super::harness::packets;
use crate::entity::player::{Player, model_flags};

/// The `SetInheritedVelocity`s of `steps` fixed steps: velocity and parent id.
fn pushes(a: &mut Aboard, steps: usize) -> Vec<([f32; 3], u64)> {
    let mut got = Vec::new();
    for _ in 0..steps {
        let out = a.b.h.advance(Duration::from_micros(62_500));
        for p in packets(&out, 1) {
            if let rsf_net::Packet::RpcMessage(r) = p
                && r.name_id == SET_INHERITED_VELOCITY
            {
                let f = |i: usize| f32::from_le_bytes(r.args[i..i + 4].try_into().unwrap());
                got.push(([f(0), f(4), f(8)], u64::from_le_bytes(r.args[12..20].try_into().unwrap())));
            }
        }
    }
    got
}

/// The player `y` above the hull's origin and `x` aside.
fn put(a: &mut Aboard, x: f32, y: f32) {
    let at = crate::entity::bounds::position(a.b.h.sim.world(), a.hull).unwrap();
    crate::entity::antihack::teleport(a.b.h.sim.world_mut(), a.player, crate::math::Vec3::new(at.x + x, at.y + y, at.z));
}

/// Under the hull: 10 m/s down the hull's own axis each fixed step, and one zero on the way out.
#[test]
fn a_player_under_a_hull_is_pushed_down_until_it_leaves() {
    let mut a = finished();
    put(&mut a, 0.0, -2.0);
    let under = pushes(&mut a, 8);
    assert!(under.len() >= 6, "one a step: {under:?}");
    for (v, _) in &under {
        assert!((v[1] + 10.0).abs() < 0.2, "down: {v:?}");
    }
    put(&mut a, 30.0, 0.0);
    let left = pushes(&mut a, 4);
    assert_eq!(left.iter().map(|p| p.0).collect::<Vec<_>>(), [[0.0; 3]], "the leave's zero, nothing after");
}

#[test]
fn a_player_beside_the_boat_is_not_pushed() {
    let mut a = finished();
    put(&mut a, 6.0, -2.0);
    assert_eq!(pushes(&mut a, 6), []);
}

/// `IsInterested`: a flying admin is inside but not pushed; the leave still sends its zero.
#[test]
fn a_flying_admin_is_not_pushed() {
    super::harness::steam_clients();
    let mut a = finished();
    make_admin(&mut a.b);
    let player = a.player;
    let w = a.b.h.sim.world_mut();
    w.get_mut::<Player>(player).unwrap().model_state.flags |= model_flags::FLYING;
    put(&mut a, 0.0, -2.0);
    assert_eq!(pushes(&mut a, 4), []);
    put(&mut a, 30.0, 0.0);
    assert_eq!(pushes(&mut a, 2).len(), 1);
}
