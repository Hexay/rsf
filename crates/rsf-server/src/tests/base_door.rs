//! Doors: open/close with the animator's `Busy` window and the leaf colliders, knocking.

use super::base_harness::*;
use super::building::id_of;
use super::privilege::entity;
use crate::base::door::{RPC_CLOSE_DOOR, RPC_KNOCK_DOOR, RPC_OPEN_DOOR};
use crate::base::flags::{BUSY, OPEN};
use crate::entity::colliders::EntityColliders;

const KNOCK: &str = "assets/prefabs/building/door.hinged/effects/door-wood-knock.prefab";

fn has_colliders(b: &Builder, id: u64) -> bool {
    let e = entity(b, id).unwrap();
    b.h.sim.world().get::<EntityColliders>(e).is_some()
}

use super::building_harness::Builder;

#[test]
fn a_door_opens_busy_for_its_clip_then_closes() {
    let (mut b, f) = base(0.0, 0.0, 85);
    let (d, out) = door(&mut b, &f);
    let id = id_of(&d);
    stand(&mut b, 1, out);
    assert!(has_colliders(&b, id), "closed: the leaf blocks");

    let ps = rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    let s = last_of(&ps, id).expect("SendNetworkUpdateImmediate");
    assert_eq!(flags_of(&s) & (OPEN | BUSY), OPEN | BUSY);
    assert!(!has_colliders(&b, id), "open: no leaf colliders");

    // Busy: a close is refused until the 1.25 s open clip ends.
    rpc(&mut b, id, RPC_CLOSE_DOOR, Vec::new());
    assert_eq!(world_flags(&b, id) & OPEN, OPEN);
    let ps = advance(&mut b, 1100);
    assert_eq!(world_flags(&b, id) & BUSY, 0);
    assert_eq!(last_of(&ps, id).map(|s| flags_of(&s) & (OPEN | BUSY)), Some(OPEN));

    let ps = rpc(&mut b, id, RPC_CLOSE_DOOR, Vec::new());
    let s = last_of(&ps, id).unwrap();
    assert_eq!(flags_of(&s) & (OPEN | BUSY), BUSY);
    assert!(!has_colliders(&b, id), "still swinging");
    advance(&mut b, 600);
    assert_eq!(world_flags(&b, id) & (OPEN | BUSY), 0);
    assert!(has_colliders(&b, id), "closed again");
}

#[test]
fn a_knock_plays_its_effect_at_most_twice_a_second() {
    let (mut b, f) = base(0.0, 0.0, 85);
    let (d, out) = door(&mut b, &f);
    let id = id_of(&d);
    stand(&mut b, 1, out);
    let ps = rpc(&mut b, id, RPC_KNOCK_DOOR, Vec::new());
    assert_eq!(effects(&ps, &b), vec![KNOCK.to_string()]);
    let ps = rpc(&mut b, id, RPC_KNOCK_DOOR, Vec::new());
    assert!(effects(&ps, &b).is_empty(), "0.5 s apart");
    advance(&mut b, 400);
    let ps = rpc(&mut b, id, RPC_KNOCK_DOOR, Vec::new());
    assert_eq!(effects(&ps, &b).len(), 1);
}

#[test]
fn a_door_out_of_reach_ignores_the_rpc() {
    let (mut b, f) = base(0.0, 0.0, 85);
    let (d, _) = door(&mut b, &f);
    let id = id_of(&d);
    stand(&mut b, 1, crate::math::Vec3::new(-6.0, super::building::h(-6.0), 0.0));
    rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    assert_eq!(world_flags(&b, id) & OPEN, 0, "MaxDistance(3)");
}
