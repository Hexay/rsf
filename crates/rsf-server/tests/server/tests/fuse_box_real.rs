//! `maxStackSize` on the game's own fuse box (one slot, one fuse) and fuses (`RSF_TRUTH`, default out/truth/26139947).

use bevy_ecs::prelude::*;

use super::benches_real::{json, plain, truth_dir};
use super::blueprints::{Extra, Lab, content};
use super::harness::Harness;
use crate::item::moves::MAIN;
use crate::loot::LootInventory;
use crate::loot::panel::RPC_OPEN_LOOT;

const FUSE_BOX: u32 = 3_622_071_578;
const FUSE: i32 = -629_028_935;
const HIGH_GRADE: i32 = -945_548_410;

/// The open fuse box and `fuses` ordinary fuses in the player's main container.
fn opened(fuses: i32) -> (Lab, Entity) {
    let truth = truth_dir();
    let items = json(truth.join("items.json"));
    let items = items.as_array().unwrap().iter().filter(|i| i["itemid"] == FUSE || i["itemid"] == HIGH_GRADE).map(plain).collect();
    let prefabs = json(truth.join("entities.json"));
    let prefabs = prefabs.as_array().unwrap().iter().filter(|e| e["prefabID"] == FUSE_BOX).cloned().collect();
    let extra = Extra { items, prefabs, ..Default::default() };
    let mut l = Lab::joined(Harness::with_content(|c| c.blueprints.db = Some(None), content(&extra)));
    let e = l.spawn(FUSE_BOX, 1.5);
    l.send(e, RPC_OPEN_LOOT, Vec::new());
    l.c.give(FUSE, fuses, MAIN);
    (l, e)
}

/// (itemid, amount) by slot.
fn boxed(l: &Lab, e: Entity) -> Vec<(i32, i32)> {
    let c = &l.c.h.sim.world().get::<LootInventory>(e).unwrap().0;
    c.items.iter().map(|i| (i.itemid, i.amount)).collect()
}

/// (itemid, amount) of the player's main container, by slot.
fn main(l: &Lab) -> Vec<(i32, i32)> {
    let mut items: Vec<_> = l.c.inventory().containers.0[MAIN].items.iter().map(|i| (i.position, i.itemid, i.amount)).collect();
    items.sort_unstable();
    items.into_iter().map(|i| (i.1, i.2)).collect()
}

#[test]
#[ignore = "needs out/truth (or RSF_TRUTH)"]
fn a_quick_move_puts_one_fuse_in() {
    let (mut l, e) = opened(10);
    let uid = l.uid(FUSE);
    l.move_item(uid, 0, -1, 10);
    assert_eq!((boxed(&l, e), main(&l)), (vec![(FUSE, 1)], vec![(FUSE, 9)]));
}

#[test]
#[ignore = "needs out/truth (or RSF_TRUTH)"]
fn a_swapped_stack_leaves_one_fuse_and_the_rest_with_the_player() {
    let (mut l, e) = opened(3);
    l.c.give(HIGH_GRADE, 1, MAIN);
    let (high, into) = (l.uid(HIGH_GRADE), l.container(e));
    l.move_item(high, into, 0, 1);
    assert_eq!((boxed(&l, e), main(&l)), (vec![(HIGH_GRADE, 1)], vec![(FUSE, 3)]));
    let main_uid = l.c.inventory().containers.0[MAIN].uid;
    l.move_item(high, main_uid, 0, 1);
    assert_eq!((boxed(&l, e), main(&l)), (vec![(FUSE, 1)], vec![(HIGH_GRADE, 1), (FUSE, 2)]));
}

#[test]
#[ignore = "needs out/truth (or RSF_TRUTH)"]
fn a_swap_is_refused_when_the_rest_finds_no_slot() {
    let (mut l, e) = opened(3);
    l.c.give(HIGH_GRADE, 1, MAIN);
    let (high, into) = (l.uid(HIGH_GRADE), l.container(e));
    l.move_item(high, into, 0, 1);
    let free = l.c.inventory().containers.0[MAIN].capacity - 1;
    (0..free).for_each(|_| l.c.give(FUSE, 10, MAIN));
    let (before, main_uid) = (main(&l), l.c.inventory().containers.0[MAIN].uid);
    l.move_item(high, main_uid, 0, 1);
    assert_eq!((boxed(&l, e), main(&l)), (vec![(HIGH_GRADE, 1)], before));
}

/// `ItemContainer.AddItem`: the rest of the created stack stays without a container.
#[test]
#[ignore = "needs out/truth (or RSF_TRUTH)"]
fn a_loose_stack_leaves_one_fuse() {
    let (mut l, e) = opened(1);
    let w = l.c.h.sim.world_mut();
    let mut c = w.get::<LootInventory>(e).unwrap().0.clone();
    let item = crate::item_create::create(w, FUSE, 10).unwrap();
    let uid = item.uid;
    assert!(crate::loot::move_or_remove(w, Some(e), &mut c, item));
    assert_eq!(c.items.iter().map(|i| i.amount).collect::<Vec<_>>(), [1]);
    assert_ne!(c.items[0].uid, uid, "the split is a new item");
}
