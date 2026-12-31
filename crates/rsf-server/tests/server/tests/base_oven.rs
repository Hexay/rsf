//! Ovens: a furnace's slot rules, smelting metal ore with wood at vanilla's rates (0.5 s cook
//! steps; smeltSpeed 3 over one ore stack = 1.5 s of cook time a step against metal ore's 10 s;
//! wood 10 fuel burning 1000/200 × 0.5 = 2.5 a step; charcoal when Random > 0.25), turning off
//! without fuel, and a campfire cooking chicken from its startup wood.

use std::time::Duration;

use super::base_fixture::*;
use super::base_harness::*;
use super::building::id_of;
use super::building_harness::Builder;
use crate::base::flags::{ON, RESERVED10};
use crate::base::oven::SV_SWITCH;
use crate::entity::inventory::PlayerInventory;
use crate::item::Ownership;
use crate::loot::panel::RPC_OPEN_LOOT;
use crate::truth::{ItemDefinition, ItemDefinitions};

const WOOD: i32 = -151_838_493;

fn oven_items(b: &Builder, id: u64) -> crate::item::ItemContainer {
    let e = super::privilege::entity(b, id).unwrap();
    b.h.sim.world().get::<crate::loot::LootInventory>(e).unwrap().0.clone()
}

fn amount(c: &crate::item::ItemContainer, itemid: i32) -> i32 {
    c.items.iter().filter(|i| i.itemid == itemid).map(|i| i.amount).sum()
}

/// Frames of 100 ms for `ms`.
fn run(b: &mut Builder, ms: u64) {
    for _ in 0..ms / 100 {
        b.h.advance(Duration::from_millis(100));
    }
}

#[test]
fn a_furnace_smelts_ore_at_vanillas_rate_and_stops_without_fuel() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let wood = b.give_main("wood", 20);
    let ore = b.give_main("metal.ore", 10);
    let frags = b.give_main("metal.fragments", 5);
    let (fu, _) = deploy(&mut b, &f, "furnace", FURNACE, origin_offset());
    let id = id_of(&fu);
    assert_eq!(fu.base_oven.as_deref().map(|o| o.cook_speed), Some(3.0));
    let ps = rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    let uid = last_loot(&ps, &b).unwrap().containers[0].uid.0;
    assert_eq!(last_loot(&ps, &b).unwrap().containers[0].slots, 6, "1 fuel + 2 input + 3 output");
    move_item(&mut b, 1, wood, uid, -1, 20);
    move_item(&mut b, 1, ore, uid, -1, 10);
    move_item(&mut b, 1, frags, uid, 3, 5);
    let out = move_item(&mut b, 1, frags, uid, 3, 2);
    assert_eq!(container_updates(&out), 1, "a refused part was split off and put back");
    let c = oven_items(&b, id);
    let slot = |id: i32| c.items.iter().find(|i| i.itemid == id).map(|i| i.position);
    assert_eq!((slot(WOOD), slot(METAL_ORE)), (Some(0), Some(1)), "fuel 0, input 1");
    assert_eq!(amount(&c, METAL_FRAGMENTS), 0, "an output is refused from a player");
    assert_eq!(b.amount(METAL_FRAGMENTS), 5);

    let mut on = 1u8.to_le_bytes().to_vec();
    on.truncate(1);
    rpc(&mut b, id, SV_SWITCH, on);
    assert_eq!(world_flags(&b, id) & (ON | RESERVED10), ON | RESERVED10, "on and cooking");
    // Step k runs at the first frame more than 0.5 s past step k−1's slot (+0.5k s, or one
    // 100 ms frame later when f32 time makes the gap exactly 0.5); the switch's RPC already
    // advanced 0.2 s. Step 7 completes the first ore: 7 × 1.5 = 10.5 ≥ 10.
    run(&mut b, 3100);
    let c = oven_items(&b, id);
    assert_eq!((amount(&c, METAL_FRAGMENTS), amount(&c, METAL_ORE)), (0, 10));
    assert_eq!(amount(&c, WOOD), 19, "step 4 burnt one wood");
    run(&mut b, 400);
    let c = oven_items(&b, id);
    assert_eq!((amount(&c, METAL_FRAGMENTS), amount(&c, METAL_ORE)), (1, 9));
    let ore_item = c.items.iter().find(|i| i.itemid == METAL_ORE).unwrap();
    assert_eq!(ore_item.cook_time, 9.5, "the overflow carries: 10 − 0.5");
    assert_eq!(c.temperature, 1000.0);
    // 67 steps cook all ten (100.5 s of cook time); wood lasts 80 steps (one per 4).
    // Step 80 removes the last wood; it stays findable until the 1 s heartbeat's DoRemoves, then
    // the next step finds none.
    run(&mut b, 38_500);
    let c = oven_items(&b, id);
    assert_eq!((amount(&c, METAL_FRAGMENTS), amount(&c, METAL_ORE), amount(&c, WOOD)), (10, 0, 0));
    let charcoal = amount(&c, CHARCOAL);
    assert!((5..=20).contains(&charcoal), "one roll per wood at 75 %: {charcoal}");
    assert_eq!(world_flags(&b, id) & ON, 0, "no fuel: StopCooking");
    assert_eq!(c.temperature, 15.0);
    assert!(c.items.iter().all(|i| i.flags & (crate::base::oven::ITEM_ON_FIRE | crate::base::oven::ITEM_COOKING) == 0));
}

#[test]
fn a_part_put_in_an_oven_takes_its_share_of_the_ownership_along() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let ore = b.give_main("metal.ore", 2);
    let (fu, _) = deploy(&mut b, &f, "furnace", FURNACE, origin_offset());
    let id = id_of(&fu);
    let ps = rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    let uid = last_loot(&ps, &b).unwrap().containers[0].uid.0;
    let share = |amount| Some(vec![Ownership { username: Some("a".into()), reason: Some("b".into()), amount }]);
    let player = b.player();
    let w = b.h.sim.world_mut();
    // an item tracks its owners only when it does not stack
    let defs: Vec<_> = w.resource::<ItemDefinitions>().iter().cloned().map(|d| ItemDefinition { stackable: if d.itemid == METAL_ORE { 1 } else { d.stackable }, ..d }).collect();
    w.insert_resource(ItemDefinitions::new(defs));
    let mut inv = w.get_mut::<PlayerInventory>(player).unwrap();
    let (c, i) = inv.containers.find(ore).unwrap();
    inv.containers.0[c].items[i].ownership = share(2);
    move_item(&mut b, 1, ore, uid, -1, 1);
    let c = oven_items(&b, id);
    let placed = c.items.iter().find(|i| i.itemid == METAL_ORE).unwrap();
    let kept = b.h.sim.world().get::<PlayerInventory>(player).unwrap().containers.item(ore).unwrap();
    assert_eq!([(placed.amount, &placed.ownership), (kept.amount, &kept.ownership)], [(1, &share(1)), (1, &share(1))]);
}

#[test]
fn a_campfire_cooks_chicken_on_its_startup_wood() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let chicken = b.give_main("chicken.raw", 1);
    let (cf, _) = deploy(&mut b, &f, "campfire", CAMPFIRE, origin_offset());
    let id = id_of(&cf);
    let c = oven_items(&b, id);
    assert_eq!((c.capacity, amount(&c, WOOD)), (4, 50), "1 + 1 + 2 slots, 50 startup wood");
    let ps = rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    let uid = last_loot(&ps, &b).unwrap().containers[0].uid.0;
    move_item(&mut b, 1, chicken, uid, -1, 1);
    let heat = |b: &Builder| {
        let e = super::privilege::entity(b, id).unwrap();
        *b.h.sim.world().get::<crate::metabolism::environment::TemperatureTrigger>(e).unwrap()
    };
    assert_eq!((heat(&b).temperature, heat(&b).trigger_size, heat(&b).on), (45.0, 2.5, false));
    rpc(&mut b, id, SV_SWITCH, vec![1]);
    assert!(heat(&b).on, "lit: the heat source is on");
    // smeltSpeed 2: 1 s of cook time a step against raw chicken's 30 s.
    run(&mut b, 14_600);
    let defs = b.h.sim.world().resource::<crate::truth::ItemDefinitions>();
    let cooked = defs.by_name("chicken.cooked").unwrap().itemid;
    let raw = defs.by_name("chicken.raw").unwrap().itemid;
    let c = oven_items(&b, id);
    assert_eq!((amount(&c, raw), amount(&c, cooked)), (1, 0), "29 steps");
    run(&mut b, 400);
    let c = oven_items(&b, id);
    assert_eq!((amount(&c, raw), amount(&c, cooked)), (0, 1));
    let slot = c.items.iter().find(|i| i.itemid == cooked).unwrap().position;
    assert!(slot >= 2, "the cooked meat goes to an output slot: {slot}");
}
