//! Metabolism and medical-item content for tests without `out/`: the damage fixture plus
//! 26139947's bandage, medical syringe and large medkit (items.json / entities.json values), and
//! helpers to step the per-player update and hold an item.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Payload, RpcMessage};
use serde_json::{Value, json};

use super::damage_fixture::{Fight, player, truth_files as damage_files};
use super::harness::*;
use crate::entity::inventory::PlayerInventory;
use crate::gather::give::{GiveReason, create, give_item};
use crate::math::Vec3;
use crate::metabolism::Metabolism;
use crate::net::NetCommand;
use crate::sim::Content;

pub const BANDAGE: i32 = -2_072_273_936;
pub const SYRINGE: i32 = 1_079_279_582;
pub const MEDKIT: i32 = 254_522_515;
pub const RESET: u32 = 3_916_310_150;
pub const PRE_DESTROY: u32 = 1_258_833_308;
pub const UPDATE_METABOLISM: u32 = 858_557_799;

const BANDAGE_ENTITY: &str = "assets/prefabs/weapons/bandage/bandage.entity.prefab";
const SYRINGE_ENTITY: &str = "assets/prefabs/tools/medical syringe/syringe_medical.entity.prefab";

fn effect(kind: &str, amount: f32) -> Value {
    json!({"amount": amount, "onlyIfHealthLessThan": 1.0, "time": 0.0, "type": kind})
}

fn medical_item(id: i32, name: &str, held: &str, effects: Vec<Value>) -> Value {
    json!({"itemid": id, "shortname": name, "stackable": 3, "flags": "0", "itemType": "Generic",
           "category": "Medical", "condition": {"enabled": false, "max": 0.0},
           "components": [{"$type": "ItemModConsumable", "amountToConsume": 1,
                           "conditionFractionToLose": 0.0, "effects": effects},
                          {"$type": "ItemModEntity", "entityPrefab": held, "playerOnlyEntity": false}]})
}

fn medical_tool(id: u32, path: &str, repeat: f32) -> Value {
    json!({"prefabID": id, "path": path, "type": "MedicalTool",
           "typeChain": ["MedicalTool", "AttackEntity", "HeldEntity", "BaseEntity"],
           "fields": {"handBone": "r_prop", "repeatDelay": repeat, "deployDelay": repeat,
                      "canUseOnOther": true, "canRevive": true}})
}

pub fn truth_files() -> Vec<String> {
    let mut files = damage_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(medical_tool(1_383_987_667, BANDAGE_ENTITY, 3.0));
    e.push(medical_tool(283_937_635, SYRINGE_ENTITY, 1.5));
    files[1] = Value::Array(e).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.push(medical_item(BANDAGE, "bandage", BANDAGE_ENTITY, vec![
        effect("Poison", -2.0), effect("Health", 5.0), effect("Bleeding", -50.0),
    ]));
    items.push(medical_item(SYRINGE, "syringe.medical", SYRINGE_ENTITY, vec![
        effect("Poison", -5.0), effect("Radiation", -10.0), effect("Health", 15.0),
        effect("HealthOverTime", 20.0),
    ]));
    items.push(json!({"itemid": MEDKIT, "shortname": "largemedkit", "stackable": 1, "flags": "0",
        "itemType": "Generic", "category": "Medical", "condition": {"enabled": false, "max": 0.0},
        "components": [
          {"$type": "ItemModConsumable", "amountToConsume": 1, "conditionFractionToLose": 0.0,
           "effects": [effect("Poison", -10.0), effect("Bleeding", -100.0),
                       effect("HealthOverTime", 100.0), effect("Health", 10.0),
                       effect("Radiation", -20.0)]},
          {"$type": "ItemModConsume", "blockConsumeWhenCantWieldItems": true,
           "consumeEffect": "assets/prefabs/tools/large medkit/sound/medkit-use.prefab",
           "eatGesture": "eat_2hand", "primaryConsumable": null, "product": []},
          {"$type": "ItemModMenuOption", "actionTarget": "ItemModConsume:largemedkit.item",
           "commandName": "consume"}]}));
    files[3] = Value::Array(items).to_string();
    let mut p: Value = serde_json::from_str(&files[0]).unwrap();
    for (k, v) in [("reset", RESET), ("client_onpredestroyviaitemspent", PRE_DESTROY)] {
        p["byName"][k] = json!(v);
    }
    files[0] = p.to_string();
    files
}

pub fn content() -> Content {
    Content {
        truth: crate::truth::parse(&truth_files()).unwrap(),
        ..Default::default()
    }
}

pub fn fight() -> Fight {
    Fight::with(content())
}

/// One Network period: the per-player update runs every other one.
pub const PERIOD: Duration = Duration::from_micros(62_500);

pub fn metabolism(h: &Harness, e: Entity) -> Metabolism {
    h.sim.world().get::<Metabolism>(e).cloned().unwrap()
}

/// Edits `e`'s metabolism; its next player update then runs on the next frame.
pub fn edit(h: &mut Harness, e: Entity, f: impl FnOnce(&mut Metabolism)) {
    f(&mut crate::metabolism::get_mut(h.sim.world_mut(), e));
    crate::entity::admission::make_due(h.sim.world_mut(), e);
}

pub fn health(h: &Harness, e: Entity) -> f32 {
    h.sim.world().get::<crate::entity::player::Player>(e).unwrap().health
}

pub fn set_health(h: &mut Harness, e: Entity, v: f32) {
    h.sim.world_mut().get_mut::<crate::entity::player::Player>(e).unwrap().health = v;
}

/// Gives `conn`'s player `n` × `itemid`: (item uid, held entity id).
pub fn give(h: &mut Harness, conn: u64, itemid: i32, n: i32) -> (u64, u64) {
    let me = player(h, conn);
    let w = h.sim.world_mut();
    let item = create(w, itemid, n).unwrap();
    let uid = item.uid;
    give_item(w, me, item, GiveReason::Generic);
    let held = w.get::<PlayerInventory>(me).unwrap().containers.item(uid).unwrap().held_entity;
    (uid, held)
}

pub fn rpc(entity: u64, name_id: u32, args: Vec<u8>) -> Vec<u8> {
    RpcMessage { entity, name_id, args }.encode().unwrap()
}

/// A's tick holding `uid` at its position.
pub fn hold_a(f: &mut Fight, uid: u64) -> Vec<NetCommand> {
    let t = tick_holding(&mut f.a, f.a_pos, Vec3::ZERO, 0, uid);
    f.h.send(1, t)
}

pub fn rpc_ids(out: &[NetCommand], conn: u64) -> Vec<u32> {
    packets(out, conn)
        .into_iter()
        .filter_map(|p| match p {
            rsf_net::Packet::RpcMessage(r) => Some(r.name_id),
            _ => None,
        })
        .collect()
}
