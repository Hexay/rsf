//! `InvisibleVendingMachine.CheckSellOrderRefresh`: a `canRefreshOrders` shop (the water wells') draws new orders.

use std::collections::BTreeSet;

use rsf_deploy::vending::{Entry, EntryRandom, VendingOrders};

use super::held_tools::{GOODS, SCRAP};
use super::rentable_machine::Market;
use super::rentable_shop::{OPEN, Street};
use crate::deployable::display::vending::Vending;
use crate::deployable::display::vending_defs::{NpcDef, VendingDefs};
use crate::entity::Networkable;
use crate::loot::LootInventory;

fn entry(price: i32) -> Entry {
    Entry {
        sell_item: GOODS,
        sell_item_amount: 1,
        sell_item_as_bp: false,
        currency_item: SCRAP,
        currency_amount: price,
        currency_as_bp: false,
        max_stock: 2,
        refill_amount: 0,
        refill_delay: 1000.0,
        random: EntryRandom { weight: 1.0, ..Default::default() },
    }
}

/// A shop with twelve orders to draw from.
fn shop(can_refresh: bool) -> (Street, bevy_ecs::prelude::Entity) {
    let mut m = Market::new();
    let prefab = m.s.w().get::<Networkable>(m.vm).unwrap().prefab_id;
    let mut s = Street::new(300);
    let w = s.w();
    let orders = VendingOrders { orders: (1..=12).map(entry).collect(), ..Default::default() };
    let def = NpcDef { orders: Some(orders), refill_time: 1.0, block_refresh_on_load: can_refresh, ..Default::default() };
    w.get_resource_or_insert_with(VendingDefs::default).by_prefab.insert(prefab, def);
    let shop = s.shop;
    s.call(shop, OPEN);
    let vm = s.machine();
    s.f.wait(1.5);
    (s, vm)
}

fn seconds(s: &mut Street, n: usize) {
    for _ in 0..n {
        s.f.wait(1.0);
    }
}

/// Sells everything: no goods, no orders.
fn sell_out(s: &mut Street, vm: bevy_ecs::prelude::Entity) {
    let w = s.w();
    assert_eq!(w.get::<Vending>(vm).unwrap().m.orders.len(), 7, "the first draw");
    w.get_mut::<Vending>(vm).unwrap().m.orders.clear();
    w.get_mut::<LootInventory>(vm).unwrap().0.items.clear();
}

/// The distinct prices offered, the goods in stock.
fn offer(s: &mut Street, vm: bevy_ecs::prelude::Entity) -> (usize, i32) {
    let w = s.w();
    let prices: BTreeSet<i32> = w.get::<Vending>(vm).unwrap().m.orders.iter().map(|o| o.currency_amount_per_item).collect();
    (prices.len(), w.get::<LootInventory>(vm).unwrap().0.items.iter().map(|i| i.amount).sum())
}

#[test]
fn a_water_well_shop_draws_new_orders_when_its_time_is_up() {
    let (mut s, vm) = shop(true);
    let left = |s: &mut Street| {
        let now = crate::determinism::start::time(s.w());
        s.w().get::<Vending>(vm).unwrap().next_order_refresh - now
    };
    assert!((3590.0..=3600.0).contains(&left(&mut s)), "waterWellNpcSalesRefreshFrequency: an hour");
    for round in ["first", "second"] {
        sell_out(&mut s, vm);
        s.w().get_mut::<Vending>(vm).unwrap().next_order_refresh -= 3530.0;
        seconds(&mut s, 58);
        assert_eq!(offer(&mut s, vm), (0, 0), "{round}: not yet");
        seconds(&mut s, 45);
        assert_eq!(offer(&mut s, vm), (7, 14), "{round}: seven of twelve, two of each");
        assert!((3550.0..=3600.0).contains(&left(&mut s)), "{round}: the next in an hour");
        let gone = 3600.0 - left(&mut s);
        s.w().get_mut::<Vending>(vm).unwrap().next_order_refresh += gone;
    }
}

#[test]
fn another_shop_keeps_its_orders() {
    let (mut s, vm) = shop(false);
    sell_out(&mut s, vm);
    seconds(&mut s, 100);
    assert_eq!(offer(&mut s, vm), (0, 0));
}
