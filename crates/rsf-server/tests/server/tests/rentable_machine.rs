//! A rented shop's machine through the players' commands: its owner stocks it, prices the goods, names it and reads its
//! sales; another player buys; the payment stays in it.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::{Packet, Payload, RpcMessage};
use rsf_proto::{Limits, Message};
use rsf_proto::generated::protobuf::{VendingMachineLongTermStats, VendingMachinePurchaseHistoryMessage};

use super::car_lift_car::id;
use super::damage_fixture::player;
use super::harness::packets;
use super::held_tools::{GOODS, SCRAP, SULFUR};
use super::rentable_shop::{OPEN, Street};
use crate::building::pay::get_amount;
use crate::deployable::ctx;
use crate::deployable::display::vending::Vending;
use crate::deployable::rentable::vars;
use crate::entity::inventory::{PlayerInventory, UPDATED_ITEM_CONTAINER};
use crate::entity::{Transform, world_item::WorldItem};
use crate::item::moves::WEAR;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::net::NetCommand;
use crate::truth::StringPool;

pub(super) const STOCK: &str = "RentableShop.Server_OpenStoreInventory";
const ADMIN: &str = "RentableShop.Server_OpenVendingAdmin";
const ADD: &str = "RentableShopVendingMachine.RPC_AddSellOrderRelaxedDistance";
const DELETE: &str = "RentableShopVendingMachine.RPC_DeleteSellOrderDistanceCheckOnly";
const DELETE_ALL: &str = "RentableShopVendingMachine.RPC_DeleteAllSellOrdersDistanceCheckOnly";
const NAME: &str = "RentableShopVendingMachine.RPC_UpdateShopNameDistanceCheckOnly";
const BUY: &str = "RentableShopVendingMachine.RPC_BuyItem";
const PURCHASES: &str = "RentableShopVendingMachine.RPC_RequestPurchaseData";
const LONG_TERM: &str = "RentableShopVendingMachine.RPC_RequestLongTermData";
const REPLIES: [&str; 3] = ["CLIENT_OpenAdminMenu", "CL_ReceivePurchaseData", "CL_ReceiveLongTermData"];
const FIRST_REPLY: u32 = 7_100_001;

/// A's rented shop, B beside A.
pub(super) struct Market {
    pub s: Street,
    pub vm: Entity,
    pub b: Entity,
}

impl Market {
    pub fn new() -> Self {
        let mut s = Street::new(300);
        for (name, id) in REPLIES.iter().zip(FIRST_REPLY..) {
            s.w().resource_mut::<StringPool>().insert(name, id);
        }
        let shop = s.shop;
        s.call(shop, OPEN);
        let vm = s.machine();
        let b = player(&s.f.h, 2);
        s.f.wait(1.1);
        Self { s, vm, b }
    }

    /// `conn`'s RPC `key` on `target`, then 1.1 s (every command's own limit is one a second at most).
    pub fn rpc(&mut self, conn: u64, target: Entity, key: &str, args: Vec<u8>) -> Vec<Packet> {
        packets(&self.rpc_seen_by_all(conn, target, key, args), conn)
    }

    /// [`Self::rpc`], with what the others get.
    pub fn rpc_seen_by_all(&mut self, conn: u64, target: Entity, key: &str, args: Vec<u8>) -> Vec<NetCommand> {
        let decls = crate::rpc_surface::by_id();
        let name_id = *decls.iter().find(|(_, d)| d.iter().any(|d| d.key == key)).expect("a declared command").0;
        let entity = id(self.s.w(), target);
        let mut out = self.s.f.h.send(conn, RpcMessage { entity, name_id, args }.encode().unwrap());
        out.extend(self.s.f.wait(1.1));
        out
    }

    pub fn shop_rpc(&mut self, conn: u64, key: &str) -> Vec<Packet> {
        let shop = self.s.shop;
        self.rpc(conn, shop, key, Vec::new())
    }

    fn vm_rpc(&mut self, conn: u64, key: &str, args: &[i32]) -> Vec<Packet> {
        let vm = self.vm;
        self.rpc(conn, vm, key, args.iter().flat_map(|a| a.to_le_bytes()).collect())
    }

    /// `conn` buys the first order `n` times.
    pub fn buy(&mut self, conn: u64, n: i32) -> Vec<Packet> {
        self.vm_rpc(conn, BUY, &[0, n])
    }

    pub fn add_order(&mut self, conn: u64, sell: (i32, i32), cost: (i32, i32)) {
        let mut args: Vec<u8> = [sell.0, sell.1, cost.0, cost.1].iter().flat_map(|a| a.to_le_bytes()).collect();
        args.extend([0; 17]);
        let vm = self.vm;
        self.rpc(conn, vm, ADD, args);
    }

    pub fn give(&mut self, to: Entity, itemid: i32, amount: i32) -> u64 {
        let w = self.s.w();
        let item = crate::item_create::create(w, itemid, amount).unwrap();
        crate::gather::give::give_item(w, to, item, crate::gather::give::GiveReason::Generic);
        let inv = w.get::<PlayerInventory>(to).unwrap();
        inv.containers.0.iter().flat_map(|c| &c.items).find(|i| i.itemid == itemid).unwrap().uid
    }

    /// The client's MoveItem of the whole stack `uid` to the other side of `conn`'s open loot.
    pub fn deposit(&mut self, conn: u64, uid: u64) {
        self.move_item(conn, uid, 0);
    }

    pub fn move_item(&mut self, conn: u64, uid: u64, container: u64) {
        let me = player(&self.s.f.h, conn);
        let entity = id(self.s.w(), me);
        let args = [&uid.to_le_bytes()[..], &container.to_le_bytes(), &[u8::MAX], &0u32.to_le_bytes(), &0i32.to_le_bytes()].concat();
        self.s.f.h.send(conn, RpcMessage { entity, name_id: crate::entity::rpc_inventory::MOVE_ITEM, args }.encode().unwrap());
        self.s.f.h.advance(Duration::from_millis(300));
    }

    pub fn stock(&mut self) -> Vec<(i32, i32)> {
        let vm = self.vm;
        self.s.w().get::<LootInventory>(vm).unwrap().0.items.iter().map(|i| (i.itemid, i.amount)).collect()
    }

    pub fn looted_by(&mut self, p: Entity) -> Option<Entity> {
        self.s.w().get::<Looting>(p).and_then(|l| l.source)
    }

    pub fn orders(&mut self) -> Vec<(i32, i32, i32, i32)> {
        let vm = self.vm;
        let v = self.s.w().get::<Vending>(vm).unwrap();
        v.m.orders.iter().map(|o| (o.item_to_sell_id, o.item_to_sell_amount, o.currency_id, o.currency_amount_per_item)).collect()
    }

    fn name(&mut self) -> String {
        let vm = self.vm;
        self.s.w().get::<Vending>(vm).unwrap().m.shop_name.clone()
    }

    /// B owns the shop from here on.
    pub fn hand_to_b(&mut self) {
        let (shop, b) = (self.s.shop, self.b);
        let owner = ctx::userid(self.s.w(), b);
        vars::set_owner(self.s.w(), shop, owner);
    }

    /// The shop stocked with 200 goods, sold 100 for 5 `currency`.
    pub fn selling(&mut self, currency: i32) {
        let a = self.s.a;
        let uid = self.give(a, GOODS, 200);
        self.shop_rpc(1, STOCK);
        self.deposit(1, uid);
        self.add_order(1, (GOODS, 100), (currency, 5));
        assert_eq!(self.stock(), [(SCRAP, 120), (GOODS, 200)]);
        assert_eq!(self.orders(), [(GOODS, 100, currency, 5)]);
    }
}

fn reply(out: &[Packet], name: &str) -> Option<Vec<u8>> {
    let want = FIRST_REPLY + REPLIES.iter().position(|r| *r == name).unwrap() as u32;
    out.iter().find_map(|p| match p {
        Packet::RpcMessage(r) if r.name_id == want => Some(r.args.clone()),
        _ => None,
    })
}

#[test]
fn only_the_owner_opens_the_stock_and_fills_it() {
    let mut m = Market::new();
    let (a, b, vm) = (m.s.a, m.b, m.vm);
    let uid = m.give(a, GOODS, 200);
    m.shop_rpc(1, STOCK);
    assert_eq!(m.looted_by(a), Some(vm));
    m.deposit(1, uid);
    assert_eq!(m.stock(), [(SCRAP, 120), (GOODS, 200)], "the rent and the goods");
    // the machine refuses B by itself: only the keeper turning to them tells whether the shop let them through
    let keeper = vars::shopkeeper(m.s.f.h.sim.world(), m.s.shop).unwrap();
    let facing = |m: &mut Market| m.s.w().get::<Transform>(keeper).unwrap().rotation;
    let before = facing(&mut m);
    m.shop_rpc(2, STOCK);
    assert_eq!(m.looted_by(b), None, "B isn't the owner");
    assert_eq!(facing(&mut m), before, "the shop itself refuses B");
    m.hand_to_b();
    m.shop_rpc(2, STOCK);
    assert_eq!(m.looted_by(b), Some(vm), "B is the owner now");
}

#[test]
fn a_banned_item_stays_with_the_owner() {
    let mut m = Market::new();
    let a = m.s.a;
    let banned = m.give(a, SULFUR, 50);
    let goods = m.give(a, GOODS, 50);
    m.shop_rpc(1, STOCK);
    m.deposit(1, banned);
    assert_eq!(m.stock(), [(SCRAP, 120)]);
    assert_eq!(get_amount(m.s.w(), a, SULFUR), 50);
    m.deposit(1, goods);
    assert_eq!(m.stock(), [(SCRAP, 120), (GOODS, 50)]);
}

#[test]
fn only_the_owner_runs_the_orders_and_the_name() {
    let mut m = Market::new();
    let name = |s: &str| [&(s.len() as u32).to_le_bytes()[..], s.as_bytes()].concat();
    let vm = m.vm;
    assert!(reply(&m.shop_rpc(2, ADMIN), "CLIENT_OpenAdminMenu").is_none());
    m.add_order(2, (GOODS, 100), (SCRAP, 5));
    m.rpc(2, vm, NAME, name("Mine"));
    assert_eq!((m.orders().len(), m.name().as_str()), (0, "A Shop"), "B isn't the owner");

    assert!(reply(&m.shop_rpc(1, ADMIN), "CLIENT_OpenAdminMenu").is_some());
    m.add_order(1, (GOODS, 100), (SCRAP, 5));
    m.add_order(1, (GOODS, 50), (SCRAP, 3));
    m.rpc(1, vm, NAME, name("Woodshop"));
    assert_eq!(m.name(), "Woodshop");
    m.vm_rpc(1, DELETE, &[1]);
    assert_eq!(m.orders(), [(GOODS, 100, SCRAP, 5)]);
    m.vm_rpc(2, DELETE_ALL, &[]);
    assert_eq!(m.orders().len(), 1, "B isn't the owner");
    m.vm_rpc(1, DELETE_ALL, &[]);
    assert_eq!(m.orders(), []);

    m.hand_to_b();
    assert!(reply(&m.shop_rpc(2, ADMIN), "CLIENT_OpenAdminMenu").is_some());
    m.add_order(2, (GOODS, 100), (SCRAP, 5));
    m.rpc(2, vm, NAME, name("Mine"));
    assert_eq!((m.orders().len(), m.name().as_str()), (1, "Mine"));
}

#[test]
fn a_customer_buys_and_the_payment_is_the_owners() {
    let mut m = Market::new();
    m.selling(SCRAP);
    let b = m.b;
    m.vm_rpc(2, BUY, &[0, 1]);
    assert_eq!(get_amount(m.s.w(), b, GOODS), 0, "B has no scrap");
    m.give(b, SCRAP, 20);
    m.vm_rpc(2, BUY, &[0, 1]);
    assert_eq!((get_amount(m.s.w(), b, GOODS), get_amount(m.s.w(), b, SCRAP)), (100, 15));
    assert_eq!(m.stock(), [(SCRAP, 125), (GOODS, 100)]);

    assert!(reply(&m.vm_rpc(2, PURCHASES, &[0, 0]), "CL_ReceivePurchaseData").is_none(), "B isn't the owner");
    assert!(reply(&m.vm_rpc(2, LONG_TERM, &[]), "CL_ReceiveLongTermData").is_none(), "B isn't the owner");
    let sold = reply(&m.vm_rpc(1, PURCHASES, &[0, 0]), "CL_ReceivePurchaseData").expect("the purchases");
    let sold = VendingMachinePurchaseHistoryMessage::decode(&sold[4..], Limits::default()).unwrap();
    let rows: Vec<_> = sold.transactions.iter().map(|t| (t.item_id, t.amount, t.price_id, t.price)).collect();
    assert_eq!(rows, [(GOODS, 100, SCRAP, 5)]);
    let stats = reply(&m.vm_rpc(1, LONG_TERM, &[]), "CL_ReceiveLongTermData").expect("the statistics");
    let stats = VendingMachineLongTermStats::decode(&stats, Limits::default()).unwrap();
    assert_eq!((stats.number_of_purchases, stats.unique_customers, stats.best_customer), (1, 1, 1));
    m.hand_to_b();
    assert!(reply(&m.vm_rpc(2, PURCHASES, &[0, 0]), "CL_ReceivePurchaseData").is_some());
    assert!(reply(&m.vm_rpc(2, LONG_TERM, &[]), "CL_ReceiveLongTermData").is_some());
}

/// `FindItemsByItemID` looks at the worn items too; the one paid with is gone for who stands there.
#[test]
fn a_worn_item_pays() {
    let mut m = Market::new();
    m.selling(SCRAP);
    let (b, vm) = (m.b, m.vm);
    let w = m.s.w();
    let worn = crate::item_create::create(w, SCRAP, 5).unwrap();
    let mut inv = w.get_mut::<PlayerInventory>(b).unwrap();
    inv.containers.0[WEAR].insert(worn).unwrap();
    inv.next_update = Some(f32::MAX);
    let mut out = m.rpc_seen_by_all(2, vm, BUY, [0i32, 1].iter().flat_map(|a| a.to_le_bytes()).collect());
    out.extend(m.s.f.h.advance(Duration::from_millis(40)));
    assert_eq!((get_amount(m.s.w(), b, GOODS), m.stock()), (100, vec![(SCRAP, 125), (GOODS, 100)]));
    let of = id(m.s.w(), b);
    assert!(packets(&out, 1).iter().any(|p| matches!(p, Packet::RpcMessage(r) if r.entity == of && r.name_id == UPDATED_ITEM_CONTAINER)));
}

#[test]
fn a_payment_no_stack_takes_stays_as_its_own() {
    let mut m = Market::new();
    let b = m.b;
    m.add_order(1, (SCRAP, 10), (GOODS, 50));
    m.give(b, GOODS, 60);
    m.vm_rpc(2, BUY, &[0, 1]);
    assert_eq!((get_amount(m.s.w(), b, GOODS), get_amount(m.s.w(), b, SCRAP)), (10, 10));
    assert_eq!(m.stock(), [(SCRAP, 110), (GOODS, 50)]);
}

#[test]
fn a_payment_the_machine_refuses_drops_at_it() {
    let mut m = Market::new();
    m.selling(SULFUR);
    let (b, vm) = (m.b, m.vm);
    m.give(b, SULFUR, 5);
    m.vm_rpc(2, BUY, &[0, 1]);
    assert_eq!((get_amount(m.s.w(), b, GOODS), get_amount(m.s.w(), b, SULFUR)), (100, 0));
    assert_eq!(m.stock(), [(SCRAP, 120), (GOODS, 100)]);
    let w = m.s.w();
    let dropped: Vec<_> = w.query::<(Entity, &WorldItem)>().iter(w).filter(|(_, i)| i.0.itemid == SULFUR).map(|(e, i)| (e, i.0.amount)).collect();
    assert_eq!(dropped.iter().map(|d| d.1).collect::<Vec<_>>(), [5]);
    let at = |e| crate::entity::bounds::world_frame(w, e).0;
    let (item, machine) = (at(dropped[0].0), at(vm));
    assert_eq!((item.x, item.z), (machine.x, machine.z), "straight below its localDropPosition");
}
