//! Held tools' own RPCs: the metal detector's distance line, the handcuffs' unlock minigame and a
//! fishing rod cast without a lure.

use std::time::Duration;

use rsf_net::Packet;
use serde_json::{Value, json};

use super::damage_fixture::{Fight, player, truth_files};
use super::harness::*;
use super::metabolism_fixture::{give, hold_a, rpc};
use crate::entity::held::{Held, entity_flags};
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIndex};
use crate::net::NetCommand;
use crate::sim::Content;

const DETECTOR: i32 = 9001;
pub const CUFFS: i32 = 9002;
const ROD: i32 = 9003;
const TORCH: i32 = 9004;
pub const SCRAP: i32 = 9005;
pub const GOODS: i32 = 9006;
pub const SULFUR: i32 = 9007;
/// A stackable item with a held entity.
pub const CHARGE: i32 = 9008;
pub const KEY: i32 = 9009;
/// Spoils in 24 h.
pub const FISH: i32 = 9010;
pub const CLIENT_RPCS: [&str; 5] =
    ["CL_UpdateNearest", "CL_StartUnlockMiniGame", "CL_CancelUnlockMiniGame", "Client_ResetLine", "RPC_DoRestrainedPush"];
pub const FIRST_RPC: u32 = 7_000_001;

/// The held tools and what `more` adds to the prefabs and their components.
pub fn content_with(more: impl FnOnce(&mut Vec<Value>, &mut Vec<Value>)) -> Content {
    content_and_items(more, vec![])
}

pub fn content_and_items(more: impl FnOnce(&mut Vec<Value>, &mut Vec<Value>), added: Vec<Value>) -> Content {
    let mut files = truth_files();
    let mut entities: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut components: Value = serde_json::from_str(&files[2]).unwrap();
    more(&mut entities, components["prefabs"].as_array_mut().unwrap());
    files[2] = components.to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.extend(added);
    for (id, name, class) in [
        (DETECTOR, "metal.detector", "BaseMetalDetector"),
        (CUFFS, "handcuffs", "Handcuffs"),
        (ROD, "fishingrod.handmade", "BaseFishingRod"),
        (TORCH, "torch", "TorchWeapon"),
    ] {
        let path = format!("assets/test/{name}.entity.prefab");
        let base = if id == TORCH { "ToggleableLightWeapon" } else { "AttackEntity" };
        entities.push(json!({"prefabID": 2_000_000 + id, "path": path, "type": class,
            "typeChain": [class, base, "HeldEntity", "BaseEntity"], "fields": {"handBone": "r_prop"}}));
        items.push(json!({"itemid": id, "shortname": name, "stackable": 1, "flags": "0", "itemType": "Generic",
            "category": "Tool", "condition": {"enabled": true, "max": 100.0},
            "components": [{"$type": "ItemModEntity", "entityPrefab": path, "playerOnlyEntity": false}]}));
    }
    let path = "assets/test/charge.entity.prefab";
    entities.push(json!({"prefabID": 2_000_000 + CHARGE, "path": path, "type": "ThrownWeapon",
        "typeChain": ["ThrownWeapon", "AttackEntity", "HeldEntity", "BaseEntity"], "fields": {"handBone": "r_prop"}}));
    items.push(json!({"itemid": CHARGE, "shortname": "charge", "stackable": 10, "flags": "0", "itemType": "Generic", "category": "Tool",
        "components": [{"$type": "ItemModEntity", "entityPrefab": path, "playerOnlyEntity": false}]}));
    items.push(json!({"itemid": FISH, "shortname": "fish", "stackable": 20, "flags": "0", "itemType": "Generic", "category": "Food",
        "components": [{"$type": "ItemModFoodSpoiling", "TotalSpoilTimeHours": 24.0}]}));
    for (id, name) in [(SCRAP, "scrap"), (GOODS, "goods"), (SULFUR, "sulfur"), (KEY, "apartment.master_key")] {
        items.push(json!({"itemid": id, "shortname": name, "displayName": name, "stackable": 1000, "flags": "0",
            "itemType": "Generic", "category": "Resources"}));
    }
    files[1] = Value::Array(entities).to_string();
    files[3] = Value::Array(items).to_string();
    let mut truth = crate::truth::parse(&files).unwrap();
    for (name, id) in CLIENT_RPCS.iter().zip(FIRST_RPC..) {
        truth.pool.insert(name, id);
    }
    Content { truth, ..Default::default() }
}

/// A holding a new `itemid`: the item's uid and its held entity's id.
pub fn holding(itemid: i32) -> (Fight, u64, u64) {
    holding_in(content_with(|_, _| {}), itemid)
}

pub fn holding_in(content: Content, itemid: i32) -> (Fight, u64, u64) {
    let mut f = Fight::with(content);
    let (uid, held) = give(&mut f.h, 1, itemid, 1);
    hold_a(&mut f, uid);
    (f, uid, held)
}

pub fn call(f: &mut Fight, held: u64, key: &str, args: Vec<u8>) -> Vec<NetCommand> {
    let decls = crate::rpc_surface::by_id();
    let id = *decls.iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
    f.h.send(1, rpc(held, id, args))
}

/// The tools' client RPCs A received: name and arguments.
fn heard(out: &[NetCommand]) -> Vec<(&'static str, Vec<u8>)> {
    packets(out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) => Some((*CLIENT_RPCS.get(r.name_id.checked_sub(FIRST_RPC)? as usize)?, r.args)),
            _ => None,
        })
        .collect()
}

fn condition(f: &Fight, uid: u64) -> f32 {
    let w = f.h.sim.world();
    w.get::<PlayerInventory>(player(&f.h, 1)).unwrap().containers.item(uid).unwrap().condition.unwrap().0
}

#[test]
fn a_held_detector_sends_the_nearest_distance_until_put_away() {
    let (mut f, _, held) = holding(DETECTOR);
    let frame = Duration::from_millis(50);
    let sent: Vec<_> = (0..40).flat_map(|_| heard(&f.h.advance(frame))).collect();
    let none = [f32::INFINITY.to_le_bytes(), 1f32.to_le_bytes()].concat();
    assert!((7..=9).contains(&sent.len()), "every 0.25 s: {}", sent.len());
    assert!(sent.iter().all(|s| *s == ("CL_UpdateNearest", none.clone())), "no source near: {sent:?}");

    call(&mut f, held, "BaseMetalDetector.SV_SetSweetspotScanning", vec![1]);
    let w = f.h.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(held)];
    assert_ne!(w.get::<Held>(e).unwrap().flags & entity_flags::ON, 0);

    hold_a(&mut f, 0);
    assert!((0..20).all(|_| heard(&f.h.advance(frame)).is_empty()), "put away");
}

#[test]
fn the_unlock_minigame_wears_the_cuffs_by_the_time_played() {
    let (mut f, uid, held) = holding(CUFFS);
    f.h.advance(Duration::from_secs(1));
    let names = |out: &[NetCommand]| heard(out).into_iter().map(|h| h.0).collect::<Vec<_>>();
    let out = call(&mut f, held, "Handcuffs.RPC_ReqStartUnlockMiniGame", vec![]);
    assert_eq!(names(&out), ["CL_CancelUnlockMiniGame", "CL_StartUnlockMiniGame"]);
    f.h.advance(Duration::from_secs(5));
    let out = call(&mut f, held, "Handcuffs.RPC_ReqCancelUnlockMiniGame", vec![]);
    assert_eq!(names(&out), ["CL_CancelUnlockMiniGame"]);
    assert!((94.8..=95.0).contains(&condition(&f, uid)), "{}", condition(&f, uid));
}

#[test]
fn a_cast_without_a_lure_fails_and_a_cancel_costs_condition() {
    let (mut f, uid, held) = holding(ROD);
    f.h.advance(Duration::from_secs(1));
    let cast = call(&mut f, held, "BaseFishingRod.Server_RequestCast", vec![0; 12]);
    assert_eq!(heard(&cast), [("Client_ResetLine", 8i32.to_le_bytes().to_vec())]);
    assert_eq!(condition(&f, uid), 100.0);
    f.h.advance(Duration::from_secs(1));
    let cancel = call(&mut f, held, "BaseFishingRod.Server_Cancel", vec![]);
    assert_eq!(heard(&cancel), [("Client_ResetLine", 0i32.to_le_bytes().to_vec())]);
    assert_eq!(condition(&f, uid), 98.0);
}

fn nearly_break(f: &mut Fight, uid: u64) {
    let a = player(&f.h, 1);
    let mut inv = f.h.sim.world_mut().get_mut::<PlayerInventory>(a).unwrap();
    crate::loot::nested::item_mut(&mut inv.containers, uid).unwrap().condition = Some((0.01, 100.0));
}

fn gone(f: &Fight, uid: u64, held: u64) -> bool {
    let w = f.h.sim.world();
    let inv = w.get::<PlayerInventory>(player(&f.h, 1)).unwrap();
    inv.containers.item(uid).is_none() && !w.resource::<NetIndex>().0.contains_key(&NetId(held))
}

#[test]
fn breaking_the_cuffs_unlocks_the_inventory() {
    use crate::item::container_flags::IS_LOCKED;
    let (mut f, uid, held) = holding(CUFFS);
    let a = player(&f.h, 1);
    let locked = |f: &Fight| {
        let inv = f.h.sim.world().get::<PlayerInventory>(a).unwrap();
        inv.containers.0.iter().filter(|c| c.flags & IS_LOCKED != 0).count()
    };
    let w = f.h.sim.world_mut();
    crate::entity::sash::set_player_flag(w, a, crate::entity::player_flags::pf::IS_RESTRAINED, true);
    crate::notify::gesture::set_locked_by_restraint(w, a, true);
    assert_eq!(locked(&f), 3);
    f.h.advance(Duration::from_secs(1));
    call(&mut f, held, "Handcuffs.RPC_ReqStartUnlockMiniGame", vec![]);
    nearly_break(&mut f, uid);
    f.h.advance(Duration::from_secs(1));
    call(&mut f, held, "Handcuffs.RPC_ReqCompleteUnlockMiniGame", vec![]);
    assert!(gone(&f, uid, held));
    assert!(!crate::entity::player_flags::is_restrained(f.h.sim.world(), a));
    assert_eq!(locked(&f), 0);
}

#[test]
fn cuffs_lock_a_wounded_player_within_reach() {
    use crate::entity::player_flags::is_restrained;
    use crate::item::{container_flags::IS_LOCKED, moves::BELT};
    let (mut f, uid, held) = holding(CUFFS);
    f.h.advance(Duration::from_secs(1));
    let (a, b) = (player(&f.h, 1), player(&f.h, 2));
    let victim = crate::deployable::ctx::net_id(f.h.sim.world(), b).to_le_bytes().to_vec();
    let lock = |f: &mut Fight| call(f, held, "Handcuffs.RPC_ReqLock", victim.clone());

    lock(&mut f);
    assert!(!is_restrained(f.h.sim.world(), b), "neither surrendering nor wounded");

    crate::entity::sash::set_player_flag(f.h.sim.world_mut(), b, crate::combat::wounded::WOUNDED, true);
    let near = f.b_pos;
    crate::entity::antihack::teleport(f.h.sim.world_mut(), b, crate::math::Vec3::new(near.x + 1.0, near.y, near.z));
    lock(&mut f);
    assert!(!is_restrained(f.h.sim.world(), b), "2 m away");

    crate::entity::antihack::teleport(f.h.sim.world_mut(), b, near);
    lock(&mut f);
    let w = f.h.sim.world();
    assert!(is_restrained(w, b));
    assert!(w.get::<PlayerInventory>(a).unwrap().containers.item(uid).is_none());
    let theirs = &w.get::<PlayerInventory>(b).unwrap().containers;
    let cuffs = theirs.0[BELT].items.iter().find(|i| i.uid == uid).expect("in the victim's belt");
    assert_ne!(cuffs.flags & crate::item::item_flags::IS_ON, 0);
    assert!(theirs.0.iter().all(|c| c.flags & IS_LOCKED != 0));
    assert_eq!(crate::entity::player_belt::get_restraint_item(w, b), w.resource::<NetIndex>().0.get(&NetId(held)).copied());

    f.wait(0.2);
    let active = f.h.sim.world().get::<PlayerInventory>(b).unwrap().active_item;
    assert_eq!(active, uid, "their ticks still name the rock");
}

#[test]
fn a_cancel_that_breaks_the_rod_sends_nothing_from_it() {
    let (mut f, uid, held) = holding(ROD);
    f.h.advance(Duration::from_secs(1));
    nearly_break(&mut f, uid);
    let cancel = call(&mut f, held, "BaseFishingRod.Server_Cancel", vec![]);
    assert_eq!(heard(&cancel), []);
    assert!(gone(&f, uid, held));
}

#[test]
fn a_lit_torch_burns_out_and_is_gone() {
    let (mut f, uid, held) = holding(TORCH);
    f.h.advance(Duration::from_secs(1));
    f.h.send(1, rpc(held, crate::melee::IGNITE, vec![]));
    let w = f.h.sim.world();
    assert!(w.get::<Held>(w.resource::<NetIndex>().0[&NetId(held)]).unwrap().flags & entity_flags::ON != 0);
    nearly_break(&mut f, uid);
    f.h.advance(Duration::from_secs(3));
    assert!(gone(&f, uid, held));
}
