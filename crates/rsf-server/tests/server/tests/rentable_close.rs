//! A rented shop's end through the players' commands: its owner closes it, the rent runs out, another player takes it
//! over; the stock and takings go to the past owner's keep and back to them.

use bevy_ecs::prelude::*;
use rsf_net::{ConsoleCommandC2S, Packet, Payload};

use super::damage_fixture::player;
use super::harness::packets;
use super::held_tools::{GOODS, SCRAP};
use super::rentable_machine::Market;
use super::rentable_shop::{OPEN, SHOP};
use crate::base::flags::ON;
use crate::building::pay::get_amount;
use crate::conn::convars::ConsoleVars;
use crate::conn::{Connection, Connections};
use crate::deployable::ctx;
use crate::deployable::rentable::{RentableShop, vars};
use crate::deployable::signs::access;
use crate::entity::player::{Player, flags};
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::math::Vec3;
use crate::net::ConnId;
use crate::npc::shopkeeper::VendingRef;
use crate::persist::load::SavedRecord;

const CLOSE: &str = "RentableShop.Server_CloseStore";
const RETRIEVE: &str = "RentableShop.Server_RetrieveAllStoredItems";
const RENT_TICK: &str = "rentableshop.processrenttick";
const NO_PROTECTION: &str = "rentableshop.protectionfromtakeoverhours 0";

const VARS: &str = r#"[
 {"fullName":"rentableshop.protectionfromtakeoverhours","current":"6","type":"Single","flags":["ServerAdmin"],"variable":true},
 {"fullName":"rentableshop.additionalchecktimehoursdebug","current":"0","type":"Int32","flags":["ServerAdmin"],"variable":true},
 {"fullName":"powergrid.enabled","current":"True","type":"Boolean","flags":["ServerAdmin"],"variable":true}]"#;

/// A's console line, A being a moderator.
pub(super) fn admin(m: &mut Market, line: &str) -> Vec<Packet> {
    let a = m.s.a;
    let w = m.s.w();
    if w.get_resource::<ConsoleVars>().is_none_or(|v| v.get("rentableshop.protectionfromtakeoverhours").is_none()) {
        w.insert_resource(ConsoleVars::from_json(VARS).unwrap());
    }
    let conn = w.resource::<Connections>().0[&ConnId(1)];
    w.get_mut::<Connection>(conn).unwrap().auth_level = 1;
    w.get_mut::<Player>(a).unwrap().flags |= flags::IS_ADMIN;
    let mut out = m.s.f.h.send(1, ConsoleCommandC2S(line.into()).encode().unwrap());
    out.extend(m.s.f.wait(0.2));
    packets(&out, 1)
}

fn closed_toast(out: &[Packet]) -> bool {
    out.iter().any(|p| matches!(p, Packet::ConsoleCommandS2C(c) if format!("{c:?}").contains("rentable_shop_closed")))
}

fn has(m: &mut Market, p: Entity, itemid: i32) -> i32 {
    get_amount(m.s.w(), p, itemid)
}

/// What the shop keeps for past owners.
fn kept(m: &mut Market) -> Vec<(u64, Vec<(i32, i32)>)> {
    let shop = m.s.shop;
    let s = m.s.w().get::<RentableShop>(shop).unwrap();
    s.saved.iter().map(|(&id, k)| (id, k.items.items.iter().map(|i| (i.itemid, i.amount)).collect())).collect()
}

fn assert_free(m: &mut Market) {
    let (shop, sign, vm) = (m.s.shop, m.s.sign, m.vm);
    let w = m.s.w();
    assert!(!ctx::has(w, shop, ON));
    assert!(w.get_entity(vm).is_err(), "the machine is gone");
    assert_eq!(w.query::<&VendingRef>().iter(w).count(), 0, "the keeper is gone");
    assert_eq!((vars::machine(w, shop), vars::shopkeeper(w, shop), vars::owner(w, shop)), (None, None, 0));
    assert_eq!(access::owner(w, sign), 0);
    assert_eq!(vars::rent_multiplier(w, shop), 1.0);
}

#[test]
fn the_owner_closes_the_shop_and_gets_stock_and_scrap_back() {
    let mut m = Market::new();
    let (a, shop) = (m.s.a, m.s.shop);
    m.selling(SCRAP);
    m.shop_rpc(2, CLOSE);
    assert!(ctx::has(m.s.w(), shop, ON), "B is not the owner");
    let out = m.shop_rpc(1, CLOSE);
    assert_free(&mut m);
    assert_eq!((has(&mut m, a, GOODS), has(&mut m, a, SCRAP)), (200, 200));
    assert!(kept(&mut m).is_empty());
    assert!(!closed_toast(&out), "their own doing");
}

#[test]
fn the_rent_is_paid_from_the_machine_until_it_runs_out_and_the_shop_closes() {
    let mut m = Market::new();
    let (a, shop) = (m.s.a, m.s.shop);
    let me = ctx::userid(m.s.w(), a);
    m.selling(SCRAP);
    m.s.f.wait(61.0);
    let due = m.s.w().get::<RentableShop>(shop).unwrap().next_rent_due;
    assert!((3535.0..3545.0).contains(&due), "a minute off the hour: {due}");
    admin(&mut m, RENT_TICK);
    assert_eq!(m.stock(), [(SCRAP, 110), (GOODS, 200)]);
    for _ in 0..11 {
        assert!(!closed_toast(&admin(&mut m, RENT_TICK)));
    }
    assert_eq!(m.stock(), [(SCRAP, 0), (GOODS, 200)], "used up, listed until DoRemoves");
    let out = admin(&mut m, RENT_TICK);
    assert!(closed_toast(&out), "{out:?}");
    assert_free(&mut m);
    assert_eq!(kept(&mut m), [(me, vec![(GOODS, 200)])]);
    m.shop_rpc(2, RETRIEVE);
    assert_eq!(kept(&mut m).len(), 1, "B has nothing there");
    m.shop_rpc(1, RETRIEVE);
    assert_eq!(has(&mut m, a, GOODS), 200);
    assert!(kept(&mut m).is_empty());
}

#[test]
fn a_takeover_costs_double_and_keeps_the_old_owners_goods() {
    let mut m = Market::new();
    let (a, b, shop) = (m.s.a, m.b, m.s.shop);
    let (me, other) = (ctx::userid(m.s.w(), a), ctx::userid(m.s.w(), b));
    m.selling(SCRAP);
    m.give(b, SCRAP, 1000);
    m.shop_rpc(2, OPEN);
    assert_eq!(vars::owner(m.s.w(), shop), me, "protected for its first hours");
    admin(&mut m, NO_PROTECTION);
    m.shop_rpc(2, OPEN);
    assert_eq!(vars::owner(m.s.w(), shop), other);
    assert_eq!(vars::rent_multiplier(m.s.w(), shop), 2.0);
    assert_eq!(has(&mut m, b, SCRAP), 560, "twice 100 and twice 120");
    assert_ne!(m.s.machine(), m.vm);
    m.vm = m.s.machine();
    assert_eq!(m.stock(), [(SCRAP, 240)]);
    assert_eq!(kept(&mut m), [(me, vec![(GOODS, 200), (SCRAP, 120)])]);
    m.shop_rpc(1, RETRIEVE);
    assert_eq!((has(&mut m, a, GOODS), has(&mut m, a, SCRAP)), (200, 200));
    admin(&mut m, RENT_TICK);
    assert_eq!(m.stock(), [(SCRAP, 220)], "the rent is double too");
}

#[test]
fn only_the_past_owner_is_told_of_kept_goods() {
    let mut m = Market::new();
    let (b, shop) = (m.b, m.s.shop);
    m.selling(SCRAP);
    m.give(b, SCRAP, 1000);
    admin(&mut m, NO_PROTECTION);
    let out = m.rpc_seen_by_all(2, shop, OPEN, Vec::new());
    let told = |conn| {
        let last = packets(&out, conn).into_iter().rev().find_map(|p| match p {
            Packet::Entities(e) => e.entity.rentable_shop,
            _ => None,
        });
        last.map(|s| s.has_stored_items)
    };
    assert_eq!((told(1), told(2)), (Some(true), Some(false)));
}

#[test]
fn kept_goods_come_back_from_the_save_and_go_when_too_old() {
    let mut m = Market::new();
    let (shop, p) = (m.s.shop, m.s.f.a_pos);
    m.selling(SCRAP);
    admin(&mut m, NO_PROTECTION);
    let b = m.b;
    m.give(b, SCRAP, 1000);
    m.shop_rpc(2, OPEN);
    let before = kept(&mut m);
    assert_eq!(before.len(), 1);
    let w = m.s.w();
    let mut msg = w.get::<Restored>(shop).unwrap().0.clone();
    crate::deployable::save(w, shop, SaveInfo::disk(0.0, 0), &mut msg);
    let copy = crate::entity::spawn::spawn_prefab(w, SHOP, Vec3::new(p.x + 1.0, p.y, p.z), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    w.entity_mut(copy).insert((Restored(msg.clone()), SavedRecord(Box::new(msg))));
    w.insert_resource(crate::stability::LoadingSave);
    crate::lifecycle::server_init(w, copy);
    w.remove_resource::<crate::stability::LoadingSave>();
    m.s.shop = copy;
    assert_eq!(kept(&mut m), before);
    m.s.shop = shop;
    m.s.f.wait(61.0);
    assert_eq!(kept(&mut m), before, "a day is not over");
    admin(&mut m, "rentableshop.additionalchecktimehoursdebug 25");
    m.s.f.wait(71.0);
    assert!(kept(&mut m).is_empty());
}

/// ItemModFoodSpoiling.OnParentChanged: the machine on the grid cools its food, the shop's keep doesn't.
#[test]
fn food_kept_for_a_past_owner_is_no_longer_refrigerated() {
    use crate::clocks::refrigeration::{IN_REFRIGERATED_CONTAINER, REFRIGERATED};
    use crate::truth::{ItemDefinitions, Prefabs};
    let mut m = Market::new();
    m.selling(SCRAP);
    let (shop, vm) = (m.s.shop, m.vm);
    let w = m.s.w();
    let def = |id, name, parts| serde_json::json!({"itemid": id, "shortname": name, "stackable": 1000, "flags": "0", "itemType": "Generic", "components": parts});
    let food = serde_json::json!([{"$type": "ItemModFoodSpoiling", "TotalSpoilTimeHours": 48.0}]);
    let defs = serde_json::json!([def(GOODS, "goods", food), def(SCRAP, "scrap", serde_json::json!([]))]);
    let defs = ItemDefinitions::from_json(&defs.to_string(), w.resource::<Prefabs>(), &Default::default()).unwrap();
    w.insert_resource(defs);
    let mut stock = w.get_mut::<crate::loot::LootInventory>(vm).unwrap();
    stock.0.items.retain(|i| i.itemid == GOODS);
    stock.0.items[0].flags |= REFRIGERATED | IN_REFRIGERATED_CONTAINER;
    crate::deployable::rentable::stored::save_contents_of_vending_machine_to_reclaim(w, shop, vm);
    let s = w.get::<RentableShop>(shop).unwrap();
    let flags: Vec<i32> = s.saved.iter().flat_map(|(_, k)| k.items.items.iter().map(|i| i.flags)).collect();
    assert_eq!(flags, [0]);
}

#[test]
fn an_absent_owner_is_told_on_their_return() {
    let mut m = Market::new();
    let a = m.s.a;
    let me = ctx::userid(m.s.w(), a);
    admin(&mut m, NO_PROTECTION);
    let b = m.b;
    m.give(b, SCRAP, 1000);
    m.s.f.h.disconnect(1);
    m.shop_rpc(2, OPEN);
    let out = m.s.f.h.join(3, me);
    assert!(!closed_toast(&packets(&out, 3)));
    let out = m.s.f.wait(3.0);
    assert!(closed_toast(&packets(&out, 3)));
    assert_ne!(player(&m.s.f.h, 3), b);
}
