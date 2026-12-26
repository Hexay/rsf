//! `Detonator.Save` and `Load`: the frequency goes to clients and survives a restart.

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
    files[1] = Value::Array(entities).to_string();
    files[3] = Value::Array(items).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn frequency(h: &Harness, id: u64, info: SaveInfo) -> Option<i32> {
    let w = h.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(id)];
    crate::entity::save::save(w, e, info).unwrap().io_entity.map(|io| io.generic_int1)
}

#[test]
fn a_detonators_frequency_is_sent_and_survives_a_restart() {
    let mut h = Harness::with_content(|_| (), content());
    h.join(1, 7);
    h.wake(1, Vec3::ZERO);
    let (uid, _) = give(&mut h, 1, DETONATOR, 1);
    let me = player(&h, 1);
    let held = h.sim.world().get::<crate::entity::inventory::PlayerInventory>(me).unwrap().containers.item(uid).unwrap().held_entity;
    assert_eq!(frequency(&h, held, SaveInfo::disk(0.0, 0)), Some(0), "vanilla writes ioEntity whatever the frequency");
    let command = "SetFrequency:1234";
    let mut args = uid.to_le_bytes().to_vec();
    args.extend(u32::try_from(command.len()).unwrap().to_le_bytes());
    args.extend(command.as_bytes());
    h.send(1, rsf_net::Payload::encode(&RpcMessage { entity: A_ID, name_id: ITEM_CMD, args }).unwrap());
    assert_eq!(frequency(&h, held, SaveInfo::disk(0.0, 0)), Some(1234));
    let h2 = restart(h.sim.world(), content());
    assert_eq!(frequency(&h2, held, SaveInfo::disk(0.0, 0)), Some(1234));
}
