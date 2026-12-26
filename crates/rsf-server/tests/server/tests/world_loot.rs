//! Looting a dropped backpack where it lies (`WorldItem.RPC_OpenLoot`).

use std::time::Duration;

use rsf_net::Packet;
use rsf_proto::generated::protobuf::PlayerUpdateLoot;

use super::base_harness::*;
use super::building::builder;
use super::building_harness::{Builder, commands};
use super::gather::CLOTH;
use super::harness::packets;
use super::pickup_rules::{BAG, SCRAP, add_items};
use super::pickup_timer::{PICKUP_TIMER, drop_visible};
use crate::base::flags::OPEN;
use crate::entity::inventory::PlayerInventory;
use crate::entity::world_item::WorldItem;
use crate::entity::{NetId, NetIndex, Transform};
use crate::gather::give::create;
use crate::item::Item;
use crate::item::moves::MAIN;
use crate::loot::panel::{Looting, RPC_OPEN_LOOT, clear};
use crate::loot::pickup::PICKUP;
use crate::math::Vec3;

struct Bag {
    b: Builder,
    id: u64,
    contents: u64,
    cloth: u64,
}

/// A dropped backpack with 5 cloth in it, 1 m from the player.
fn bag() -> Bag {
    let mut b = builder(1.5, 0.0, &[]);
    let player = b.player();
    let w = b.h.sim.world_mut();
    add_items(w);
    let (mut bag, cloth) = (create(w, BAG, 1).unwrap(), create(w, CLOTH, 5).unwrap());
    let (contents, uid) = (bag.contents.as_ref().unwrap().uid, cloth.uid);
    bag.contents.as_mut().unwrap().insert(cloth).unwrap();
    let id = drop_near(&mut b, player, bag);
    b.h.advance(Duration::from_millis(1500));
    Bag { b, id, contents, cloth: uid }
}

fn drop_near(b: &mut Builder, player: bevy_ecs::prelude::Entity, item: Item) -> u64 {
    let w = b.h.sim.world_mut();
    let at = w.get::<Transform>(player).unwrap().position;
    drop_visible(w, item, Vec3::new(at.x + 1.0, at.y + 1.0, at.z))
}

impl Bag {
    fn open(&mut self, conn: u64) -> Vec<Packet> {
        rpc_from(&mut self.b, conn, self.id, RPC_OPEN_LOOT, Vec::new())
    }

    fn inside(&self) -> Vec<(i32, i32)> {
        let w = self.b.h.sim.world();
        let e = w.resource::<NetIndex>().0[&NetId(self.id)];
        items(&w.get::<WorldItem>(e).unwrap().0.contents.as_ref().unwrap().items)
    }

    fn looting(&self) -> bool {
        self.b.h.sim.world().get::<Looting>(self.b.player()).is_some_and(|l| l.source.is_some())
    }

    fn sent(&self, ps: &[Packet]) -> usize {
        rpcs(ps, &self.b, "UpdateItem").iter().filter(|r| r.entity == self.id).count()
    }
}

fn items(items: &[Item]) -> Vec<(i32, i32)> {
    items.iter().map(|i| (i.itemid, i.amount)).collect()
}

fn shown(l: &PlayerUpdateLoot) -> Vec<(i32, i32)> {
    l.containers.iter().flat_map(|c| &c.contents).map(|i| (i.itemid, i.amount)).collect()
}

#[test]
fn a_dropped_backpack_opens() {
    let mut g = bag();
    let ps = g.open(1);
    let l = last_loot(&ps, &g.b).expect("UpdateLoot");
    assert_eq!((l.entity_id.0, l.containers[0].uid.0, shown(&l)), (g.id, g.contents, vec![(CLOTH, 5)]));
    let panel = rpcs(&ps, &g.b, "RPC_OpenLootPanel");
    assert_eq!(panel.iter().map(|r| r.args.clone()).collect::<Vec<_>>(), [string_arg("generic_resizable")]);
    assert_ne!(world_flags(&g.b, g.id) & OPEN, 0);
    assert_eq!(g.sent(&ps), 0, "opening doesn't mark the item");
}

#[test]
fn items_go_out_of_it_and_into_it() {
    let mut g = bag();
    let player = g.b.player();
    let w = g.b.h.sim.world_mut();
    let mut stack = create(w, SCRAP, 7).unwrap();
    let scrap = stack.uid;
    stack.position = 20;
    let mut inv = w.get_mut::<PlayerInventory>(player).unwrap();
    inv.containers.0[MAIN].insert(stack).unwrap();
    let main = inv.containers.0[MAIN].uid;
    g.open(1);
    let ps = move_item(&mut g.b, 1, g.cloth, main, 12, 2);
    assert_eq!((g.inside(), g.b.amount(CLOTH)), (vec![(CLOTH, 3)], 2));
    assert_eq!((shown(&last_loot(&ps, &g.b).unwrap()), g.sent(&ps)), (vec![(CLOTH, 3)], 1));
    let ps = move_item(&mut g.b, 1, scrap, g.contents, 5, 0);
    assert_eq!((g.inside(), g.b.amount(SCRAP)), (vec![(CLOTH, 3), (SCRAP, 7)], 0));
    assert_eq!((shown(&last_loot(&ps, &g.b).unwrap()), g.sent(&ps)), (vec![(CLOTH, 3), (SCRAP, 7)], 1));
}

/// WorldItem has no PlayerStoppedLooting: Open stays, and doesn't keep anyone from opening it again.
#[test]
fn it_opens_again_after_the_panel_closed() {
    let mut g = bag();
    g.open(1);
    let player = g.b.player();
    clear(g.b.h.sim.world_mut(), player);
    assert!(!g.looting());
    let ps = packets(&g.b.h.advance(Duration::from_millis(300)), 1);
    let l = last_loot(&ps, &g.b).expect("the closing update");
    assert_eq!((l.entity_id.0, l.containers.len()), (0, 0));
    assert_ne!(world_flags(&g.b, g.id) & OPEN, 0);
    let ps = g.open(1);
    assert_eq!(shown(&last_loot(&ps, &g.b).unwrap()), [(CLOTH, 5)]);
}

#[test]
fn the_panel_closes_when_it_is_picked_up() {
    let mut g = bag();
    g.open(1);
    rpc(&mut g.b, g.id, PICKUP_TIMER, Vec::new());
    g.b.h.advance(Duration::from_millis(3300));
    assert!(g.looting());
    let ps = rpc(&mut g.b, g.id, PICKUP, Vec::new());
    assert!(!g.b.h.sim.world().resource::<NetIndex>().0.contains_key(&NetId(g.id)), "picked up");
    assert!(!g.looting());
    let l = last_loot(&ps, &g.b).expect("the closing update");
    assert_eq!((l.entity_id.0, l.containers.len()), (0, 0));
}

/// The kill sends no UpdateLoot: the next `PlayerLoot.Check` finds the source gone (toast, Clear), and
/// Clear's MarkDirty invokes SendUpdate 0.1 s after that frame.
#[test]
fn the_panel_closes_when_it_despawns() {
    let mut g = bag();
    g.open(1);
    let w = g.b.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(g.id)];
    crate::entity::world_item::idle_destroy(w, e);
    let check = advance(&mut g.b, 30);
    assert!(!g.looting());
    let toast = "gametip.showtoast_translated \"5\" \"error_lootabledoesntexist\" \"The lootable container no longer exists!\" \"False\"";
    assert!(commands(&check).iter().any(|c| c == toast), "{:?}", commands(&check));
    assert!(last_loot(&check, &g.b).is_none(), "0.1 s after Check");
    let early = advance(&mut g.b, 60);
    assert!(last_loot(&early, &g.b).is_none(), "0.06 s after Check");
    let ps = advance(&mut g.b, 60);
    let l = last_loot(&ps, &g.b).expect("the closing update");
    assert_eq!((l.entity_id.0, l.containers.len()), (0, 0));
}

#[test]
fn two_players_loot_it_at_once() {
    let mut g = bag();
    let player = g.b.player();
    let at = g.b.h.sim.world().get::<Transform>(player).unwrap().position;
    second_player(&mut g.b, Vec3::new(at.x + 1.0, at.y, at.z + 1.0));
    g.open(1);
    let ps = g.open(2);
    assert_eq!(shown(&last_loot(&ps, &g.b).expect("the second panel")), [(CLOTH, 5)]);
    let mut args = g.cloth.to_le_bytes().to_vec();
    args.extend(0u64.to_le_bytes());
    args.push(u8::MAX);
    args.extend([0u8; 8]);
    let me = player_id(&g.b, 1);
    let m = rsf_net::RpcMessage { entity: me, name_id: crate::entity::rpc_inventory::MOVE_ITEM, args };
    let mut out = g.b.h.send(1, rsf_net::Payload::encode(&m).unwrap());
    out.extend(g.b.h.advance(Duration::from_millis(300)));
    assert_eq!((g.inside(), g.b.amount(CLOTH)), (vec![], 5));
    for conn in [1, 2] {
        let l = last_loot(&packets(&out, conn), &g.b).expect("both hear of it");
        assert_eq!((l.entity_id.0, shown(&l)), (g.id, vec![]), "player {conn}");
    }
}

#[test]
fn only_an_item_with_can_loot_in_world_opens() {
    let mut g = bag();
    let player = g.b.player();
    let scrap = create(g.b.h.sim.world_mut(), SCRAP, 3).unwrap();
    let id = drop_near(&mut g.b, player, scrap);
    let ps = rpc(&mut g.b, id, RPC_OPEN_LOOT, Vec::new());
    assert!(last_loot(&ps, &g.b).is_none() && !g.looting());
}
