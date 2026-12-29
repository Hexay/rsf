//! Breaking into a rented shop with a master key through the players' commands: what it takes, what it opens, its end.
//! B owns the shop here, A is the thief.

use rsf_net::Packet;

use super::building_harness::{commands, snapshot};
use super::damage_fixture::A_ROCK;
use super::held_tools::{GOODS, KEY, SCRAP};
use super::rentable_machine::{Market, STOCK};
use super::rentable_shop::{OPEN, SHOP};
use crate::building::pay::get_amount;
use crate::entity::inventory::PlayerInventory;
use crate::item::moves::BELT;

const BREAK_IN: &str = "RentableShop.BreakIn";
const CLOSE: &str = "RentableShop.Server_CloseStore";
const START: i32 = 1;
const CANCEL: i32 = 2;
const COMPLETE: i32 = 3;
/// Past `apartment.breakinseconds` (30) * 0.9 with the 1.1 s each command takes.
const LONG_ENOUGH: f32 = 26.5;

/// B's shop with 200 goods and A's scrap; A holds the first of two master keys.
fn robbery() -> Market {
    let mut m = Market::new();
    m.selling(SCRAP);
    m.hand_to_b();
    let a = m.s.a;
    crate::entity::player_lookup::end_looting(m.s.w(), a);
    take_keys(&mut m, 2);
    m
}

/// A gets `n` master keys and holds them.
fn take_keys(m: &mut Market, n: i32) {
    let a = m.s.a;
    let key = m.give(a, KEY, n);
    let belt = m.s.w().get::<PlayerInventory>(a).unwrap().containers.0[BELT].uid;
    m.move_item(1, key, belt);
    hold(m, key);
}

fn hold(m: &mut Market, uid: u64) {
    m.s.f.a_item = uid;
    m.s.f.wait(0.2);
}

fn progress(m: &mut Market, state: i32) -> Vec<Packet> {
    let shop = m.s.shop;
    m.rpc(1, shop, BREAK_IN, state.to_le_bytes().to_vec())
}

fn break_in(m: &mut Market) -> Vec<Packet> {
    progress(m, START);
    m.s.f.wait(LONG_ENOUGH);
    progress(m, COMPLETE)
}

fn toasted(out: &[Packet], token: &str) -> bool {
    commands(out).iter().any(|c| c.contains("showtoast") && c.contains(token))
}

fn keys(m: &mut Market) -> i32 {
    let a = m.s.a;
    get_amount(m.s.w(), a, KEY)
}

/// Whether A gets the shop's stock open.
fn stock_opens(m: &mut Market) -> bool {
    m.shop_rpc(1, STOCK);
    let a = m.s.a;
    m.looted_by(a) == Some(m.vm)
}

fn goods_uid(m: &mut Market) -> u64 {
    let vm = m.vm;
    let inv = m.s.w().get::<crate::loot::LootInventory>(vm).unwrap();
    inv.0.items.iter().find(|i| i.itemid == GOODS).unwrap().uid
}

#[test]
fn a_master_key_opens_a_strangers_stock_to_the_thief() {
    let mut m = robbery();
    let a = m.s.a;
    assert!(!stock_opens(&mut m), "a stranger");
    let out = break_in(&mut m);
    assert!(toasted(&out, "vm_breakin_success"), "{:?}", commands(&out));
    assert_eq!(keys(&mut m), 1, "one key used");
    assert!(stock_opens(&mut m));
    let uid = goods_uid(&mut m);
    m.deposit(1, uid);
    assert_eq!(get_amount(m.s.w(), a, GOODS), 200);
    assert_eq!(m.stock(), [(SCRAP, 120)]);
    m.add_order(1, (SCRAP, 1), (GOODS, 1));
    assert_eq!(m.orders().len(), 1, "a thief sets no prices");
}

#[test]
fn a_break_in_needs_its_whole_time_and_the_key_in_hand() {
    let mut m = robbery();
    let key = m.s.f.a_item;
    progress(&mut m, COMPLETE);
    assert_eq!((keys(&mut m), stock_opens(&mut m)), (2, false), "never started");
    progress(&mut m, START);
    m.s.f.wait(20.0);
    progress(&mut m, COMPLETE);
    assert_eq!((keys(&mut m), stock_opens(&mut m)), (2, false), "too soon");
    m.s.f.wait(10.0);
    progress(&mut m, COMPLETE);
    assert_eq!((keys(&mut m), stock_opens(&mut m)), (2, false), "the early end spent the start");
    progress(&mut m, START);
    progress(&mut m, CANCEL);
    m.s.f.wait(LONG_ENOUGH);
    progress(&mut m, COMPLETE);
    assert_eq!((keys(&mut m), stock_opens(&mut m)), (2, false), "cancelled");
    hold(&mut m, A_ROCK);
    break_in(&mut m);
    assert_eq!((keys(&mut m), stock_opens(&mut m)), (2, false), "a rock is no key");
    hold(&mut m, key);
    break_in(&mut m);
    assert_eq!((keys(&mut m), stock_opens(&mut m)), (1, true));
}

#[test]
fn the_owner_and_an_empty_shop_only_get_a_toast() {
    let mut m = Market::new();
    let a = m.s.a;
    take_keys(&mut m, 1);
    assert!(toasted(&break_in(&mut m), "vm_breakin_already_authed"));
    assert!(stock_opens(&mut m));
    let vm = m.vm;
    let rent = m.s.w().get::<crate::loot::LootInventory>(vm).unwrap().0.items[0].uid;
    m.deposit(1, rent);
    assert_eq!(m.stock(), []);
    crate::entity::player_lookup::end_looting(m.s.w(), a);
    assert!(toasted(&break_in(&mut m), "vm_breakin_unoccupied"));
    assert_eq!(keys(&mut m), 1);
}

#[test]
fn only_the_thief_is_told_and_only_while_it_lasts() {
    let mut m = robbery();
    let flagged = |out: &[Packet]| snapshot(out, SHOP).map(|e| e.rentable_shop.unwrap().is_local_player_intruder);
    progress(&mut m, START);
    m.s.f.wait(LONG_ENOUGH);
    let shop = m.s.shop;
    let out = m.rpc_seen_by_all(1, shop, BREAK_IN, COMPLETE.to_le_bytes().to_vec());
    let seen = |c| flagged(&super::harness::packets(&out, c));
    assert_eq!((seen(1), seen(2)), (Some(true), Some(false)));
    assert!(stock_opens(&mut m));
    m.s.f.wait(296.0);
    let a = m.s.a;
    assert_eq!(m.looted_by(a), Some(m.vm), "not over yet");
    m.s.f.wait(3.0);
    assert_eq!(m.looted_by(a), None, "thrown out");
    assert_eq!(flagged(&super::harness::packets(&m.s.f.h.advance_updates(), 1)), Some(false));
    assert!(!stock_opens(&mut m));
}

#[test]
fn a_thief_asking_in_the_last_half_second_keeps_the_panel() {
    let mut m = robbery();
    break_in(&mut m);
    assert!(stock_opens(&mut m));
    m.s.f.wait(298.0);
    let a = m.s.a;
    m.shop_rpc(1, STOCK);
    m.s.f.wait(1.0);
    assert_eq!(m.looted_by(a), Some(m.vm), "IsIntruder forgot them before ClearIntruder looked");
    let uid = goods_uid(&mut m);
    m.deposit(1, uid);
    assert_eq!(get_amount(m.s.w(), a, GOODS), 0, "but nothing comes out");
}

#[test]
fn a_reopened_shop_knows_no_thieves() {
    let mut m = robbery();
    let b = m.b;
    break_in(&mut m);
    assert!(stock_opens(&mut m));
    m.shop_rpc(2, CLOSE);
    m.give(b, SCRAP, 300);
    m.shop_rpc(2, OPEN);
    m.vm = m.s.machine();
    assert!(!stock_opens(&mut m));
}
