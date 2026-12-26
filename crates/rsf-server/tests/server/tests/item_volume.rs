//! `ItemContainer.CanAcceptItem`'s last check: a filled backpack's volume (2) against main's and a
//! box's (0) and the wear container's (2).

use super::base_fixture::*;
use super::base_harness::*;
use super::building::id_of;
use super::gun_mods::move_item;
use super::gather::CLOTH;
use super::pickup_rules::{BAG, add_items, filled_backpack, in_container, inv, put, with_items};
use crate::gather::give::create;
use crate::item::container::Accept;
use crate::item::moves::{MAIN, WEAR};
use crate::item::save::{load_container, save_container};
use crate::loot::panel::RPC_OPEN_LOOT;
use crate::truth::ItemDefinitions;

#[test]
fn volume_keeps_a_filled_backpack_out_of_main() {
    for (filled, main) in [(true, 0), (false, 1)] {
        let mut p = with_items();
        let w = p.h.sim.world_mut();
        let bag = if filled { filled_backpack(w) } else { create(w, BAG, 1).unwrap() };
        let uid = bag.uid;
        put(&mut p, WEAR, bag, 7);
        let to = inv(&p).containers.0[MAIN].uid;
        move_item(&mut p.h, uid, to, 20);
        assert_eq!((in_container(&p, MAIN, BAG), in_container(&p, WEAR, BAG)), (main, 1 - main), "filled: {filled}");
    }
}

#[test]
fn volume_keeps_a_filled_backpack_out_of_a_box() {
    for (filled, kept) in [(true, 1), (false, 0)] {
        let (mut b, f) = base(1.5, 0.0, 50);
        let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
        let player = b.player();
        let w = b.h.sim.world_mut();
        add_items(w);
        let mut bag = if filled { filled_backpack(w) } else { create(w, BAG, 1).unwrap() };
        let uid = bag.uid;
        bag.position = 20;
        w.get_mut::<crate::entity::inventory::PlayerInventory>(player).unwrap().containers.0[MAIN].insert(bag).unwrap();
        let ps = rpc(&mut b, id_of(&bx), RPC_OPEN_LOOT, Vec::new());
        let to = last_loot(&ps, &b).unwrap().containers[0].uid.0;
        super::base_harness::move_item(&mut b, 1, uid, to, 0, 0);
        assert_eq!(b.amount(BAG), kept, "filled: {filled}");
    }
}

/// ItemContainer.Load inserts what was saved without asking CanAcceptItem.
#[test]
fn volume_is_not_asked_by_a_load() {
    let mut p = with_items();
    let bag = filled_backpack(p.h.sim.world_mut());
    put(&mut p, MAIN, bag, 20);
    let saved = save_container(&inv(&p).containers.0[MAIN]);
    let main = load_container(&saved, p.h.sim.world().resource::<ItemDefinitions>(), Accept::Any);
    let bag = main.items.iter().find(|i| i.itemid == BAG).unwrap();
    assert_eq!((bag.position, bag.contents.as_ref().unwrap().items[0].itemid), (20, CLOTH));
}
