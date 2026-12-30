//! `ItemModBackpack.CanAcceptItem`: a backpack takes items only while worn (or in no container).

use rsf_net::{Payload, RpcMessage};

use super::base_fixture::*;
use super::base_harness::*;
use super::building::id_of;
use super::gather::{CLOTH, Player};
use super::gun_mods::move_item;
use super::pickup_rules::{BAG, SCRAP, add_items, filled_backpack, in_container, inv, put, with_items};
use super::harness::A_ID;
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_inventory::ITEM_CMD;
use crate::entity::world_item::WorldItem;
use crate::gather::give::create;
use crate::item::Item;
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::loot::LootInventory;
use crate::loot::panel::RPC_OPEN_LOOT;

const MUSHROOM: i32 = -1_962_971_928;

fn inside(bag: &Item, itemid: i32) -> i32 {
    bag.contents.as_ref().unwrap().items.iter().filter(|i| i.itemid == itemid).map(|i| i.amount).sum()
}

/// A backpack with 1 cloth in `container`, and `n` of `itemid` in main's slot 3: (backpack, its contents, the item).
fn with_bag(container: usize, slot: i32, itemid: i32, n: i32) -> (Player, u64, u64, u64) {
    let mut p = with_items();
    let bag = filled_backpack(p.h.sim.world_mut());
    let (uid, contents) = (bag.uid, bag.contents.as_ref().unwrap().uid);
    put(&mut p, container, bag, slot);
    let item = create(p.h.sim.world_mut(), itemid, n).unwrap();
    let moved = item.uid;
    put(&mut p, MAIN, item, 3);
    (p, uid, contents, moved)
}

#[test]
fn a_backpack_takes_items_only_while_worn() {
    for (container, slot, taken) in [(WEAR, 7, 3), (MAIN, 20, 0), (BELT, 4, 0)] {
        let (mut p, bag, contents, scrap) = with_bag(container, slot, SCRAP, 3);
        move_item(&mut p.h, scrap, contents, 5);
        let got = inside(inv(&p).containers.item(bag).unwrap(), SCRAP);
        assert_eq!((got, in_container(&p, MAIN, SCRAP)), (taken, 3 - taken), "container {container}");
    }
}

#[test]
fn a_backpack_in_main_refuses_a_stack_and_a_swap_too() {
    for (itemid, back) in [(CLOTH, false), (SCRAP, false), (SCRAP, true)] {
        let (mut p, bag, contents, other) = with_bag(MAIN, 20, itemid, 3);
        let main = inv(&p).containers.0[MAIN].uid;
        let cloth = inv(&p).containers.item(bag).unwrap().contents.as_ref().unwrap().items[0].uid;
        if back {
            move_item(&mut p.h, cloth, main, 3);
        } else {
            move_item(&mut p.h, other, contents, 0);
        }
        assert_eq!(inside(inv(&p).containers.item(bag).unwrap(), CLOTH), 1, "{itemid} back: {back}");
        assert_eq!(in_container(&p, MAIN, itemid), 3, "{itemid} back: {back}");
    }
}

#[test]
fn a_backpack_in_main_still_gives_its_items() {
    let (mut p, bag, _, _) = with_bag(MAIN, 20, SCRAP, 3);
    let main = inv(&p).containers.0[MAIN].uid;
    let cloth = inv(&p).containers.item(bag).unwrap().contents.as_ref().unwrap().items[0].uid;
    move_item(&mut p.h, cloth, main, 6);
    assert_eq!((inside(inv(&p).containers.item(bag).unwrap(), CLOTH), in_container(&p, MAIN, CLOTH)), (0, 1));
}

/// `ItemCmd` with `command` and, for a drop, its amount.
fn item_cmd(p: &mut Player, uid: u64, command: &str, amount: Option<i32>) {
    let mut args = [&uid.to_le_bytes()[..], &u32::try_from(command.len()).unwrap().to_le_bytes(), command.as_bytes()].concat();
    args.extend(amount.into_iter().flat_map(i32::to_le_bytes));
    p.h.send(1, RpcMessage { entity: A_ID, name_id: ITEM_CMD, args }.encode().unwrap());
}

/// What lies on the ground: (item, amount).
fn dropped(p: &mut Player) -> Vec<(i32, i32)> {
    let w = p.h.sim.world_mut();
    let mut all: Vec<_> = w.query::<&WorldItem>().iter(w).map(|i| (i.0.itemid, i.0.amount)).collect();
    all.sort_unstable();
    all
}

#[test]
fn an_item_in_a_worn_backpack_can_be_dropped_and_eaten() {
    let (mut p, bag, contents, scrap) = with_bag(WEAR, 7, SCRAP, 3);
    move_item(&mut p.h, scrap, contents, 5);
    let before = dropped(&mut p);
    let count = |p: &Player, itemid| inside(inv(p).containers.item(bag).unwrap(), itemid);
    item_cmd(&mut p, scrap, "drop", Some(1));
    assert_eq!((count(&p, SCRAP), dropped(&mut p).len()), (2, before.len() + 1));
    item_cmd(&mut p, scrap, "drop", Some(2));
    assert_eq!(count(&p, SCRAP), 0);
    let on_ground: i32 = dropped(&mut p).iter().filter(|i| i.0 == SCRAP).map(|i| i.1).sum();
    assert_eq!(on_ground, 3);

    let w = p.h.sim.world_mut();
    let food = create(w, MUSHROOM, 2).unwrap();
    let uid = food.uid;
    let e = super::pickup_rules::me(w);
    let mut cs = w.get_mut::<PlayerInventory>(e).unwrap();
    crate::loot::nested::container_mut(&mut cs.containers.0[WEAR], contents).unwrap().insert(Item { position: 6, ..food }).unwrap();
    item_cmd(&mut p, uid, "consume", None);
    assert_eq!(count(&p, MUSHROOM), 1);
}

#[test]
fn a_backpack_in_a_box_takes_nothing() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    let player = b.player();
    let id = id_of(&bx);
    let w = b.h.sim.world_mut();
    add_items(w);
    let (mut bag, mut scrap) = (filled_backpack(w), create(w, SCRAP, 3).unwrap());
    let (uid, contents, moved) = (bag.uid, bag.contents.as_ref().unwrap().uid, scrap.uid);
    (bag.position, scrap.position) = (0, 20);
    let e = w.resource::<crate::entity::NetIndex>().0[&crate::entity::NetId(id)];
    w.get_mut::<LootInventory>(e).unwrap().0.insert(bag).unwrap();
    w.get_mut::<PlayerInventory>(player).unwrap().containers.0[MAIN].insert(scrap).unwrap();
    rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    super::base_harness::move_item(&mut b, 1, moved, contents, 5, 0);
    assert_eq!(b.amount(SCRAP), 3);
    let w = b.h.sim.world();
    let root = &w.get::<LootInventory>(e).unwrap().0;
    assert_eq!(inside(&root.items[root.find(uid).unwrap()], SCRAP), 0);
    assert_eq!(root.items[0].itemid, BAG);
}
