//! Container operations on plain data: Item.MoveToContainer, SplitItem, CanStack, GiveItem.

use rsf_proto::generated::protobuf::ItemInstanceData;

use crate::clocks::refrigeration::{IN_REFRIGERATED_CONTAINER, REFRIGERATED};
use crate::item::container::Accept;
use crate::item::container_flags::{BELT as BELT_FLAG, CLOTHING, IS_PLAYER};
use crate::item::give::split_item;
use crate::item::item_flags::IS_LOCKED;
use crate::item::moves::{BELT, Containers, MAIN, MoveOpts, Moving, WEAR};
use crate::item::{Item, ItemContainer, OWNERSHIP_BORN};
use crate::testing::synthetic_truth;
use crate::truth::{ItemDefinition, ItemDefinitions};

fn defs() -> ItemDefinitions {
    synthetic_truth().items
}

fn inv() -> Containers {
    Containers([
        ItemContainer::server_initialize(10, 24, IS_PLAYER, 0, Accept::Any),
        ItemContainer::server_initialize(11, 6, IS_PLAYER | BELT_FLAG, 0, Accept::Belt),
        ItemContainer::server_initialize(12, 8, IS_PLAYER | CLOTHING, 2, Accept::Wear),
    ])
}

fn item(d: &ItemDefinitions, uid: u64, name: &str, amount: i32) -> Item {
    Item::new(uid, d.by_name(name).unwrap(), amount, 0)
}

fn mv(c: &mut Containers, d: &ItemDefinitions, uid: u64, to: usize, slot: i32) -> bool {
    let (from, _) = c.find(uid).unwrap();
    c.move_to_container(
        d,
        Moving::In {
            container: from,
            uid,
        },
        to,
        slot,
        MoveOpts::default(),
    )
    .unwrap()
}

#[test]
fn give_fills_the_first_free_slot_of_the_given_container() {
    let d = defs();
    let mut c = inv();
    c.give(&d, item(&d, 1, "rock", 1), Some(BELT)).unwrap();
    c.give(&d, item(&d, 2, "torch", 1), Some(BELT)).unwrap();
    assert_eq!(c.find(1), Some((BELT, 0)));
    assert_eq!(c.item(2).unwrap().position, 1);
}

#[test]
fn moves_within_a_container_and_between_containers() {
    let d = defs();
    let mut c = inv();
    c.give(&d, item(&d, 1, "rock", 1), Some(BELT)).unwrap();
    assert!(mv(&mut c, &d, 1, BELT, 4));
    assert_eq!(c.item(1).unwrap().position, 4);
    assert!(!mv(&mut c, &d, 1, BELT, 4), "same slot");
    assert!(!mv(&mut c, &d, 1, BELT, 6), "slot past capacity");
    assert!(mv(&mut c, &d, 1, MAIN, 10));
    assert_eq!(c.find(1).map(|f| f.0), Some(MAIN));
    assert!(c.0[MAIN].dirty && c.0[BELT].dirty);
}

#[test]
fn occupied_slot_swaps_unstackables() {
    let d = defs();
    let mut c = inv();
    c.give(&d, item(&d, 1, "rock", 1), Some(BELT)).unwrap();
    c.give(&d, item(&d, 2, "torch", 1), Some(BELT)).unwrap();
    assert!(mv(&mut c, &d, 1, BELT, 1));
    assert_eq!(
        (c.item(1).unwrap().position, c.item(2).unwrap().position),
        (1, 0)
    );
    let order: Vec<u64> = c.0[BELT].items.iter().map(|i| i.uid).collect();
    assert_eq!(order, [2, 1], "the displaced item re-enters itemList first, the mover last");
}

#[test]
fn stacks_merge_up_to_the_stack_limit_and_ownership_follows() {
    let d = defs();
    let mut c = inv();
    c.give(&d, item(&d, 1, "wood", 900), Some(MAIN)).unwrap();
    c.give(&d, item(&d, 2, "wood", 300), Some(BELT)).unwrap();
    assert_eq!(
        c.find(2),
        Some((BELT, 0)),
        "no wood in the belt yet: it goes where asked"
    );
    assert!(
        !mv(&mut c, &d, 2, MAIN, 0),
        "explicit slot: the remainder stays (vanilla false)"
    );
    assert_eq!(
        (c.item(1).unwrap().amount, c.item(2).unwrap().amount),
        (1000, 200)
    );
    assert!(
        mv(&mut c, &d, 2, MAIN, -1),
        "auto: the remainder takes a free slot"
    );
    assert_eq!(c.0[MAIN].items.len(), 2);
}

#[test]
fn a_listening_gate_counts_every_max_stackable_call() {
    let d = defs();
    let mut c = inv();
    c.give(&d, item(&d, 1, "wood", 900), Some(MAIN)).unwrap();
    let mut g = crate::item::gate::Gate::listening();
    c.give_gated(&d, item(&d, 2, "wood", 300), None, false, crate::item::give::GiveOptions::None, &mut g).unwrap();
    let main = c.0[MAIN].uid;
    let seen: Vec<_> = g.take_max_seen().into_iter().map(|(ask, _, n)| (ask, n)).collect();
    // GetIdealPickupContainer's (loose), then MoveToContainer's loop (CanStack + amount check) and
    // its target slot (MaxStackable + CanStack), then the rest's retry over the full stack (CanStack
    // + amount check), as vanilla calls them.
    assert_eq!(seen, [((0, 2, 300, 1000), 1), ((main, 1, 900, 1000), 4), ((main, 1, 1000, 1000), 2)]);
    assert!(crate::item::gate::Gate::open().take_max_seen().is_empty());
}

#[test]
fn fully_stacked_source_is_removed() {
    let d = defs();
    let mut c = inv();
    c.give(&d, item(&d, 1, "stones", 10), Some(MAIN)).unwrap();
    c.give(&d, item(&d, 2, "stones", 5), Some(BELT)).unwrap();
    assert!(mv(&mut c, &d, 2, MAIN, 0));
    assert!(c.item(2).is_none());
    assert_eq!(c.item(1).unwrap().amount, 15);
}

#[test]
fn split_takes_a_new_uid_and_keeps_the_rest() {
    let d = defs();
    let mut c = inv();
    c.give(&d, item(&d, 1, "wood", 100), Some(MAIN)).unwrap();
    assert!(
        c.split(&d, 1, 100, 9).is_none(),
        "the whole stack is no split"
    );
    assert!(c.split(&d, 1, 0, 9).is_none());
    let part = c.split(&d, 1, 30, 9).unwrap();
    assert_eq!(
        (part.uid, part.amount, c.item(1).unwrap().amount),
        (9, 30, 70)
    );
}

#[test]
fn a_split_part_keeps_genes_and_spoiling_but_no_lock() {
    let def = |itemid, genetics, spoil_hours| ItemDefinition { itemid, stackable: 50, genetics, spoil_hours, ..Default::default() };
    let (clone, meat, crude) = (def(1, true, None), def(2, false, Some(48.0)), def(3, false, None));
    let d = ItemDefinitions::new([clone.clone(), meat.clone(), crude.clone()]);
    let data = ItemInstanceData { data_int: 7, data_float: 90.0, refrigerated_seconds: 5.0, ..Default::default() };
    let split = |def: &ItemDefinition| {
        let mut src = Item::new(1, def, 20, 0);
        src.instance_data = Some(Box::new(data.clone()));
        src.flags = IS_LOCKED | REFRIGERATED | IN_REFRIGERATED_CONTAINER;
        let part = split_item(&d, &mut src, 5, 9, None).unwrap();
        assert_eq!((src.amount, src.flags), (15, IS_LOCKED | REFRIGERATED | IN_REFRIGERATED_CONTAINER));
        (part.flags, part.instance_data.map(|i| *i))
    };
    assert_eq!(split(&clone), (0, Some(ItemInstanceData { data_int: 7, ..Default::default() })));
    let spoiling = ItemInstanceData { data_float: 90.0, refrigerated_seconds: 5.0, ..Default::default() };
    assert_eq!(split(&meat), (REFRIGERATED | IN_REFRIGERATED_CONTAINER, Some(spoiling)));
    assert_eq!(split(&crude), (0, None));
}

#[test]
fn unstackable_and_damaged_items_do_not_stack() {
    let d = defs();
    let c = inv();
    let g = &mut crate::item::gate::Gate::open();
    let (a, b) = (item(&d, 1, "rock", 1), item(&d, 2, "rock", 1));
    assert!(!c.can_stack(&d, &a, Some(BELT), &b, g), "stackable 1");
    let (w1, mut w2) = (item(&d, 3, "wood", 1), item(&d, 4, "wood", 1));
    assert!(c.can_stack(&d, &w1, Some(MAIN), &w2, g));
    w2.skin = 7;
    assert!(!c.can_stack(&d, &w1, Some(MAIN), &w2, g), "skins differ");
}

#[test]
fn wear_accepts_only_wearables() {
    let d = defs();
    let mut c = inv();
    c.give(&d, item(&d, 1, "rock", 1), Some(BELT)).unwrap();
    assert!(!mv(&mut c, &d, 1, WEAR, 0));
    assert!(c.0[WEAR].items.is_empty());
}

#[test]
fn full_container_refuses_and_give_falls_back() {
    let d = defs();
    let mut c = inv();
    for uid in 0..6 {
        c.give(&d, item(&d, 100 + uid, "rock", 1), Some(BELT))
            .unwrap();
    }
    c.give(&d, item(&d, 200, "torch", 1), Some(BELT)).unwrap();
    assert_eq!(c.find(200).map(|f| f.0), Some(MAIN), "GiveItem: then main");
}

#[test]
fn ownership_is_tracked_for_unstackables_only() {
    let d = defs();
    let mut a = item(&d, 1, "rock", 1);
    a.set_ownership("yaxe", OWNERSHIP_BORN);
    assert_eq!(a.ownership.as_ref().unwrap()[0].amount, 1);
    assert!(
        item(&d, 2, "wood", 5).ownership.is_none(),
        "stackables: off by default"
    );
    let share = a.take_ownership_share().unwrap();
    assert_eq!((share.reason.as_deref(), share.amount), (Some(OWNERSHIP_BORN), 0), "returned decremented");
    assert!(a.ownership.as_ref().unwrap().is_empty() && a.take_ownership_share().is_none());
}
