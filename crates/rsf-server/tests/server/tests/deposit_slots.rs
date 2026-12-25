//! Item.MoveToContainer into a loot container: every branch of the slot argument.

use rsf_proto::generated::protobuf::ItemInstanceData;

use super::base_fixture::*;
use super::base_harness::*;
use super::building::id_of;
use crate::item::container::Accept;
use crate::item::gate::Gate;
use crate::item::moves::{Containers, MAIN, MoveOpts, Moving};
use crate::item::{Item, ItemContainer};
use crate::loot::deposit::place;
use crate::loot::panel::RPC_OPEN_LOOT;
use crate::truth::{ItemDefinition, ItemDefinitions};

const WOOD: i32 = -151_838_493;

fn def(genetics: bool, spoil_hours: Option<f32>) -> ItemDefinition {
    ItemDefinition { itemid: 1, stackable: 50, genetics, spoil_hours, ..Default::default() }
}

fn item(uid: u64, def: &ItemDefinition, amount: i32, position: i32) -> Item {
    Item { position, ..Item::new(uid, def, amount, 0) }
}

fn holding(items: Vec<Item>) -> ItemContainer {
    let mut c = ItemContainer::server_initialize(10, 6, 0, 0, Accept::Any);
    items.into_iter().for_each(|i| c.insert(i).unwrap());
    c
}

fn put(def: &ItemDefinition, c: &mut ItemContainer, part: Item, slot: i32) -> (i32, Vec<(i32, i32)>) {
    let n = place(&ItemDefinitions::new([def.clone()]), c, part, slot, &mut Gate::open());
    let mut slots: Vec<_> = c.items.iter().map(|i| (i.position, i.amount)).collect();
    slots.sort_unstable();
    (n, slots)
}

#[test]
fn a_named_slot_takes_only_what_fits_there() {
    let d = def(false, None);
    let c = || holding(vec![item(1, &d, 50, 0), item(2, &d, 30, 1)]);
    assert_eq!(put(&d, &mut c(), item(9, &d, 40, 0), 0), (0, vec![(0, 50), (1, 30)]), "a full stack refuses");
    assert_eq!(put(&d, &mut c(), item(9, &d, 40, 0), 1), (20, vec![(0, 50), (1, 50)]), "the rest stays out");
    assert_eq!(put(&d, &mut c(), item(9, &d, 40, 0), 4), (40, vec![(0, 50), (1, 30), (4, 40)]), "a free slot, no stack");
}

#[test]
fn without_a_slot_the_last_stack_fills_first_and_the_rest_moves_on() {
    let d = def(false, None);
    let mut c = holding(vec![item(1, &d, 45, 0), item(2, &d, 30, 2)]);
    assert_eq!(put(&d, &mut c, item(9, &d, 40, 0), -1), (40, vec![(0, 50), (1, 15), (2, 50)]));
}

#[test]
fn only_what_can_stack_joins_a_stack() {
    let d = def(false, None);
    let skinned = Item { skin: 7, ..item(9, &d, 10, 0) };
    assert_eq!(put(&d, &mut holding(vec![item(1, &d, 5, 0)]), skinned, -1), (10, vec![(0, 5), (1, 10)]));

    let d = def(true, None);
    let genes = |i: Item, data_int| Item { instance_data: Some(Box::new(ItemInstanceData { data_int, ..Default::default() })), ..i };
    let c = || holding(vec![genes(item(1, &d, 5, 0), 3)]);
    assert_eq!(put(&d, &mut c(), genes(item(9, &d, 10, 0), 4), -1), (10, vec![(0, 5), (1, 10)]), "other genes");
    assert_eq!(put(&d, &mut c(), genes(item(9, &d, 10, 0), 3), -1), (10, vec![(0, 15)]), "the same genes");
}

#[test]
fn a_food_stack_keeps_the_shorter_times() {
    let d = def(false, Some(48.0));
    let food = |i: Item, data_float, refrigerated_seconds| Item {
        instance_data: Some(Box::new(ItemInstanceData { data_float, refrigerated_seconds, ..Default::default() })),
        ..i
    };
    let mut c = holding(vec![food(item(1, &d, 5, 0), 100.0, 3.0)]);
    put(&d, &mut c, food(item(9, &d, 10, 0), 90.0, 8.0), 0);
    let data = c.items[0].instance_data.as_ref().unwrap();
    assert_eq!((data.data_float, data.refrigerated_seconds), (90.0, 3.0));
}

#[test]
fn a_food_stack_of_the_player_keeps_the_shorter_times() {
    let d = def(false, Some(48.0));
    let food = |i: Item, data_float, refrigerated_seconds| Item {
        instance_data: Some(Box::new(ItemInstanceData { data_float, refrigerated_seconds, ..Default::default() })),
        ..i
    };
    let mut inv = Containers([holding(vec![food(item(1, &d, 5, 0), 100.0, 3.0)]), holding(vec![]), holding(vec![])]);
    let defs = ItemDefinitions::new([d.clone()]);
    let moved = inv.move_to_container(&defs, Moving::Loose(food(item(9, &d, 10, 0), 90.0, 8.0)), MAIN, -1, MoveOpts::default());
    assert!(matches!(moved, Ok(true)));
    let data = inv.0[MAIN].items[0].instance_data.as_ref().unwrap();
    assert_eq!((inv.0[MAIN].items[0].amount, data.data_float, data.refrigerated_seconds), (15, 90.0, 3.0));
}

#[test]
fn a_full_stack_named_by_the_client_refuses_the_move() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let wood = b.give_main("wood", 1000);
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    let ps = rpc(&mut b, id_of(&bx), RPC_OPEN_LOOT, Vec::new());
    let box_uid = last_loot(&ps, &b).unwrap().containers[0].uid.0;
    move_item(&mut b, 1, wood, box_uid, 0, 1000);
    let more = b.give_main("wood", 50);
    let had = b.amount(WOOD);
    move_item(&mut b, 1, more, box_uid, 0, 50);
    assert_eq!(b.amount(WOOD), had);
}
