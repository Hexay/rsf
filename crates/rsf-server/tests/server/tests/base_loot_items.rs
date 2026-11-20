//! Looting: swaps started from the player side, and item containers nested in a looted box
//! (`PlayerLoot.FindContainer`/`FindItem`, their `MarkDirty` re-sending the panel).

use super::base_fixture::*;
use super::base_harness::*;
use super::building::id_of;
use super::building_harness::*;
use super::privilege::entity;
use crate::entity::inventory::PlayerInventory;
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::item::moves::MAIN;
use crate::loot::LootInventory;
use crate::loot::panel::RPC_OPEN_LOOT;

const WOOD: i32 = -151_838_493;
/// The nested container's uid (far above the harness's net ids).
const BAG: u64 = 900_000;

/// A box with the panel open: the builder, the box's net id and its container uid.
fn open_box() -> (Builder, u64, u64) {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    let id = id_of(&bx);
    let ps = rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    let uid = last_loot(&ps, &b).unwrap().containers[0].uid.0;
    (b, id, uid)
}

fn slot_of(b: &Builder, uid: u64) -> Option<i32> {
    let w = b.h.sim.world();
    w.get::<PlayerInventory>(b.player()).unwrap().containers.item(uid).map(|i| i.position)
}

fn amount_of(b: &Builder, uid: u64) -> Option<i32> {
    let w = b.h.sim.world();
    w.get::<PlayerInventory>(b.player()).unwrap().containers.item(uid).map(|i| i.amount)
}

fn loot_slots(ps: &[rsf_net::Packet], b: &Builder) -> Vec<(i32, i32, i32)> {
    let mut c: Vec<_> = last_loot(ps, b).expect("the panel re-sent").containers[0]
        .contents
        .iter()
        .map(|i| (i.slot, i.itemid, i.amount))
        .collect();
    c.sort_unstable();
    c
}

#[test]
fn a_player_item_dropped_on_an_occupied_loot_slot_swaps() {
    let (mut b, _, box_uid) = open_box();
    let wood = b.give_main("wood", 100);
    let stones = b.give_main("stones", 50);
    move_item(&mut b, 1, stones, box_uid, 0, 50);
    assert_eq!(slot_of(&b, stones), None, "the stones are in the box");
    let was = slot_of(&b, wood).unwrap();
    let ps = move_item(&mut b, 1, wood, box_uid, 0, 100);
    assert_eq!(slot_of(&b, stones), Some(was), "the occupant takes the wood's slot");
    assert_eq!(slot_of(&b, wood), None);
    assert_eq!(loot_slots(&ps, &b), vec![(0, WOOD, 100)]);
}

#[test]
fn a_split_dropped_on_an_occupied_loot_slot_swaps_from_a_free_slot() {
    let (mut b, _, box_uid) = open_box();
    let wood = b.give_main("wood", 100);
    let stones = b.give_main("stones", 50);
    move_item(&mut b, 1, stones, box_uid, 0, 50);
    let was = slot_of(&b, wood).unwrap();
    let ps = move_item(&mut b, 1, wood, box_uid, 0, 30);
    assert_eq!((slot_of(&b, wood), amount_of(&b, wood)), (Some(was), Some(70)), "the rest stays");
    let back = slot_of(&b, stones).expect("the stones came back");
    assert_ne!(back, was, "into the split part's free slot");
    assert_eq!(loot_slots(&ps, &b), vec![(0, WOOD, 30)]);
}

/// The box's first item gets an empty 6-slot contents container (a backpack's stand-in).
fn nest_bag(b: &mut Builder, id: u64) {
    let e = entity(b, id).unwrap();
    let w = b.h.sim.world_mut();
    let mut holder = crate::entity::inventory::create_item(w, "box.wooden").unwrap();
    holder.contents = Some(Box::new(ItemContainer::server_initialize(BAG, 6, 0, 0, Accept::Any)));
    w.get_mut::<LootInventory>(e).unwrap().0.insert(holder).unwrap();
}

fn bag_contents(ps: &[rsf_net::Packet], b: &Builder) -> Vec<(i32, i32)> {
    let loot = last_loot(ps, b).expect("the panel re-sent");
    let c = loot.containers[0].contents[0].contents.as_deref().expect("nested contents saved");
    c.contents.iter().map(|i| (i.itemid, i.amount)).collect()
}

#[test]
fn a_deposit_into_a_container_inside_the_box_re_sends_the_panel() {
    let (mut b, id, _) = open_box();
    nest_bag(&mut b, id);
    advance(&mut b, 300);
    let wood = b.give_main("wood", 40);
    let ps = move_item(&mut b, 1, wood, BAG, -1, 40);
    assert_eq!(bag_contents(&ps, &b), vec![(WOOD, 40)]);
    assert_eq!(amount_of(&b, wood), None);

    let stored = {
        let w = b.h.sim.world();
        let inv = &w.get::<LootInventory>(entity(&b, id).unwrap()).unwrap().0;
        inv.items[0].contents.as_ref().unwrap().items[0].uid
    };
    let main = b.h.sim.world().get::<PlayerInventory>(b.player()).unwrap().containers.0[MAIN].uid;
    let ps = move_item(&mut b, 1, stored, main, -1, 15);
    assert_eq!(bag_contents(&ps, &b), vec![(WOOD, 25)], "taken out of the nested container");
    assert_eq!(b.amount(WOOD), 15);
}

#[test]
fn a_change_inside_a_looted_item_container_re_sends_the_panel_once() {
    let (mut b, id, _) = open_box();
    nest_bag(&mut b, id);
    for _ in 0..3 {
        advance(&mut b, 100);
    }
    assert!(rpcs(&advance(&mut b, 300), &b, "UpdateLoot").is_empty(), "quiet");
    let e = entity(&b, id).unwrap();
    let w = b.h.sim.world_mut();
    let mut wood = crate::entity::inventory::create_item(w, "wood").unwrap();
    wood.amount = 5;
    let mut inv = w.get_mut::<LootInventory>(e).unwrap();
    crate::loot::nested::container_mut(&mut inv.0, BAG).unwrap().insert(wood).unwrap();
    let mut ps = Vec::new();
    for _ in 0..4 {
        ps.extend(advance(&mut b, 100));
    }
    assert_eq!(rpcs(&ps, &b, "UpdateLoot").len(), 1, "ItemContainer.MarkDirty reaches the looter through its parent item");
    assert_eq!(bag_contents(&ps, &b), vec![(WOOD, 5)]);
}
