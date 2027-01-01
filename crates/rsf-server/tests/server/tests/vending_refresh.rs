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
use crate::rand::{Draws, UnityRandom};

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

/// A shop with twelve orders to draw from, its first drawn.
fn shop(can_refresh: bool) -> (Street, bevy_ecs::prelude::Entity) {
    let (mut s, vm) = opened(can_refresh);
    s.f.wait(1.5);
    (s, vm)
}

/// [`shop`] as it opens, a second before its machine draws.
fn opened(can_refresh: bool) -> (Street, bevy_ecs::prelude::Entity) {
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
    (s, vm)
}

/// The prices of the seven of twelve equal orders `GetRandomEntries` takes from `r` on.
fn drawn(r: &mut UnityRandom) -> Vec<i32> {
    let mut left: Vec<i32> = (1..=12).collect();
    (0..7).map(|_| left.remove(r.range(0.0, left.len() as f32) as usize)).collect()
}

/// A replayed window: the recorded call of this machine, not the one of a machine ours lacks.
#[test]
fn a_new_shop_draws_from_its_own_recorded_install() {
    let (mut s, vm) = opened(true);
    let site = "NPCVendingMachine.InstallFromVendingOrders";
    let id = s.w().get::<Networkable>(vm).unwrap().id.0;
    let call = |seed: i32| {
        let mut r = UnityRandom::init_state(seed);
        let s0 = r.s;
        let prices = drawn(&mut r);
        let [[a, b, c, d], [e, f, g, h]] = [s0, r.s];
        (prices, [a, b, c, d, e, f, g, h])
    };
    let ((others, other), (want, own)) = (call(5), call(6));
    assert_ne!(others, want);
    s.w().insert_resource(Draws::tagged([(site.to_owned(), vec![other, own])].into(), &[(site.to_owned(), vec![id + 1000, id])].into()));
    s.f.wait(1.5);
    let prices: Vec<i32> = s.w().get::<Vending>(vm).unwrap().m.orders.iter().map(|o| o.currency_amount_per_item).collect();
    assert_eq!(prices, want);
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
