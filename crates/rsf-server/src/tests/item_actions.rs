//! Torch Ignite/fuel/holster, eating (ItemCmd "consume"), a dropped item's UpdateItem and a
//! pinned RandomItemDispenser roll, on the gather harness.

use std::time::Duration;

use rsf_net::{Packet, Payload, RpcMessage};

use super::gather::{notes, player};
use super::harness::*;
use crate::entity::held::{Held, entity_flags};
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_inventory::ITEM_CMD;
use crate::entity::{NetId, NetIndex};
use crate::gather::give::{GiveReason, create, give_item};
use crate::item_mod::LastConsume;
use crate::loot::pickup::PICKUP;
use crate::math::Vec3;
use crate::melee::IGNITE;
use crate::testing::synthetic::HEMP;
use crate::truth::Prefabs;
use crate::truth::components::{RandomChance, RandomItems};

const ROCK: u64 = A_ID + 4;
const TORCH: u64 = A_ID + 6;
const TORCH_HELD: u64 = A_ID + 7;
const MUSHROOM: i32 = -1_962_971_928;
const SCRAP: i32 = -932_201_673;

fn rpc(entity: u64, name_id: u32, args: Vec<u8>) -> Vec<u8> {
    RpcMessage { entity, name_id, args }.encode().unwrap()
}

fn torch_flags(p: &super::gather::Player) -> i32 {
    let w = p.h.sim.world();
    w.get::<Held>(w.resource::<NetIndex>().0[&NetId(TORCH_HELD)]).unwrap().flags
}

fn item_condition(p: &super::gather::Player, uid: u64) -> f32 {
    let w = p.h.sim.world();
    let me = w.resource::<NetIndex>().0[&NetId(A_ID)];
    let inv = w.get::<PlayerInventory>(me).unwrap();
    inv.containers.item(uid).and_then(|i| i.condition).unwrap().0
}

#[test]
fn torch_ignites_burns_fuel_and_goes_out_when_holstered() {
    let mut p = player();
    let hold = |p: &mut super::gather::Player, item: u64| {
        let t = tick_holding(&mut p.s, p.pos, Vec3::ZERO, 0, item);
        p.h.send(1, t);
    };
    hold(&mut p, TORCH);
    p.h.advance(Duration::from_millis(200));
    p.h.send(1, rpc(TORCH_HELD, IGNITE, Vec::new()));
    let lit = entity_flags::ON | entity_flags::ON_FIRE;
    assert_eq!(torch_flags(&p) & lit, lit);
    // TorchWeapon.UseFuel: 1/12 condition a second.
    for _ in 0..3 {
        p.h.advance(Duration::from_secs_f32(1.02));
    }
    let c = item_condition(&p, TORCH);
    assert!((c - (50.0 - 3.0 / 12.0)).abs() < 1e-4, "{c}");
    hold(&mut p, ROCK);
    assert_eq!(torch_flags(&p) & lit, 0, "OnHeldChanged while Disabled");
}

fn consume(uid: u64) -> Vec<u8> {
    let mut args = uid.to_le_bytes().to_vec();
    args.extend(7u32.to_le_bytes());
    args.extend(b"consume");
    rpc(A_ID, ITEM_CMD, args)
}

#[test]
fn eating_a_mushroom_plays_the_effect_uses_one_and_waits_a_second() {
    let mut p = player();
    let uid = {
        let w = p.h.sim.world_mut();
        let me = w.resource::<NetIndex>().0[&NetId(A_ID)];
        let item = create(w, MUSHROOM, 2).unwrap();
        let uid = item.uid;
        give_item(w, me, item, GiveReason::Generic);
        uid
    };
    let out = p.h.send(1, consume(uid));
    let eat = packets(&out, 1).iter().any(|k| matches!(k, Packet::Effect(e) if e.0.pooledstringid == 3_202_306_270));
    assert!(eat, "{:?}", names(&packets(&out, 1)));
    let amount = |p: &super::gather::Player| {
        let w = p.h.sim.world();
        let me = w.resource::<NetIndex>().0[&NetId(A_ID)];
        w.get::<PlayerInventory>(me).unwrap().containers.item(uid).map(|i| i.amount)
    };
    assert_eq!(amount(&p), Some(1));
    // PlayerMetabolism.CanConsume: within a second of the last, refused.
    p.h.advance(Duration::from_millis(500));
    p.h.send(1, consume(uid));
    assert_eq!(amount(&p), Some(1));
    p.h.advance(Duration::from_millis(600));
    p.h.send(1, consume(uid));
    assert_eq!(amount(&p), None, "the last one used up");
    let w = p.h.sim.world();
    assert!(w.get::<LastConsume>(w.resource::<NetIndex>().0[&NetId(A_ID)]).is_some());
}

fn pins_file(json: &str) -> crate::gather::pins::SpawnPins {
    let path = std::env::temp_dir().join(format!("rsf-actions-{}.json", std::process::id()));
    std::fs::write(&path, json).unwrap();
    let pins = crate::gather::pins::SpawnPins::load(&path).unwrap();
    _ = std::fs::remove_file(&path);
    pins
}

#[test]
fn a_collectible_random_item_follows_the_pinned_gives() {
    let mut p = player();
    let chance = RandomChance { item: "scrap".into(), amount: 1, chance: 0.0, ignore_in_tutorial: false };
    if let Some(info) = p.h.sim.world_mut().resource_mut::<Prefabs>().get_mut(HEMP) {
        info.components.random_items = Some(RandomItems { chances: vec![chance], only_award_one: true });
    }
    let won = p.spawn(HEMP, Vec3::new(1.0, 0.0, 0.0));
    let json = format!(r#"{{"gives":[{{"node":{won},"items":[[-858312878,10],[{SCRAP},1]]}}]}}"#);
    p.h.sim.world_mut().insert_resource(pins_file(&json));
    let out = p.h.send(1, rpc(won, PICKUP, Vec::new()));
    assert_eq!(notes(&out), [(-858_312_878, 10), (-237_809_779, 1), (SCRAP, 1)]);
    // Unpinned, chance 0 never wins.
    let other = p.spawn(HEMP, Vec3::new(-1.0, 0.0, 0.0));
    assert_eq!(notes(&p.h.send(1, rpc(other, PICKUP, Vec::new()))).len(), 2);
}

#[test]
fn a_dropped_item_sends_update_item_a_tenth_of_a_second_later() {
    let mut p = player();
    let at = p.pos;
    let w = p.h.sim.world_mut();
    let item = create(w, SCRAP, 3).unwrap();
    let e = crate::entity::world_item::drop(w, item, at).unwrap();
    let id = w.get::<crate::entity::Networkable>(e).unwrap().id.0;
    let out = p.h.advance(Duration::from_millis(150));
    let update = packets(&out, 1)
        .into_iter()
        .any(|k| matches!(k, Packet::RpcMessage(r) if r.entity == id && r.name_id == 3_559_537_971));
    assert!(update, "{:?}", names(&packets(&out, 1)));
}
