//! `MoveItem` at a `ShopFront` with both traders at it: whose items go where, and that none is lost,
//! doubled or handed over without a trade.

use bevy_ecs::prelude::Entity;

use super::base_harness::*;
use super::building_harness::*;
use super::loot_refused::{face_shop, opens, typed_box};
use super::privilege::entity;
use crate::deployable::display::shopfront::{Traders, complete_trade};
use crate::entity::inventory::PlayerInventory;
use crate::item::moves::{BELT, MAIN};
use crate::loot::panel::{Looting, RPC_OPEN_LOOT, clear};
use crate::loot::{CustomerInventory, LootInventory};

const VENDOR_SIDE: u64 = 9_000_001;
const CUSTOMER_SIDE: u64 = 9_000_002;
const VENDOR_ACCEPTED: i32 = 0x80;
const CUSTOMER_ACCEPTED: i32 = 0x400;

struct Shop {
    b: Builder,
    e: Entity,
    vendor: Entity,
    customer: Entity,
    wood: u64,
    stone: u64,
}

/// Player 1 (100 wood) is the vendor, player 2 (50 stones) the customer, both with the panel open.
fn shop() -> Shop {
    let (mut b, id) = typed_box(&["ShopFront"]);
    let (e, vendor) = (entity(&b, id).unwrap(), b.player());
    let w = b.h.sim.world_mut();
    let mut side = w.get::<LootInventory>(e).unwrap().0.clone();
    w.get_mut::<LootInventory>(e).unwrap().0.uid = VENDOR_SIDE;
    side.uid = CUSTOMER_SIDE;
    w.entity_mut(e).insert(CustomerInventory(side));
    let at = w.get::<crate::entity::Transform>(vendor).unwrap().position;
    let customer = second_player(&mut b, at);
    face_shop(b.h.sim.world_mut(), e, vendor, 180.0);
    assert!(opens(&mut b, id));
    face_shop(b.h.sim.world_mut(), e, vendor, 0.0);
    rpc_from(&mut b, 2, id, RPC_OPEN_LOOT, Vec::new());
    let t = *b.h.sim.world().get::<Traders>(e).unwrap();
    assert_eq!((t.vendor, t.customer), (Some(player_id(&b, 1)), Some(player_id(&b, 2))));
    assert_eq!(b.h.sim.world().get::<Looting>(customer).unwrap().source, Some(e));
    let (wood, stone) = (b.give_main("wood", 100), b.give_main("stones", 50));
    let w = b.h.sim.world_mut();
    let mine = w.get_mut::<PlayerInventory>(vendor).unwrap().containers.0[MAIN].remove(stone).unwrap();
    w.get_mut::<PlayerInventory>(customer).unwrap().containers.0[MAIN].insert(mine).unwrap();
    Shop { b, e, vendor, customer, wood, stone }
}

impl Shop {
    /// `(uid, amount)` on the vendor's side, on the customer's.
    fn sides(&self) -> [Vec<(u64, i32)>; 2] {
        let w = self.b.h.sim.world();
        [&w.get::<LootInventory>(self.e).unwrap().0, &w.get::<CustomerInventory>(self.e).unwrap().0].map(|c| c.items.iter().map(|i| (i.uid, i.amount)).collect())
    }

    /// `(uid, amount)` of `player`'s main container.
    fn main_of(&self, player: Entity) -> Vec<(u64, i32)> {
        let inv = self.b.h.sim.world().get::<PlayerInventory>(player).unwrap();
        inv.containers.0[MAIN].items.iter().map(|i| (i.uid, i.amount)).collect()
    }

    fn main_uid(&self, player: Entity) -> u64 {
        self.b.h.sim.world().get::<PlayerInventory>(player).unwrap().containers.0[MAIN].uid
    }

    fn accept(&mut self, flags: i32) {
        crate::base::flags::replace_local(self.b.h.sim.world_mut(), self.e, flags);
    }

    fn accepted(&self) -> i32 {
        crate::base::flags::get(self.b.h.sim.world(), self.e) & (VENDOR_ACCEPTED | CUSTOMER_ACCEPTED)
    }
}

#[test]
fn a_trader_puts_items_on_their_own_side_only() {
    let mut s = shop();
    move_item(&mut s.b, 2, s.stone, VENDOR_SIDE, -1, 0);
    assert_eq!(s.sides(), [vec![], vec![]], "the customer's stones on the vendor's side");
    assert_eq!(s.main_of(s.customer), [(s.stone, 50)]);
    move_item(&mut s.b, 1, s.wood, CUSTOMER_SIDE, -1, 0);
    assert_eq!(s.sides(), [vec![], vec![]]);
    move_item(&mut s.b, 2, s.stone, CUSTOMER_SIDE, -1, 0);
    move_item(&mut s.b, 1, s.wood, VENDOR_SIDE, -1, 0);
    assert_eq!(s.sides(), [vec![(s.wood, 100)], vec![(s.stone, 50)]]);
}

#[test]
fn without_a_named_container_the_item_goes_to_the_own_side() {
    let mut s = shop();
    move_item(&mut s.b, 2, s.stone, 0, -1, 0);
    assert_eq!(s.sides(), [vec![], vec![(s.stone, 50)]]);
}

#[test]
fn nobody_takes_from_the_other_side() {
    let mut s = shop();
    move_item(&mut s.b, 1, s.wood, 0, -1, 0);
    move_item(&mut s.b, 2, s.stone, 0, -1, 0);
    let (theirs, mine) = (s.main_uid(s.customer), s.main_uid(s.vendor));
    move_item(&mut s.b, 2, s.wood, theirs, -1, 0);
    move_item(&mut s.b, 1, s.stone, mine, -1, 0);
    assert_eq!(s.sides(), [vec![(s.wood, 100)], vec![(s.stone, 50)]]);
    move_item(&mut s.b, 2, s.stone, theirs, -1, 0);
    assert_eq!(s.sides(), [vec![(s.wood, 100)], vec![]], "the own one");
    assert_eq!(s.main_of(s.customer), [(s.stone, 50)]);
}

#[test]
fn a_part_of_a_stack_is_refused_and_goes_back() {
    let mut s = shop();
    let out = move_item(&mut s.b, 2, s.stone, CUSTOMER_SIDE, -1, 20);
    assert_eq!(s.sides(), [vec![], vec![]]);
    assert_eq!(s.main_of(s.customer), [(s.stone, 50)]);
    assert_eq!(container_updates(&out), 1, "split and put back: sent");
}

#[test]
fn a_swap_with_the_own_side_changes_nothing() {
    let mut s = shop();
    move_item(&mut s.b, 1, s.wood, VENDOR_SIDE, 0, 0);
    let other = s.b.give_main("stones", 5);
    move_item(&mut s.b, 1, other, VENDOR_SIDE, 0, 0);
    assert_eq!(s.sides()[0], [(s.wood, 100)]);
    assert!(s.main_of(s.vendor).contains(&(other, 5)));
}

#[test]
fn a_changed_side_ends_the_accepts() {
    let mut s = shop();
    s.accept(VENDOR_ACCEPTED);
    move_item(&mut s.b, 2, s.stone, CUSTOMER_SIDE, -1, 0);
    assert_eq!(s.accepted(), 0, "an item came");
    s.accept(VENDOR_ACCEPTED);
    let main = s.main_uid(s.customer);
    move_item(&mut s.b, 2, s.stone, main, -1, 0);
    assert_eq!(s.accepted(), 0, "an item left");
}

#[test]
fn a_trade_and_both_closes_leave_every_item_once() {
    let mut s = shop();
    move_item(&mut s.b, 1, s.wood, 0, -1, 0);
    move_item(&mut s.b, 2, s.stone, 0, -1, 0);
    s.accept(VENDOR_ACCEPTED | CUSTOMER_ACCEPTED);
    complete_trade(s.b.h.sim.world_mut(), s.e);
    let (vendor, customer) = (s.vendor, s.customer);
    clear(s.b.h.sim.world_mut(), vendor);
    clear(s.b.h.sim.world_mut(), customer);
    assert_eq!(s.sides(), [vec![], vec![]]);
    let has = |p: Entity, uid: u64| {
        let inv = s.b.h.sim.world().get::<PlayerInventory>(p).unwrap();
        [MAIN, BELT].iter().flat_map(|&c| &inv.containers.0[c].items).filter(|i| i.uid == uid).count()
    };
    assert_eq!([has(vendor, s.wood), has(vendor, s.stone)], [0, 1]);
    assert_eq!([has(customer, s.wood), has(customer, s.stone)], [1, 0]);
}

#[test]
fn closing_gives_each_trader_their_own_items() {
    let mut s = shop();
    move_item(&mut s.b, 1, s.wood, 0, -1, 0);
    move_item(&mut s.b, 2, s.stone, 0, -1, 0);
    let (vendor, customer) = (s.vendor, s.customer);
    clear(s.b.h.sim.world_mut(), customer);
    clear(s.b.h.sim.world_mut(), vendor);
    assert_eq!(s.sides(), [vec![], vec![]]);
    assert_eq!(s.main_of(customer), [(s.stone, 50)]);
    assert!(s.main_of(vendor).contains(&(s.wood, 100)));
}
