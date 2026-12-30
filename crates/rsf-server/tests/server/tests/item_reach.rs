//! `ItemCmd` on an item in the open box or in a worn backpack (`PlayerInventory.FindItemByUID`).

use std::time::Duration;

use bevy_ecs::prelude::Entity;

use super::gather::Player;
use super::harness::*;
use super::item_menu::{GIFT, MEDIUM, PAPER, SCRAP, SMALL, STONES, cmd, count, me, reveal_five_scrap};
use super::pickup_rules::{BAG, add_items, inv};
use crate::entity::{NetId, NetIds, NetIndex};
use crate::gather::give::create;
use crate::item::container::Accept;
use crate::item::container_flags::IS_LOCKED;
use crate::item::moves::{MAIN, WEAR};
use crate::item::{Item, ItemContainer};
use crate::loot::LootInventory;
use crate::loot::nested::container_mut;
use crate::loot::panel::Looting;
use crate::loot::player_loot::LootRef;

const MUSHROOM: i32 = -1_962_971_928;

/// Player 1 with a six-slot box open (carried by player 2's entity, a metre away).
fn with_box() -> (Player, Entity) {
    let mut p = super::gather::player();
    p.h.join(2, 8);
    p.h.wake(2, crate::math::Vec3::new(p.pos.x + 1.0, p.pos.y, p.pos.z));
    let me = me(&p);
    let w = p.h.sim.world_mut();
    let src = w.resource::<NetIndex>().0[&NetId(B_ID)];
    let uid = w.resource_mut::<NetIds>().take().0;
    w.entity_mut(src).insert(LootInventory(ItemContainer::server_initialize(uid, 6, 0, 0, Accept::Any)));
    w.entity_mut(me).insert(Looting { source: Some(src), send_at: None, containers: vec![LootRef::Inventory(src)] });
    (p, src)
}

fn made(p: &mut Player, itemid: i32, n: i32, slot: i32) -> Item {
    Item { position: slot, ..create(p.h.sim.world_mut(), itemid, n).unwrap() }
}

fn box_in(p: &mut Player, src: Entity, itemid: i32, n: i32, slot: i32) -> u64 {
    let item = made(p, itemid, n, slot);
    let uid = item.uid;
    p.h.sim.world_mut().get_mut::<LootInventory>(src).unwrap().0.insert(item).unwrap();
    uid
}

/// The box's (item, amount, slot).
fn boxed(p: &Player, src: Entity) -> Vec<(i32, i32, i32)> {
    p.h.sim.world().get::<LootInventory>(src).unwrap().0.items.iter().map(|i| (i.itemid, i.amount, i.position)).collect()
}

/// The worn backpack's contents, by uid.
fn wear_bag(p: &mut Player) -> u64 {
    add_items(p.h.sim.world_mut());
    let bag = made(p, BAG, 1, 7);
    let uid = bag.contents.as_ref().unwrap().uid;
    let me = me(p);
    p.h.sim.world_mut().get_mut::<crate::entity::inventory::PlayerInventory>(me).unwrap().containers.0[WEAR].insert(bag).unwrap();
    uid
}

fn bag_in(p: &mut Player, bag: u64, item: Item) -> u64 {
    let (me, uid) = (me(p), item.uid);
    let mut inv = p.h.sim.world_mut().get_mut::<crate::entity::inventory::PlayerInventory>(me).unwrap();
    container_mut(&mut inv.containers.0[WEAR], bag).unwrap().insert(item).unwrap();
    uid
}

fn bagged(p: &Player) -> Vec<(i32, i32, i32)> {
    let bag = inv(p).containers.0[WEAR].items.iter().find(|i| i.itemid == BAG).unwrap();
    bag.contents.as_ref().unwrap().items.iter().map(|i| (i.itemid, i.amount, i.position)).collect()
}

#[test]
fn food_is_eaten_straight_from_an_open_box() {
    let (mut p, src) = with_box();
    let food = box_in(&mut p, src, MUSHROOM, 2, 3);
    cmd(&mut p, food, "consume");
    assert_eq!(boxed(&p, src), [(MUSHROOM, 1, 3)]);
    let looting = p.h.sim.world().get::<Looting>(me(&p)).unwrap();
    assert!(looting.send_at.is_some(), "the panel is due its update");
    cmd(&mut p, food, "consume");
    assert_eq!(boxed(&p, src), [(MUSHROOM, 1, 3)], "within a second of the last bite");
    p.h.advance(Duration::from_millis(1100));
    cmd(&mut p, food, "consume");
    assert_eq!(boxed(&p, src), []);
}

#[test]
fn a_locked_box_feeds_nobody() {
    let (mut p, src) = with_box();
    let food = box_in(&mut p, src, MUSHROOM, 2, 3);
    p.h.sim.world_mut().get_mut::<LootInventory>(src).unwrap().0.flags |= IS_LOCKED;
    cmd(&mut p, food, "consume");
    assert_eq!(boxed(&p, src), [(MUSHROOM, 2, 3)]);
}

#[test]
fn presents_in_an_open_box_are_unwrapped_and_upgraded_there() {
    let (mut p, src) = with_box();
    reveal_five_scrap(&mut p);
    let small = box_in(&mut p, src, SMALL, 11, 2);
    cmd(&mut p, small, "unwrap");
    assert_eq!((boxed(&p, src), count(&p, SCRAP)), (vec![(SMALL, 10, 2)], 5));
    cmd(&mut p, small, "upgrade_item");
    assert_eq!((boxed(&p, src), count(&p, MEDIUM)), (vec![], 1));
}

/// `paper` with 500 stones in it.
fn full_paper(p: &mut Player, slot: i32) -> Item {
    let mut paper = made(p, PAPER, 1, slot);
    let stones = made(p, STONES, 500, 0);
    paper.contents.as_mut().unwrap().insert(stones).unwrap();
    paper
}

#[test]
fn paper_in_an_open_box_is_wrapped_and_opened_in_its_slot() {
    let (mut p, src) = with_box();
    let paper = full_paper(&mut p, 4);
    let uid = paper.uid;
    p.h.sim.world_mut().get_mut::<LootInventory>(src).unwrap().0.insert(paper).unwrap();
    cmd(&mut p, uid, "wrap");
    assert_eq!(boxed(&p, src), [(GIFT, 1, 4)]);
    let gift = p.h.sim.world().get::<LootInventory>(src).unwrap().0.items[0].uid;
    cmd(&mut p, gift, "open");
    assert_eq!(boxed(&p, src), [(STONES, 500, 4)]);
}

#[test]
fn a_worn_backpacks_items_take_their_commands() {
    let (mut p, _) = with_box();
    let bag = wear_bag(&mut p);
    reveal_five_scrap(&mut p);
    let small = made(&mut p, SMALL, 11, 0);
    let small = bag_in(&mut p, bag, small);
    cmd(&mut p, small, "unwrap");
    assert_eq!((bagged(&p), count(&p, SCRAP)), (vec![(SMALL, 10, 0)], 5));
    cmd(&mut p, small, "upgrade_item");
    assert_eq!((bagged(&p), count(&p, MEDIUM)), (vec![], 1));

    let paper = full_paper(&mut p, 5);
    let paper = bag_in(&mut p, bag, paper);
    cmd(&mut p, paper, "wrap");
    assert_eq!(bagged(&p), [(GIFT, 1, 5)]);
    let gift = inv(&p).containers.0[WEAR].items[0].contents.as_ref().unwrap().items[0].uid;
    cmd(&mut p, gift, "open");
    // GetRootContainer is containerWear, which takes no stones: GiveItem
    assert_eq!((bagged(&p), count(&p, STONES)), (vec![], 500));
    assert!(inv(&p).containers.0[MAIN].items.iter().any(|i| i.itemid == STONES));
}
