//! `Kill` runs `UpdateNetworkGroup` first (BaseEntity.DoServerDestroy → SetParent(null)): an
//! entity moved out of a viewer's cells (a sunk junk pile) reaches it with one EntityDestroy.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::ParentInfo;

use super::gather::player;
use super::harness::*;
use crate::base::slots::Child;
use crate::entity::{NetId, NetIndex, Transform, kill::kill, saved::Restored};
use crate::math::Vec3;
use crate::testing::synthetic::BARREL;

fn destroys(out: &[crate::net::NetCommand], id: u64) -> usize {
    packets(out, 1).iter().filter(|p| matches!(p, Packet::EntityDestroy(d) if d.id == id)).count()
}

#[test]
fn a_kill_in_sight_sends_the_pair() {
    let mut p = player();
    let barrel = p.spawn(BARREL, Vec3::new(2.0, 0.0, 0.0));
    p.h.advance(Duration::from_secs(1));
    let w = p.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(barrel)];
    kill(w, e);
    let out = p.h.advance(Duration::from_millis(5));
    assert_eq!(destroys(&out, barrel), 2);
}

/// Destroys the viewer (at the map's centre) gets for a child in sight whose local pose, under the
/// parent 400 m off that `attach` gives it, would be out of sight as a world pose.
fn child_destroys(attach: impl FnOnce(&mut World, Entity, NetId)) -> usize {
    let mut p = player();
    let parent = NetId(p.spawn(BARREL, Vec3::new(400.0, 0.0, 0.0)));
    let child = p.spawn(BARREL, Vec3::new(2.0, 1.0, 0.0));
    p.h.advance(Duration::from_secs(1));
    let w = p.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(child)];
    w.get_mut::<Transform>(e).unwrap().position = Vec3::new(-398.0, 1.0, 0.0);
    attach(w, e, parent);
    kill(w, e);
    destroys(&p.h.advance(Duration::from_millis(5)), child)
}

#[test]
fn a_killed_slot_child_keeps_its_parents_cell() {
    let n = child_destroys(|w, e, parent| {
        w.entity_mut(e).insert(Child { parent, bone: 0 });
    });
    assert_eq!(n, 2);
}

#[test]
fn a_killed_restored_child_keeps_its_parents_cell() {
    let n = child_destroys(|w, e, parent| {
        let mut r = w.get::<Restored>(e).unwrap().clone();
        r.0.parent = Some(Box::new(ParentInfo { uid: NetworkableId(parent.0), bone: 0 }));
        w.entity_mut(e).insert(r);
    });
    assert_eq!(n, 2);
}

#[test]
fn a_kill_after_moving_out_of_sight_sends_one_destroy_and_no_group_change() {
    let mut p = player();
    let barrel = p.spawn(BARREL, Vec3::new(2.0, 0.0, 0.0));
    p.h.advance(Duration::from_secs(1));
    let w = p.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(barrel)];
    w.get_mut::<Transform>(e).unwrap().position.x += 600.0;
    kill(w, e);
    let out = p.h.advance(Duration::from_millis(5));
    assert_eq!(destroys(&out, barrel), 1);
    let moved = packets(&out, 1).iter().any(|p| matches!(p, Packet::GroupChange(g) if g.id == barrel));
    assert!(!moved, "the new cell's subscribers get the GroupChange, not this viewer");
}
