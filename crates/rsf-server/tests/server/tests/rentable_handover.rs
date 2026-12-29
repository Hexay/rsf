//! What the buyer gets when a purchase completes: a usable item, its notice, stacks of the item's size, a drop when full.

use super::building_harness::commands;
use super::held_tools::{CHARGE, CUFFS, SCRAP};
use super::rentable_machine::Market;
use crate::entity::inventory::PlayerInventory;
use crate::entity::world_item::WorldItem;
use crate::entity::{NetId, NetIndex};
use crate::item::Item;
use crate::loot::LootInventory;

fn notices(out: &[rsf_net::Packet]) -> Vec<String> {
    commands(out).into_iter().filter(|c| c.starts_with(&format!("note.inv \"{CHARGE}\""))).collect()
}

fn notice(amount: i32) -> String {
    format!("note.inv \"{CHARGE}\" \"{amount}\" \"\" \"2\"")
}

fn charges(m: &mut Market) -> Vec<Item> {
    let b = m.b;
    let inv = m.s.w().get::<PlayerInventory>(b).unwrap();
    inv.containers.0.iter().flat_map(|c| &c.items).filter(|i| i.itemid == CHARGE).cloned().collect()
}

/// A sells `n` charges for 5 scrap out of one stack of `stock`; B has the scrap.
fn selling(stock: i32, n: i32) -> Market {
    let mut m = Market::new();
    let (vm, b) = (m.vm, m.b);
    let item = crate::item_create::create(m.s.w(), CHARGE, stock).unwrap();
    m.s.w().get_mut::<LootInventory>(vm).unwrap().0.insert(item).unwrap();
    m.add_order(1, (CHARGE, n), (SCRAP, 5));
    m.give(b, SCRAP, 25);
    m
}

#[test]
fn part_of_a_stack_arrives_with_its_held_entity_and_a_notice() {
    let mut m = selling(10, 3);
    let out = m.buy(2, 1);
    assert_eq!(notices(&out), [notice(3)]);
    let got = charges(&mut m);
    assert_eq!(got.iter().map(|i| i.amount).collect::<Vec<_>>(), [3]);
    let w = m.s.f.h.sim.world();
    let held = w.resource::<NetIndex>().0.get(&NetId(got[0].held_entity)).copied().expect("a held entity");
    assert_eq!(crate::entity::held::owner_player(w, held), Some(m.b));
    let vm = m.vm;
    let left = &m.s.w().get::<LootInventory>(vm).unwrap().0.items;
    let left = left.iter().find(|i| i.itemid == CHARGE).unwrap();
    assert_eq!(left.amount, 7);
    assert_ne!(left.held_entity, got[0].held_entity, "the shop's stack keeps its own");
}

#[test]
fn more_than_a_stack_arrives_in_stacks_each_with_its_own_held_entity() {
    let mut m = selling(25, 5);
    let out = m.buy(2, 5);
    assert_eq!(notices(&out), [notice(10), notice(10), notice(5)]);
    let got = charges(&mut m);
    let mut amounts: Vec<_> = got.iter().map(|i| i.amount).collect();
    amounts.sort_unstable();
    assert_eq!(amounts, [5, 10, 10]);
    let mut held: Vec<_> = got.iter().map(|i| i.held_entity).collect();
    held.sort_unstable();
    held.dedup();
    assert_eq!((held.len(), held.contains(&0)), (3, false));
}

#[test]
fn a_buyer_with_no_room_finds_the_goods_at_their_feet() {
    let mut m = selling(10, 3);
    let b = m.b;
    let room = |m: &mut Market| {
        let inv = m.s.w().get::<PlayerInventory>(b).unwrap();
        [crate::item::moves::MAIN, crate::item::moves::BELT].iter().any(|&c| !inv.containers.0[c].is_full())
    };
    while room(&mut m) {
        m.give(b, CUFFS, 1);
    }
    let out = m.buy(2, 1);
    assert_eq!(notices(&out), [""; 0]);
    assert_eq!(charges(&mut m).len(), 0);
    let w = m.s.w();
    let dropped: Vec<_> = w.query::<&WorldItem>().iter(w).filter(|i| i.0.itemid == CHARGE).map(|i| i.0.amount).collect();
    assert_eq!(dropped, [3]);
}
