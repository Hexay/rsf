//! `BasePlayer.RequestParachuteDeploy` as a client sends it.

use std::time::Duration;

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
const UNPACKED: u32 = 0x7602_0003;
const UNPACKED_PATH: &str = "assets/test/parachuteunpacked.prefab";
const DEPLOY: u32 = 1_024_003_327;
const WANTS_DISMOUNT: u32 = 0x6776_3242;
const SKIN: u64 = 77;
const CHUTE_PATH: &str = "assets/test/parachute.prefab";
const SEAT_PATH: &str = "assets/test/parachuteseat.prefab";

fn content() -> Content {
    let mut files = truth_files();
    let mut prefabs: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut add = |id: u32, path: &str, chain: &[&str], fields: Value| {
        let all = [chain, &["BaseMountable", "BaseCombatEntity", "BaseEntity"]].concat();
        prefabs.push(json!({"prefabID": id, "path": path, "type": all[0], "typeChain": all, "fields": fields, "flags": 0}));
    };
    add(CHUTE, CHUTE_PATH, &["Parachute", "BaseVehicle"], json!({"startHealth": 100.0, "ConditionLossPerUse": 0.2, "HurtAmount": 80.0, "HurtDeployTime": 1.5,
        "DetachedParachute": UNPACKED_PATH, "mountPoints": [{"isDriver": true, "prefab": SEAT_PATH}]}));
    add(UNPACKED, UNPACKED_PATH, &["ParachuteUnpacked", "DecayEntity"], json!({"startHealth": 100.0}));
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
pub(super) fn deploy(up: f32, condition: f32) -> (Harness, Entity) {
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
    item.skin = SKIN;
    w.get_mut::<PlayerInventory>(me).unwrap().containers.0[WEAR].items.push(item);
    let id = w.get::<Networkable>(me).unwrap().id.0;
    let seat = json!({"prefabs": [{"prefabID": CHUTE, "children": [{"prefabID": SEAT, "parent": 0, "bone": 0, "pos": [0.0, 0.0, 0.0],
        "rot": [0.0, 0.0, 0.0, 1.0], "group": null, "saved": false, "diesWithRoot": true, "embedded": false, "save": ""}]}]});
    let children = ChildTemplates::from_json(&seat.to_string(), w.resource::<Prefabs>()).unwrap();
    w.insert_resource(children);
    h.send(1, rpc(id, DEPLOY, Vec::new()));
    (h, me)
}

fn of_prefab(h: &mut Harness, prefab: u32) -> Vec<Entity> {
    let w = h.sim.world_mut();
    w.query::<(Entity, &Networkable)>().iter(w).filter(|(_, n)| n.prefab_id == prefab).map(|(e, _)| e).collect()
}

pub(super) fn chutes(h: &mut Harness) -> Vec<Entity> {
    of_prefab(h, CHUTE)
}

pub(super) fn canopies(h: &mut Harness) -> Vec<Entity> {
    of_prefab(h, UNPACKED)
}

/// The rider asks its seat to get off, `after` s from now.
fn wants_off(h: &mut Harness, me: Entity, after: f32) {
    h.advance(Duration::from_secs_f32(after));
    let w = h.sim.world();
    let seat = w.get::<Mounted>(me).unwrap().seat;
    let id = w.get::<Networkable>(seat).unwrap().id.0;
    h.send(1, rpc(id, WANTS_DISMOUNT, Vec::new()));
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
fn a_rider_who_gets_off_leaves_the_worn_canopy_behind() {
    let (mut h, me) = deploy(60.0, 40.0);
    wants_off(&mut h, me, 1.0);
    assert!(h.sim.world().get::<Mounted>(me).is_some(), "not in the first 1.5 s");
    let chute = chutes(&mut h)[0];
    let at = h.sim.world().get::<Transform>(chute).unwrap().position;
    wants_off(&mut h, me, 1.0);
    assert!(h.sim.world().get::<Mounted>(me).is_none());
    assert!(chutes(&mut h).is_empty(), "the vehicle is killed");
    let left = of_prefab(&mut h, UNPACKED);
    assert_eq!(left.len(), 1);
    let w = h.sim.world();
    assert!((get_health(w, left[0]) - 20.0).abs() < 1e-3, "{}", get_health(w, left[0]));
    assert!((w.get::<Transform>(left[0]).unwrap().position.y - at.y - 8.59).abs() < 1e-3);
    assert_eq!(crate::entity::hierarchy_port::skin_id(w, left[0]), SKIN);
}

#[test]
fn a_parachute_worn_out_by_this_use_leaves_nothing() {
    let (mut h, me) = deploy(60.0, 10.0);
    wants_off(&mut h, me, 2.0);
    assert!(h.sim.world().get::<Mounted>(me).is_none());
    assert!(chutes(&mut h).is_empty() && of_prefab(&mut h, UNPACKED).is_empty());
}

#[test]
fn a_broken_parachute_stays_packed() {
    let (mut h, me) = deploy(60.0, 0.0);
    assert!(chutes(&mut h).is_empty());
    assert_eq!(worn(&h, me), 1);
}
