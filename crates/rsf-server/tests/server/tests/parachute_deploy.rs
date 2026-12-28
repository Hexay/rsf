//! `BasePlayer.RequestParachuteDeploy` as a client sends it.

use bevy_ecs::prelude::*;
use serde_json::{Value, json};

use super::damage_fixture::{player, truth_files};
use super::harness::Harness;
use super::metabolism_fixture::rpc;
use crate::children::templates::ChildTemplates;
use crate::combat::health_port::get_health;
use crate::entity::inventory::PlayerInventory;
use crate::entity::{Networkable, Transform};
use crate::gather::give::create;
use crate::item::container::BACKPACK_SLOT;
use crate::item::moves::WEAR;
use crate::sim::Content;
use crate::truth::Prefabs;
use crate::vehicle::Mounted;

const CHUTE: u32 = 0x7602_0001;
const SEAT: u32 = 0x7602_0002;
const PACK: i32 = 762_001;
const DEPLOY: u32 = 1_024_003_327;
const CHUTE_PATH: &str = "assets/test/parachute.prefab";
const SEAT_PATH: &str = "assets/test/parachuteseat.prefab";

fn content() -> Content {
    let mut files = truth_files();
    let mut prefabs: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut add = |id: u32, path: &str, chain: &[&str], fields: Value| {
        let all = [chain, &["BaseMountable", "BaseCombatEntity", "BaseEntity"]].concat();
        prefabs.push(json!({"prefabID": id, "path": path, "type": all[0], "typeChain": all, "fields": fields, "flags": 0}));
    };
    add(CHUTE, CHUTE_PATH, &["Parachute", "BaseVehicle"], json!({"startHealth": 100.0, "mountPoints": [{"isDriver": true, "prefab": SEAT_PATH}]}));
    add(SEAT, SEAT_PATH, &["ParachuteSeat", "BaseVehicleSeat", "BaseVehicleMountPoint"], json!({"startHealth": 100.0}));
    files[1] = Value::Array(prefabs).to_string();
    let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
    let points = json!([{"$type": "MountPoints", "dismountPositions": [{"x": 2.0, "y": 0.0, "z": 0.0}]}]);
    let bounds = json!({"center": {"x": 0.0, "y": 1.0, "z": 0.0}, "extents": {"x": 1.0, "y": 1.0, "z": 1.0}});
    comps["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": CHUTE, "path": CHUTE_PATH, "bounds": bounds, "components": points}));
    files[2] = comps.to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.push(json!({"itemid": PACK, "shortname": "test.parachute", "stackable": 1, "flags": "Backpack", "itemType": "Generic", "category": "Attire",
        "condition": {"enabled": true, "max": 100.0}, "components": [{"$type": "ItemModParachute", "ParachuteVehiclePrefab": CHUTE_PATH}]}));
    files[3] = Value::Array(items).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

/// A player `up` m above where it woke, wearing a parachute at `condition` of 100, who asks for it.
fn deploy(up: f32, condition: f32) -> (Harness, Entity) {
    let mut h = Harness::with_content(|_| {}, content());
    h.join(1, 7);
    let me = player(&h, 1);
    let mut at = h.sim.world().get::<Transform>(me).unwrap().position;
    at.y += up;
    h.wake(1, at);
    let w = h.sim.world_mut();
    w.get_mut::<Transform>(me).unwrap().position = at;
    let mut item = create(w, PACK, 1).unwrap();
    item.position = BACKPACK_SLOT;
    item.condition = Some((condition, 100.0));
    w.get_mut::<PlayerInventory>(me).unwrap().containers.0[WEAR].items.push(item);
    let id = w.get::<Networkable>(me).unwrap().id.0;
    let seat = json!({"prefabs": [{"prefabID": CHUTE, "children": [{"prefabID": SEAT, "parent": 0, "bone": 0, "pos": [0.0, 0.0, 0.0],
        "rot": [0.0, 0.0, 0.0, 1.0], "group": null, "saved": false, "diesWithRoot": true, "embedded": false, "save": ""}]}]});
    let children = ChildTemplates::from_json(&seat.to_string(), w.resource::<Prefabs>()).unwrap();
    w.insert_resource(children);
    h.send(1, rpc(id, DEPLOY, Vec::new()));
    (h, me)
}

fn chutes(h: &mut Harness) -> Vec<Entity> {
    let w = h.sim.world_mut();
    w.query::<(Entity, &Networkable)>().iter(w).filter(|(_, n)| n.prefab_id == CHUTE).map(|(e, _)| e).collect()
}

fn worn(h: &Harness, me: Entity) -> usize {
    h.sim.world().get::<PlayerInventory>(me).unwrap().containers.0[WEAR].items.iter().filter(|i| i.itemid == PACK).count()
}

#[test]
fn a_falling_player_sits_in_the_parachute_they_wore() {
    let (mut h, me) = deploy(60.0, 40.0);
    let all = chutes(&mut h);
    assert_eq!(all.len(), 1);
    assert_eq!(worn(&h, me), 0, "the item is used");
    let w = h.sim.world();
    assert_eq!(get_health(w, all[0]), 40.0, "health by the item's condition");
    let seat = w.get::<Mounted>(me).expect("mounted").seat;
    assert_eq!(crate::vehicle::base_vehicle::vehicle_parent(w, seat), Some(all[0]));
}

#[test]
fn a_broken_parachute_stays_packed() {
    let (mut h, me) = deploy(60.0, 0.0);
    assert!(chutes(&mut h).is_empty());
    assert_eq!(worn(&h, me), 1);
}
