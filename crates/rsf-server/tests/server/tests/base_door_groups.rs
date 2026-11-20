//! A door with collider groups (the bake's `.door` sidecar): the closed root only while neither
//! Open nor Busy, the busy root only while Busy, every other collider always.

use std::sync::Arc;

use rsf_physics::library::{DoorGroups, Part, PartShape};
use rsf_physics::{Geom, v3};

use super::base_harness::*;
use super::building::{foundation, h, id_of};
use super::building_fixture::{DOOR, content};
use super::building_harness::Builder;
use super::harness::Harness;
use super::privilege::entity;
use crate::base::door::{RPC_CLOSE_DOOR, RPC_OPEN_DOOR};
use crate::base::flags::{BUSY, OPEN};
use crate::entity::colliders::EntityColliders;
use crate::physics::Physics;

/// The busy root's slat: 0.2 m tall, told apart from the fixture's 2.2 m leaf (the closed root).
fn slat() -> Part {
    Part { layer: 21, exclude_layers: 0, chain: Vec::new(), shape: PartShape::Box { center: v3(0.0, 0.1, 0.0), size: v3(0.1, 0.2, 1.2) } }
}

fn grouped_builder() -> Builder {
    let mut c = content(&[]);
    let p = c.physics.take().unwrap();
    let mut lib = Arc::try_unwrap(p.library).ok().expect("the fixture's library has one owner");
    let leaf = lib.prefab(DOOR).unwrap()[0].clone();
    lib.insert_prefab(DOOR, vec![leaf, slat()]);
    lib.set_door_groups(DOOR, DoorGroups { closed: vec![0], busy: vec![1] });
    c.physics = Some(Physics { world: p.world, library: Arc::new(lib) });
    let spawn = [0.0, h(0.0), 0.0];
    Builder::new(Harness::with_content(|c| c.spawn_point = Some((spawn, Some(0.0))), c))
}

/// The heights (box size y, rounded to 0.1 m) of the door's colliders.
fn heights(b: &Builder, id: u64) -> Vec<i32> {
    let w = b.h.sim.world();
    let phys = w.resource::<Physics>();
    let Some(cs) = w.get::<EntityColliders>(entity(b, id).unwrap()) else { return Vec::new() };
    cs.0.iter()
        .filter_map(|&h| match phys.world.dynamic(h)?.geom {
            Geom::Box(o) => Some((o.half.y * 20.0).round() as i32),
            _ => None,
        })
        .collect()
}

#[test]
fn a_grouped_door_swaps_its_closed_leaf_for_its_busy_slat_while_it_swings() {
    let mut b = grouped_builder();
    b.give_main("wood", 85);
    let f = foundation(&mut b);
    let (d, out) = door(&mut b, &f);
    let id = id_of(&d);
    stand(&mut b, 1, out);
    assert_eq!(heights(&b, id), vec![22], "closed: the leaf");

    rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    assert_eq!(world_flags(&b, id) & (OPEN | BUSY), OPEN | BUSY);
    assert_eq!(heights(&b, id), vec![2], "opening: the slat");
    advance(&mut b, 1300);
    assert_eq!(world_flags(&b, id) & (OPEN | BUSY), OPEN);
    assert_eq!(heights(&b, id), Vec::<i32>::new(), "open: neither");

    rpc(&mut b, id, RPC_CLOSE_DOOR, Vec::new());
    assert_eq!(heights(&b, id), vec![2], "closing: the slat");
    advance(&mut b, 600);
    assert_eq!(world_flags(&b, id) & (OPEN | BUSY), 0);
    assert_eq!(heights(&b, id), vec![22], "closed again");
}
