//! Picking up a backpack while one is worn (`PlayerInventory.WearItemCheck`'s displaced clothing).

use bevy_ecs::prelude::With;
use rsf_net::{Packet, Payload, RpcMessage};
use rsf_proto::generated::protobuf::UpdateItemContainer;
use rsf_proto::{Limits, Message};

use super::gather::Player;
use super::harness::packets;
use super::pickup_rules::*;
use super::pickup_timer::{PICKUP_TIMER, drop_visible};
use crate::entity::inventory::UPDATED_ITEM_CONTAINER;
use crate::entity::invoke_handler::{InvokeHandler, Key, apply_adds_now};
use crate::entity::invoke_lockstep::DEFERRED_SERVER_UPDATE;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::entity::world_item::WorldItem;
use crate::gather::give::create;
use crate::item::moves::{MAIN, WEAR};
use crate::net::NetCommand;
use crate::loot::pickup::{PICKUP, on_pickup};
use crate::math::Vec3;
use crate::truth::{ItemDefinition, ItemDefinitions};

/// The held pickup of a filled backpack; its item uid.
fn pick_up_backpack(p: &mut Player) -> u64 {
    p.wait(6.0);
    let at = Vec3::new(p.pos.x + 1.0, p.pos.y + 1.0, p.pos.z);
    let w = p.h.sim.world_mut();
    let bag = filled_backpack(w);
    let uid = bag.uid;
    let id = drop_visible(w, bag, at);
    rpc(p, id, PICKUP_TIMER);
    p.wait(3.5);
    rpc(p, id, PICKUP);
    uid
}

fn worn(p: &Player) -> Option<u64> {
    let wear = &inv(p).containers.0[WEAR];
    wear.slot(7).map(|i| wear.items[i].uid)
}

fn on_the_ground(p: &mut Player) -> Vec<u64> {
    let w = p.h.sim.world_mut();
    w.query_filtered::<&WorldItem, With<Networkable>>().iter(w).map(|i| i.0.uid).collect()
}

/// det-gather-backpack f1185, f1350.
#[test]
fn a_picked_up_backpack_replaces_a_filled_worn_one_which_drops() {
    let mut p = with_items();
    let old = filled_backpack(p.h.sim.world_mut());
    let old_uid = old.uid;
    put(&mut p, WEAR, old, 7);
    let new = pick_up_backpack(&mut p);
    assert_eq!((worn(&p), on_the_ground(&mut p)), (Some(new), vec![old_uid]));
}

/// The containers (`PlayerInventory.Type`) whose update is in `out`.
fn updated(out: &[NetCommand]) -> Vec<i32> {
    packets(out, 1).iter().filter_map(|p| match p {
        Packet::RpcMessage(r) if r.name_id == UPDATED_ITEM_CONTAINER => Some(UpdateItemContainer::decode(&r.args, Limits::NONE).unwrap().r#type),
        _ => None,
    }).collect()
}

/// det-gather-backpack f1185, f848: `OnClothingChanged` invokes DeferredServerUpdate, which runs in the RPC's own frame.
#[test]
fn an_item_put_on_or_into_a_worn_backpack_is_sent_in_the_same_frame() {
    let mut p = with_items();
    p.wait(6.0);
    let at = Vec3::new(p.pos.x + 1.0, p.pos.y + 1.0, p.pos.z);
    let bag = filled_backpack(p.h.sim.world_mut());
    let id = drop_visible(p.h.sim.world_mut(), bag, at);
    rpc(&mut p, id, PICKUP_TIMER);
    p.wait(3.5);
    let pickup = |id| RpcMessage { entity: id, name_id: PICKUP, args: Vec::new() }.encode().unwrap();
    let out = p.h.send(1, pickup(id));
    assert!(updated(&out).contains(&(WEAR as i32)), "{:?}", updated(&out));

    fill(&mut p, MAIN);
    p.wait(1.0);
    let scrap = create(p.h.sim.world_mut(), SCRAP, 3).unwrap();
    let id = drop_visible(p.h.sim.world_mut(), scrap, at);
    let out = p.h.send(1, pickup(id));
    assert_eq!((in_backpack(&p, SCRAP), updated(&out)), (3, vec![WEAR as i32]));
}

/// det-gather-backpack f848: on the invoke handler, not left to the next InventoryUpdate.
#[test]
fn an_item_put_into_a_worn_backpack_invokes_the_deferred_update() {
    let mut p = overflowing();
    let at = Vec3::new(p.pos.x + 1.0, p.pos.y + 1.0, p.pos.z);
    let w = p.h.sim.world_mut();
    let scrap = create(w, SCRAP, 3).unwrap();
    let id = drop_visible(w, scrap, at);
    let player = me(w);
    let e = w.resource::<NetIndex>().0[&NetId(id)];
    w.insert_resource(InvokeHandler::default());
    assert!(on_pickup(w, player, e));
    apply_adds_now(w);
    let queued = w.resource::<InvokeHandler>().listed_all().any(|(a, _)| a.key == Key::named(player, DEFERRED_SERVER_UPDATE));
    assert_eq!((queued, in_backpack(&p, SCRAP)), (true, 3));
}

/// clocks3-loot-s30-rc f40306: a birthday's party hat goes on like any clothing, so the new player's containers are sent in its first frame.
#[test]
fn a_birthdays_party_hat_invokes_the_deferred_update() {
    let mut p = with_items();
    let w = p.h.sim.world_mut();
    let bag = filled_backpack(w).itemid;
    let defs = w.resource::<ItemDefinitions>();
    let hat = ItemDefinition { itemid: 575_483_084, shortname: "partyhat".into(), ..defs.get(bag).unwrap().clone() };
    let all: Vec<ItemDefinition> = defs.iter().cloned().chain([hat]).collect();
    w.insert_resource(ItemDefinitions::new(all));
    w.resource_mut::<crate::persist::Persist>().birthday.force_birthday = true;
    let player = me(w);
    w.insert_resource(InvokeHandler::default());
    crate::entity::inventory::give_default_items(w, player);
    apply_adds_now(w);
    let queued = w.resource::<InvokeHandler>().listed_all().any(|(a, _)| a.key == Key::named(player, DEFERRED_SERVER_UPDATE));
    assert_eq!((inv(&p).containers.0[WEAR].items.len(), queued), (1, true));
}

#[test]
fn an_empty_worn_backpack_goes_to_main() {
    let mut p = with_items();
    wear_backpack(&mut p);
    let old = worn(&p);
    let new = pick_up_backpack(&mut p);
    let main: Vec<_> = inv(&p).containers.0[MAIN].items.iter().map(|i| i.uid).collect();
    assert_eq!((worn(&p), main, on_the_ground(&mut p)), (Some(new), Vec::from_iter(old), vec![]));
}
