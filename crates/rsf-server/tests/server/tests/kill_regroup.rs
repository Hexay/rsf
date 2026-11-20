//! `Kill` runs `UpdateNetworkGroup` first (BaseEntity.DoServerDestroy → SetParent(null)): an
//! entity moved out of a viewer's cells (a sunk junk pile) reaches it with one EntityDestroy.

use std::time::Duration;

use rsf_net::Packet;

use super::gather::player;
use super::harness::*;
use crate::entity::{NetId, NetIndex, Transform, kill::kill};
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
