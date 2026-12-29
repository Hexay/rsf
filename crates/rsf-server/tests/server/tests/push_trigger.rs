//! `TriggerPlayerForce` without a recording: a hull's `PlayerPush` on the finished boat of `boat_aboard`.

use std::time::Duration;

use super::boat_aboard::{Aboard, finished, make_admin, swimming};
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

/// Under the hull and on the boat, which heels 10 degrees.
fn aboard() -> (Aboard, u64) {
    let mut a = finished();
    let w = a.b.h.sim.world_mut();
    w.get_mut::<crate::entity::Transform>(a.boat).unwrap().rotation.z = 10.0;
    crate::entity::colliders::move_colliders(w, a.boat);
    put(&mut a, 0.0, -2.0);
    let w = a.b.h.sim.world_mut();
    crate::parent::set_parent(w, a.player, Some(a.boat));
    let boat = w.get::<crate::entity::Networkable>(a.boat).unwrap().id.0;
    (a, boat)
}

/// `ApplyInheritedVelocity` of a parented player: the parent's space and its id (accept-boats-v5 at 58.6 s).
#[test]
fn a_player_on_the_boat_is_pushed_in_the_boats_space() {
    let (mut a, boat) = aboard();
    let got = pushes(&mut a, 3);
    assert!(!got.is_empty());
    for (v, parent) in got {
        assert_eq!(parent, boat);
        assert!(v[0].abs() < 1e-4 && (v[1] + 10.0).abs() < 1e-4 && v[2].abs() < 1e-4, "{v:?}");
    }
}

/// `InvokeHandlerFixedTime.LateUpdate`: the step that lets the player go has cancelled its push.
#[test]
fn the_step_of_the_leave_does_not_push() {
    let mut a = finished();
    put(&mut a, 0.0, -2.0);
    assert!(!pushes(&mut a, 3).is_empty());
    let w = a.b.h.sim.world_mut();
    w.get_mut::<crate::entity::Transform>(a.player).unwrap().position.x += 30.0;
    crate::entity::colliders::move_colliders(w, a.player);
    assert_eq!(pushes(&mut a, 3).iter().map(|p| p.0).collect::<Vec<_>>(), [[0.0; 3]]);
}

/// `ForceUpdateTriggers` leaves in the order of `triggers`: in the push trigger before the parenting one, the zero still
/// names the boat (accept-boats-v3 at 98.55 s), after it or with it none (v5 at 65.19 s).
#[test]
fn a_teleports_zero_names_the_boat_if_the_push_trigger_was_entered_first() {
    let leaves = |later: f32| {
        let (mut a, _) = swimming(0.0);
        assert!(!pushes(&mut a, 3).is_empty(), "in both");
        let w = a.b.h.sim.world_mut();
        let boat = w.get::<crate::entity::Networkable>(a.boat).unwrap().id.0;
        w.get_mut::<Player>(a.player).unwrap().parent_triggers.inside.iter_mut().for_each(|c| c.entered += later);
        put(&mut a, 30.0, 0.0);
        let got: Vec<_> = pushes(&mut a, 2).iter().map(|p| p.1).collect();
        (got, boat)
    };
    let (got, boat) = leaves(0.1);
    assert_eq!(got, [boat]);
    assert_eq!(leaves(0.0).0, [0]);
}

/// `+rsf.pushshadow 1`: beside a recording the triggers only log.
#[test]
fn a_replay_with_the_shadow_on_sends_nothing_of_ours() {
    let mut a = finished();
    let w = a.b.h.sim.world_mut();
    w.resource_mut::<crate::config::ServerConfig>().push_shadow = true;
    w.insert_resource(crate::gather::pins::SpawnPins::default());
    w.insert_resource(crate::populate::pinned::Delayed::default());
    crate::populate::pinned::start_clock(w);
    put(&mut a, 0.0, -2.0);
    assert_eq!(pushes(&mut a, 6), []);
    put(&mut a, 30.0, 0.0);
    assert_eq!(pushes(&mut a, 2), []);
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
