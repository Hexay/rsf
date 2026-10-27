//! MoveItem splits on the building fixture: the split-off item of a player-only stack gets its
//! held entity, as `SplitItem` → `MoveToContainer` parents it (session 2026-10-27-1, 232 s).

use super::base_harness::move_item;
use super::building::builder;
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIndex};
use crate::item::moves::{BELT, MAIN};

#[test]
fn a_door_split_off_a_stack_into_the_belt_gets_its_held_entity() {
    let mut b = builder(1.5, 0.0, &[]);
    let (uid, _) = b.give("door.hinged.wood", 3, MAIN);
    move_item(&mut b, 1, uid, 0, -1, 3);
    let w = b.h.sim.world();
    let inv = w.get::<PlayerInventory>(b.player()).unwrap();
    assert_eq!(inv.containers.item(uid).map(|i| i.amount), Some(2));
    let split = inv.containers.0[BELT]
        .items
        .iter()
        .find(|i| i.uid != uid && i.itemid == inv.containers.item(uid).unwrap().itemid)
        .expect("the split door in the belt");
    assert_eq!(split.amount, 1);
    assert_ne!(split.held_entity, inv.containers.item(uid).unwrap().held_entity);
    assert!(w.resource::<NetIndex>().0.contains_key(&NetId(split.held_entity)), "held entity {}", split.held_entity);
}
