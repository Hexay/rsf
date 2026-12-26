//! `Detonator.Save` and `Load`: the frequency goes to clients and survives a restart. `ItemModSetFrequency`'s cooldown and wear.

use std::time::Duration;

use rsf_net::RpcMessage;
use serde_json::{Value, json};

use super::damage_fixture::{player, truth_files};
use super::harness::*;
use super::metabolism_fixture::give;
use super::persist::restart;
use crate::entity::rpc_inventory::ITEM_CMD;
use crate::entity::save::SaveInfo;
use crate::entity::{NetId, NetIndex};
use crate::math::Vec3;
use crate::sim::Content;

const DETONATOR: i32 = 596_469_572;
/// No such item in the game: both of its own have `loseConditionOnChange` off.
const RECEIVER: i32 = 596_469_573;
const SERVER_SET_FREQUENCY: u32 = 2_778_616_053;
const PATH: &str = "assets/prefabs/tools/detonator/detonator.entity.prefab";

fn content() -> Content {
    let mut files = truth_files();
    let mut entities: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    entities.push(json!({"prefabID": 2_100_001, "path": PATH, "type": "Detonator",
        "typeChain": ["Detonator", "HeldEntity", "BaseEntity"], "fields": {"handBone": "r_prop"}}));
    items.push(json!({"itemid": DETONATOR, "shortname": "rf.detonator", "stackable": 1, "flags": "0", "itemType": "Generic",
        "category": "Tool", "occupySlots": "0", "condition": {"enabled": true, "max": 50.0}, "components": [
            {"$type": "ItemModEntity", "entityPrefab": PATH, "playerOnlyEntity": false},
            {"$type": "ItemModSetFrequency", "allowArmDisarm": false, "defaultFrequency": 0, "loseConditionOnChange": true, "onlyFrequency": true}]}));
    items.push(json!({"itemid": RECEIVER, "shortname": "test.frequency", "stackable": 1, "flags": "0", "itemType": "Generic",
        "category": "Tool", "occupySlots": "0", "condition": {"enabled": true, "max": 50.0}, "components": [
            {"$type": "ItemModSetFrequency", "allowArmDisarm": false, "defaultFrequency": 0, "loseConditionOnChange": true, "onlyFrequency": false}]}));
    files[1] = Value::Array(entities).to_string();
    files[3] = Value::Array(items).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn frequency(h: &Harness, id: u64, info: SaveInfo) -> Option<i32> {
    let w = h.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(id)];
    crate::entity::save::save(w, e, info).unwrap().io_entity.map(|io| io.generic_int1)
}

fn item(h: &Harness, uid: u64) -> crate::item::Item {
    let inv = h.sim.world().get::<crate::entity::inventory::PlayerInventory>(player(h, 1)).unwrap();
    inv.containers.item(uid).unwrap().clone()
}

/// The item menu's command, as the client sends it (`ItemCmd`).
fn menu(h: &mut Harness, uid: u64, command: &str) {
    let mut args = uid.to_le_bytes().to_vec();
    args.extend(u32::try_from(command.len()).unwrap().to_le_bytes());
    args.extend(command.as_bytes());
    h.send(1, rsf_net::Payload::encode(&RpcMessage { entity: A_ID, name_id: ITEM_CMD, args }).unwrap());
}

#[test]
fn a_detonators_frequency_is_sent_and_survives_a_restart() {
    let mut h = Harness::with_content(|_| (), content());
    h.join(1, 7);
    h.wake(1, Vec3::ZERO);
    let (uid, _) = give(&mut h, 1, DETONATOR, 1);
    let held = item(&h, uid).held_entity;
    assert_eq!(frequency(&h, held, SaveInfo::disk(0.0, 0)), Some(0), "vanilla writes ioEntity whatever the frequency");
    menu(&mut h, uid, "SetFrequency:1234");
    assert_eq!(frequency(&h, held, SaveInfo::disk(0.0, 0)), Some(1234));
    let h2 = restart(h.sim.world(), content());
    assert_eq!(frequency(&h2, held, SaveInfo::disk(0.0, 0)), Some(1234));
}

/// The menu's own 2 s (`itemsOnCooldown`) start at every menu change, also at one the detonator's `nextChangeTime` refused.
#[test]
fn a_refused_menu_change_starts_the_menus_cooldown() {
    let mut h = Harness::with_content(|_| (), content());
    h.join(1, 7);
    h.wake(1, Vec3::ZERO);
    let (uid, _) = give(&mut h, 1, DETONATOR, 1);
    let held = item(&h, uid).held_entity;
    let now = |h: &Harness| frequency(h, held, SaveInfo::disk(0.0, 0));
    h.send(1, rsf_net::Payload::encode(&RpcMessage { entity: held, name_id: SERVER_SET_FREQUENCY, args: 11i32.to_le_bytes().to_vec() }).unwrap());
    assert_eq!(now(&h), Some(11));
    h.advance(Duration::from_millis(1000));
    menu(&mut h, uid, "SetFrequency:22");
    assert_eq!(now(&h), Some(11), "nextChangeTime");
    h.advance(Duration::from_millis(1500));
    menu(&mut h, uid, "SetFrequency:33");
    assert_eq!(now(&h), Some(11), "itemsOnCooldown");
    h.advance(Duration::from_millis(600));
    menu(&mut h, uid, "SetFrequency:44");
    assert_eq!(now(&h), Some(44));
}

#[test]
fn an_item_without_a_detonator_loses_condition_when_its_definition_says_so() {
    let mut h = Harness::with_content(|_| (), content());
    h.join(1, 7);
    h.wake(1, Vec3::ZERO);
    let (uid, _) = give(&mut h, 1, RECEIVER, 1);
    menu(&mut h, uid, "SetFrequency:55");
    let i = item(&h, uid);
    assert_eq!((i.instance_data.map(|d| d.data_int), i.condition), (Some(55), Some((49.5, 50.0))));
}
