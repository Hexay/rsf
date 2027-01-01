//! Server occlusion: pairs within 50 m Manhattan always see each other; farther pairs are
//! traced over the grid every `POLL_RATE` and hidden (`EntityDestroy` of the player's children,
//! then the player) or shown again (snapshot) as the line of sight changes.

use std::time::Duration;

use rsf_net::Packet;

use super::car_lift_car;
use super::harness::*;
use super::metabolism_fixture::give;
use crate::entity::groups::{Subscriber, SubscriberIndex};
use crate::entity::networkable_port::NetChildren;
use crate::entity::{NetId, NetIndex, NetworkDirty, Networkable, PositionDirty, Transform};
use crate::math::Vec3;
use crate::net::ConnId;
use crate::occlusion::grid::Grid;
use crate::occlusion::{Occlusion, OcclusionState};

/// Steam-range ids: vanilla never occludes bots (`userID < 10000000`).
const UA: u64 = 76_561_198_000_000_001;
const UB: u64 = 76_561_198_000_000_002;

fn entity(h: &Harness, conn: u64) -> bevy_ecs::entity::Entity {
    h.sim.world().resource::<SubscriberIndex>().0[&ConnId(conn)]
}

fn place(h: &mut Harness, conn: u64, at: Vec3) {
    let e = entity(h, conn);
    let w = h.sim.world_mut();
    w.get_mut::<Transform>(e).unwrap().position = at;
    w.entity_mut(e).insert(PositionDirty);
}

/// A wall of blocked cells across x = 265 (world x 30), all heights, z cells 150..350.
fn wall() -> Grid {
    let mut g = Grid::empty(SIZE);
    for y in 0..100 {
        for z in 150..350 {
            g.set_blocked([265, y, z]);
        }
    }
    g
}

fn destroyed(ps: &[Packet]) -> Vec<u64> {
    ps.iter()
        .filter_map(|p| match p {
            Packet::EntityDestroy(d) => Some(d.id),
            _ => None,
        })
        .collect()
}

fn snapshots(ps: &[Packet]) -> Vec<u64> {
    names(ps)
        .iter()
        .filter_map(|n| n.strip_prefix("Entities:")?.parse().ok())
        .collect()
}

/// A at x 0 and B at x 60 (30 cells apart), both joined and seen by each other.
fn apart() -> Harness {
    settled_apart(Harness::new())
}

fn settled_apart(mut h: Harness) -> Harness {
    h.join(1, UA);
    h.join(2, UB);
    h.advance(NET);
    place(&mut h, 1, Vec3::new(0.0, 10.0, 0.0));
    place(&mut h, 2, Vec3::new(60.0, 10.0, 0.0));
    h.advance(NET);
    let seen = h.sim.world().get::<OcclusionState>(entity(&h, 2)).unwrap();
    assert!(seen.last_seen.contains_key(&A_ID), "B has seen A");
    h
}

#[test]
fn a_blocked_pair_is_destroyed_after_the_poll_rate_and_resent_when_clear() {
    let mut h = apart();
    h.sim.world_mut().resource_mut::<Occlusion>().set_grid(wall());
    let mut out = Vec::new();
    for _ in 0..25 {
        out.extend(h.advance(NET));
    }
    let to_b = packets(&out, 2);
    let gone = destroyed(&to_b);
    assert_eq!(gone.last(), Some(&A_ID), "A's children first, then A: {gone:?}");
    assert!(gone.len() >= 3, "rock and torch held entities too: {gone:?}");
    assert!(!destroyed(&packets(&out, 1)).contains(&A_ID));

    // Hidden: A's movement no longer reaches B.
    place(&mut h, 1, Vec3::new(1.0, 10.0, 0.0));
    let out = h.advance(Duration::from_millis(5));
    assert!(packets(&out, 2).iter().all(|p| !matches!(p, Packet::EntityPosition(e) if e.id == A_ID)));
    assert!(packets(&out, 1).iter().any(|p| matches!(p, Packet::EntityPosition(e) if e.id == A_ID)));

    h.sim.world_mut().resource_mut::<Occlusion>().set_grid(Grid::empty(SIZE));
    let out = h.advance(NET);
    assert_eq!(snapshots(&packets(&out, 2)).first(), Some(&A_ID), "A is sent again");
}

/// [`apart`], A with two children it doesn't hold: a phone's mobile inventory, then a box made before it with a generator
/// on it. Their ids in `children` order.
fn with_unheld_children() -> (Harness, [u64; 3]) {
    let mut h = settled_apart(Harness::with_content(|_| {}, car_lift_car::content()));
    let (a, at) = (entity(&h, 1), Vec3::new(0.0, 10.0, 0.0));
    let w = h.sim.world_mut();
    let bx = car_lift_car::spawn(w, car_lift_car::BOX, at, None);
    let on_box = car_lift_car::spawn(w, car_lift_car::GEN, at, Some(bx));
    give(&mut h, 1, car_lift_car::PHONE, 1);
    let w = h.sim.world_mut();
    let phone = *w.get::<NetChildren>(a).unwrap().0.last().unwrap();
    crate::children::parenting::set_parent(w, bx, Some(a), 0, true, false);
    let ids = [phone, bx, on_box].map(|e| car_lift_car::id(w, e));
    assert!(ids[1] < ids[0], "children order isn't id order: {ids:?}");
    h.advance(NET);
    (h, ids)
}

fn hide_a(h: &mut Harness) -> Vec<Packet> {
    h.sim.world_mut().resource_mut::<Occlusion>().set_grid(wall());
    let out: Vec<_> = (0..25).flat_map(|_| h.advance(NET)).collect();
    packets(&out, 2)
}

/// `BaseEntity.DestroyOnClient` goes through all `children`, each one's own first.
#[test]
fn a_hidden_players_unheld_children_are_destroyed_in_children_order() {
    let (mut h, [phone, bx, on_box]) = with_unheld_children();
    let gone = destroyed(&hide_a(&mut h));
    assert!(gone.ends_with(&[phone, on_box, bx, A_ID]), "{gone:?}");
}

/// `BasePlayer.NeedsSerializationWithChildren`: the player, then all `children`, each ahead of its own.
#[test]
fn a_shown_players_unheld_children_are_sent_in_children_order() {
    let (mut h, [phone, bx, on_box]) = with_unheld_children();
    hide_a(&mut h);
    h.sim.world_mut().resource_mut::<Occlusion>().set_grid(Grid::empty(SIZE));
    let out = h.advance(NET);
    let sent = snapshots(&packets(&out, 2));
    assert!(sent.starts_with(&[A_ID, phone, bx, on_box]), "{sent:?}");
}

/// `BaseEntity.ShouldNetworkTo` asks the parent, up to the player: an update of what a hidden player carries stays from the viewer.
#[test]
fn updates_of_a_hidden_players_unheld_children_do_not_reach_the_viewer() {
    let (mut h, [phone, bx, on_box]) = with_unheld_children();
    let w = h.sim.world_mut();
    let free = car_lift_car::spawn(w, car_lift_car::BOX, Vec3::new(1.0, 10.0, 0.0), None);
    let ids = [phone, bx, on_box, car_lift_car::id(w, free)];
    let updated = |h: &mut Harness| {
        let w = h.sim.world_mut();
        for id in ids {
            let e = w.resource::<NetIndex>().0[&NetId(id)];
            w.entity_mut(e).insert(NetworkDirty);
        }
        let out: Vec<_> = (0..4).flat_map(|_| h.advance(NET)).collect();
        ids.map(|id| snapshots(&packets(&out, 2)).contains(&id))
    };
    assert_eq!(updated(&mut h), [true; 4]);
    hide_a(&mut h);
    assert_eq!(updated(&mut h), [false, false, false, true], "phone, box, generator on it, a box on its own");
}

/// metab-lifestory-s3 460425: what a player saw before a rejoin still counts as seen, though out of its groups on the join. Behind a
/// wall that shows as the EntityDestroy only a seen player gets.
#[test]
fn a_rejoin_keeps_who_was_seen() {
    // UpdateNetworkGroup is a slow invoke
    let settle = |h: &mut Harness| (0..100).flat_map(|_| h.advance(NET)).collect::<Vec<_>>();
    let gone = |out: &[_]| destroyed(&packets(out, 3)).iter().filter(|&&id| id == A_ID).count();
    let mut h = apart();
    h.disconnect(2);
    h.sim.world_mut().resource_mut::<Occlusion>().set_grid(wall());
    place(&mut h, 1, Vec3::new(-450.0, 10.0, -450.0));
    settle(&mut h);
    let mut out = h.join(3, UB);
    out.extend(settle(&mut h));
    let w = h.sim.world();
    let far = w.get::<Networkable>(entity(&h, 1)).unwrap().group.unwrap();
    assert!(!w.get::<Subscriber>(entity(&h, 3)).unwrap().subscribed.contains(&far), "A stands outside B's groups");
    assert_eq!(gone(&out), 0, "not looked at outside B's groups");
    place(&mut h, 1, Vec3::new(0.0, 10.0, 0.0));
    let out = settle(&mut h);
    assert_eq!(gone(&out), 1);
}

#[test]
fn close_pairs_skip_the_trace() {
    let mut h = apart();
    place(&mut h, 2, Vec3::new(40.0, 10.0, 0.0));
    h.advance(NET);
    h.sim.world_mut().resource_mut::<Occlusion>().set_grid(wall());
    let mut out = Vec::new();
    for _ in 0..25 {
        out.extend(h.advance(NET));
    }
    assert!(!destroyed(&packets(&out, 2)).contains(&A_ID), "20 cells apart: never traced");
}

#[test]
fn disabled_occlusion_never_hides() {
    let mut h = Harness::with(|c| c.occlusion.enabled = false);
    h.join(1, UA);
    h.join(2, UB);
    place(&mut h, 1, Vec3::new(0.0, 10.0, 0.0));
    place(&mut h, 2, Vec3::new(60.0, 10.0, 0.0));
    h.sim.world_mut().resource_mut::<Occlusion>().set_grid(wall());
    let mut out = Vec::new();
    for _ in 0..25 {
        out.extend(h.advance(NET));
    }
    assert!(!destroyed(&packets(&out, 2)).contains(&A_ID));
}

#[test]
fn vanilla_grid_file_reads() {
    // tools/occlusion-grid.ps1's output for the test map; skipped when absent.
    let path = "../../out/occlusion/26139947/proceduralmap.1000.12345.289_occlusion_3.dat";
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let g = Grid::read(1000, &bytes).unwrap();
    assert!(g.blocked_count() > 1_000_000);
    // Only the chunks around the terrain surface carry bits (the broad phase): the centre column
    // is blocked somewhere below the surface, the sky is open.
    assert!((0..100).any(|y| g.is_blocked([250, y, 250])));
    assert!(!g.is_blocked([250, 98, 250]));
}
