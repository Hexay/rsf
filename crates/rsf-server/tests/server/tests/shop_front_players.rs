//! `ShopFront.PlayerOpenLoot` / `PlayerStoppedLooting` on a wooden box retyped as one: who trades,
//! what the panel shows, whose items go back.

use bevy_ecs::prelude::Entity;

use super::base_fixture::WOODBOX;
use super::base_harness::*;
use super::building_harness::*;
use super::loot_refused::{face_shop, opens, typed_box};
use super::privilege::entity;
use crate::base::flags::{LOCKED, OPEN};
use crate::entity::inventory::PlayerInventory;
use crate::item::ItemContainer;
use crate::item::moves::MAIN;
use crate::loot::panel::{Looting, RPC_OPEN_LOOT, clear};
use crate::loot::{CustomerInventory, LootInventory};
use crate::truth::StringPool;

const RECEIVE_PLAYERS: &str = "CLIENT_ReceivePlayers";
const CUSTOMER_SIDE: u64 = 9_000_001;

/// A shop front whose customer side player 1 stands at: (its id, it, the player).
pub(super) fn shop() ->(Builder, u64, Entity, Entity) {
    let (mut b, id) = typed_box(&["ShopFront"]);
    let (e, me) = (entity(&b, id).unwrap(), b.player());
    let w = b.h.sim.world_mut();
    w.resource_mut::<StringPool>().insert(RECEIVE_PLAYERS, 0x7100_0010);
    let mut side = w.get::<LootInventory>(e).unwrap().0.clone();
    side.uid = CUSTOMER_SIDE;
    w.entity_mut(e).insert(CustomerInventory(side));
    face_shop(w, e, me, 0.0);
    (b, id, e, me)
}

/// `(vendor, customer)` of every CLIENT_ReceivePlayers in `ps`.
fn received(ps: &[rsf_net::Packet], b: &Builder) -> Vec<(u64, u64)> {
    let id = |a: &[u8]| u64::from_le_bytes(a.try_into().unwrap());
    rpcs(ps, b, RECEIVE_PLAYERS).iter().map(|r| (id(&r.args[..8]), id(&r.args[8..]))).collect()
}

fn put(c: &mut ItemContainer, item: crate::item::Item) {
    c.insert(item).unwrap();
}

#[test]
fn the_first_player_at_a_side_trades_and_sees_both_containers() {
    let (mut b, id, e, me) = shop();
    let my_id = player_id(&b, 1);
    let ps = rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    assert_eq!(received(&ps, &b), [(0, my_id)]);
    let shown: Vec<u64> = last_loot(&ps, &b).unwrap().containers.iter().map(|c| c.uid.0).collect();
    let vendor_side = b.h.sim.world().get::<LootInventory>(e).unwrap().0.uid;
    assert_eq!(shown, [vendor_side, CUSTOMER_SIDE]);

    let at = b.h.sim.world().get::<crate::entity::Transform>(me).unwrap().position;
    second_player(&mut b, at);
    let ps = rpc_from(&mut b, 2, id, RPC_OPEN_LOOT, Vec::new());
    assert!(rpcs(&ps, &b, "RPC_OpenLootPanel").is_empty(), "the side is taken");
    assert!(received(&ps, &b).is_empty());

    clear(b.h.sim.world_mut(), me);
    advance(&mut b, 200);
    let ps = rpc_from(&mut b, 2, id, RPC_OPEN_LOOT, Vec::new());
    assert!(!rpcs(&ps, &b, "RPC_OpenLootPanel").is_empty(), "free again");
    assert_eq!(received(&ps, &b), [(0, player_id(&b, 2))]);
}

#[test]
fn closing_returns_the_players_own_side_only() {
    let (mut b, id, e, me) = shop();
    assert!(opens(&mut b, id));
    let (uid, _) = b.give("wood", 7, MAIN);
    let w = b.h.sim.world_mut();
    let mut mine = w.get_mut::<PlayerInventory>(me).unwrap().containers.0[MAIN].remove(uid).unwrap();
    mine.position = 0;
    let mut other = mine.clone();
    other.uid += 1_000_000;
    let other_uid = other.uid;
    put(&mut w.get_mut::<CustomerInventory>(e).unwrap().0, mine);
    put(&mut w.get_mut::<LootInventory>(e).unwrap().0, other);
    clear(w, me);
    assert!(w.get::<CustomerInventory>(e).unwrap().0.items.is_empty());
    assert_eq!(w.get::<LootInventory>(e).unwrap().0.items[0].uid, other_uid, "the vendor's");
    assert!(w.get::<PlayerInventory>(me).unwrap().containers.0[MAIN].items.iter().any(|i| i.amount >= 7));
    assert_eq!(world_flags(&b, id) & OPEN, 0);
    let ps = advance(&mut b, 200);
    assert_eq!(received(&ps, &b), [(0, 0)]);
}

#[test]
fn a_refused_panel_still_takes_the_side_and_its_close_changes_nothing() {
    let (mut b, id, e, me) = shop();
    crate::base::flags::set_local(b.h.sim.world_mut(), e, LOCKED, true);
    let ps = rpc(&mut b, id, RPC_OPEN_LOOT, Vec::new());
    assert!(rpcs(&ps, &b, "RPC_OpenLootPanel").is_empty());
    assert_eq!(received(&ps, &b), [(0, player_id(&b, 1))]);
    assert!(b.h.sim.world().get::<Looting>(me).and_then(|l| l.source).is_none());
}

/// 2 s after both accepts (accept-more-v3 on vanilla plays it on both trades).
#[test]
fn a_completed_trade_plays_the_shops_effect() {
    const DONE: &str = "assets/test/transaction_complete.prefab";
    let (mut b, _, e, me) = shop();
    let at = b.h.sim.world().get::<crate::entity::Transform>(me).unwrap().position;
    second_player(&mut b, at);
    let traders = crate::deployable::display::shopfront::Traders { vendor: Some(player_id(&b, 1)), customer: Some(player_id(&b, 2)) };
    let w = b.h.sim.world_mut();
    w.resource_mut::<StringPool>().insert(DONE, 0x7100_0011);
    let fields = serde_json::json!({"transactionCompleteEffect": DONE}).as_object().cloned();
    w.resource_mut::<crate::truth::Prefabs>().get_mut(WOODBOX).unwrap().io = fields.map(std::sync::Arc::new);
    w.entity_mut(e).insert(traders);
    let trade = |b: &mut Builder, accepted: i32| {
        crate::base::flags::replace_local(b.h.sim.world_mut(), e, accepted);
        crate::deployable::display::shopfront::complete_trade(b.h.sim.world_mut(), e);
        let ps = advance(b, 100);
        effects(&ps, b).iter().filter(|p| *p == DONE).count()
    };
    assert_eq!(trade(&mut b, 0x80), 0, "only the vendor accepted");
    assert_eq!(trade(&mut b, 0x80 | 0x400), 1);
}

#[test]
fn a_player_who_is_no_trader_leaves_the_shop_open() {
    let (mut b, id, e, me) = shop();
    assert!(opens(&mut b, id));
    let w = b.h.sim.world_mut();
    w.entity_mut(e).insert(crate::deployable::display::shopfront::Traders::default());
    clear(w, me);
    assert_ne!(world_flags(&b, id) & OPEN, 0);
    let ps = advance(&mut b, 200);
    assert!(received(&ps, &b).is_empty());
}
