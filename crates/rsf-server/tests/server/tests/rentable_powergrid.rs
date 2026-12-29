//! Food in a rented shop: cooled while the powergrid runs, not without it or with `powergrid.enabled` off.

use super::held_tools::FISH;
use super::rentable_close::admin;
use super::rentable_machine::{Market, STOCK};
use crate::clocks::refrigeration::IN_REFRIGERATED_CONTAINER;
use crate::io::grid::Grid;
use crate::loot::LootInventory;

/// The fish's seconds left to spoil, and whether it lies cold.
fn fish(m: &mut Market) -> (f32, bool) {
    let vm = m.vm;
    let inv = m.s.w().get::<LootInventory>(vm).unwrap();
    let fish = inv.0.items.iter().find(|i| i.itemid == FISH).expect("stocked");
    (fish.instance_data.as_ref().unwrap().data_float, fish.has_flag(IN_REFRIGERATED_CONTAINER))
}

/// What a minute costs the fish.
fn lost(m: &mut Market, cooled: bool) -> f32 {
    m.s.f.wait(2.0);
    let before = fish(m).0;
    m.s.f.wait(60.0);
    let (left, flag) = fish(m);
    assert_eq!(flag, cooled);
    before - left
}

/// The window cuts the spoiling queue's steps, so its two ends can differ by one of them.
fn times(a: f32, b: f32) -> i32 {
    (a / b).round() as i32
}

#[test]
fn the_powergrid_cools_the_shops_food_until_it_is_switched_off() {
    let mut m = Market::new();
    let vm = m.vm;
    assert!(crate::io::node_id(m.s.w(), vm).is_some(), "a machine is a ContainerIOEntity");
    let a = m.s.a;
    let uid = m.give(a, FISH, 10);
    m.shop_rpc(1, STOCK);
    m.deposit(1, uid);
    let warm = lost(&mut m, false);
    m.s.w().get_resource_or_insert_with(Grid::default);
    crate::io::grid_queue::run_stage_queue(m.s.w(), 1);
    let cool = lost(&mut m, true);
    assert_eq!(times(warm, cool), 10, "{warm} {cool}");
    admin(&mut m, "powergrid.enabled false");
    let off = lost(&mut m, false);
    assert_eq!(times(warm, off), 1, "the machine still has its cooled flag: {warm} {off}");
}
