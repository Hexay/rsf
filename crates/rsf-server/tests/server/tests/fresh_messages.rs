//! The network message of a freshly spawned entity, which has no record to start from: what its class's `Save`
//! writes is there.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use serde_json::{Value, json};

use super::car_lift_car::{AT, id, spawn};
use super::damage_fixture::truth_files;
use super::harness::Harness;
use crate::entity::save::{SaveInfo, save};
use crate::item::{ItemContainer, container::Accept};
use crate::loot::LootInventory;
use crate::sim::{Content, SimTime};

const HOST: u32 = 0x7600_0001;
const TANK: u32 = 0x7600_0002;
const BOX: u32 = 0x7600_0003;
const TORPEDOES: u32 = 0x7600_0004;
/// Low grade fuel's stand-in, stack 500.
const FUEL: i32 = 760_001;

/// The host prefab of `chain` with `fields`, and the storages its children come from.
fn content(chain: &[&str], fields: Value) -> Content {
    let mut files = truth_files();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut add = |id: u32, name: &str, chain: &[&str], fields: Value| {
        let all = [chain, &["BaseCombatEntity", "BaseEntity"]].concat();
        list.push(json!({"prefabID": id, "path": format!("assets/test/{name}.prefab"), "type": all[0], "typeChain": all, "fields": fields, "flags": 0}));
    };
    add(HOST, "host", chain, fields);
    for (id, name) in [(TANK, "fuel"), (BOX, "box"), (TORPEDOES, "torpedoes")] {
        add(id, name, &["StorageContainer", "DecayEntity"], json!({"startHealth": 100.0, "inventorySlots": 1}));
    }
    files[1] = Value::Array(list).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.push(json!({"itemid": FUEL, "shortname": "test.fuel", "stackable": 500, "flags": "0", "itemType": "Generic", "category": "Resources",
        "condition": {"enabled": false, "max": 0.0}, "components": []}));
    files[3] = Value::Array(items).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

struct Fresh {
    h: Harness,
    host: Entity,
}

impl Fresh {
    fn new(chain: &[&str], fields: Value) -> Self {
        let mut h = Harness::with_content(|_| {}, content(chain, fields));
        h.join(1, 7);
        let host = spawn(h.sim.world_mut(), HOST, AT, None);
        Self { h, host }
    }

    /// A child from `prefab`: its net id.
    fn child(&mut self, prefab: u32) -> u64 {
        let w = self.h.sim.world_mut();
        let e = spawn(w, prefab, AT, Some(self.host));
        id(w, e)
    }

    /// The tank with `amount` fuel: its net id.
    fn tank(&mut self, amount: i32) -> u64 {
        let w = self.h.sim.world_mut();
        let e = spawn(w, TANK, AT, Some(self.host));
        let mut c = ItemContainer::server_initialize(w.resource_mut::<crate::entity::NetIds>().take().0, 1, 0, 0, Accept::Any);
        c.insert(crate::item_create::create(w, FUEL, amount).unwrap()).unwrap();
        w.entity_mut(e).insert(LootInventory(c));
        id(w, e)
    }

    /// What a stranger gets of it.
    fn message(&self) -> ProtoEntity {
        let w = self.h.sim.world();
        let t = w.resource::<SimTime>();
        let info = SaveInfo { for_disk: false, ..SaveInfo::disk(t.seconds(), t.frame) };
        save(w, self.host, info).unwrap()
    }
}

const VEHICLE: [&str; 2] = ["BaseVehicle", "BaseMountable"];

fn vehicle(class: &str, fields: Value) -> Fresh {
    fuelled(&[&[class, "GroundVehicle"][..], &VEHICLE].concat(), fields)
}

fn fuelled(chain: &[&str], fields: Value) -> Fresh {
    let mut all = json!({"startHealth": 300.0, "fuelStoragePrefab": "assets/test/fuel.prefab", "rigidBody": "Rigidbody:body"});
    all.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    Fresh::new(chain, all)
}

#[test]
fn a_bike_names_its_tank_and_how_full_it_is() {
    let mut f = vehicle("Bike", json!({}));
    let tank = f.tank(25);
    let b = f.message().bike.unwrap();
    assert_eq!((b.fuel_storage_id.0, b.fuel_fraction, b.throttle_input, b.time), (tank, 0.25, 0.0, 0.0), "a bike's fuel counts of 100");
}

#[test]
fn a_dpv_names_its_tank_with_its_fuel_in_twelfths() {
    let mut f = fuelled(&["DiverPropulsionVehicle", "BaseMountable"], json!({}));
    let tank = f.tank(250);
    let d = f.message().diver_propulsion_vehicle.unwrap();
    assert_eq!((d.fuel_storage_id.0, d.fuel_amount, d.fuel_ticks), (tank, 250, 6));
}

#[test]
fn a_snowmobile_names_its_tank_and_its_box() {
    let mut f = vehicle("Snowmobile", json!({"itemStoragePrefab": "assets/test/box.prefab"}));
    let (tank, items) = (f.tank(125), f.child(BOX));
    let s = f.message().snowmobile.unwrap();
    assert_eq!((s.fuel_storage_id.0, s.storage_id.0, s.fuel_fraction), (tank, items, 0.25));
}

#[test]
fn a_submarine_names_its_three_storages() {
    let mut f = vehicle("BaseSubmarine", json!({"itemStoragePrefab": "assets/test/box.prefab", "torpedoStoragePrefab": "assets/test/torpedoes.prefab"}));
    let (tank, items, torpedoes) = (f.tank(30), f.child(BOX), f.child(TORPEDOES));
    let s = f.message().submarine.unwrap();
    assert_eq!((s.fuel_storage_id.0, s.item_storage_id.0, s.torpedo_storage_id.0, s.fuel_amount), (tank, items, torpedoes, 30.0));
}

#[test]
fn a_siege_tower_names_the_bridges_it_has() {
    let mut f = vehicle("SiegeTower", json!({"drawBridgePrefab": "assets/test/box.prefab", "drawBridge3Prefab": "assets/test/torpedoes.prefab"}));
    let first = f.child(BOX);
    let t = f.message().siege_tower.unwrap();
    assert_eq!((t.draw_bridge_id.0, t.draw_bridge2_id.0, t.draw_bridge3_id.0), (first, 0, 0));
}

#[test]
fn a_battering_ram_names_its_tank_and_its_head() {
    let mut f = vehicle("BatteringRam", json!({"headPrefab": "assets/test/box.prefab"}));
    let (tank, head) = (f.tank(250), f.child(BOX));
    let r = f.message().battering_ram.unwrap();
    assert_eq!((r.fuel_storage_id.0, r.head_id.0, r.fuel_fraction, r.door_angle), (tank, head, 0.5, 90.0));
}

#[test]
fn a_catapult_names_its_ammo_storage() {
    let mut f = vehicle("Catapult", json!({"ammoStoragePrefab": "assets/test/box.prefab"}));
    let ammo = f.child(BOX);
    assert_eq!(f.message().catapult.unwrap().ammo_storage_id.0, ammo);
}

#[test]
fn a_modular_car_names_its_tank_and_never_its_code() {
    let mut f = vehicle("ModularCar", json!({}));
    let tank = f.tank(100);
    let c = f.message().modular_car.unwrap();
    assert_eq!((c.fuel_storage_id.0, c.fuel_fraction, c.throttle_input, c.brake_input), (tank, 0.2, 0.0, 0.0));
    assert!(c.lock_code.is_none());
    let second = f.message().modular_car.unwrap();
    assert_eq!(second.lock_code.as_deref(), Some(""), "ResetToPool leaves an empty string");
}

#[test]
fn a_loaded_submarine_keeps_its_oxygen_and_rudder() {
    let mut f = vehicle("BaseSubmarine", json!({}));
    let mut record = f.message();
    let s = record.submarine.as_deref_mut().unwrap();
    (s.oxygen, s.rudder) = (0.625, -1.0);
    let w = f.h.sim.world_mut();
    w.entity_mut(f.host).insert(crate::entity::saved::Restored(record));
    crate::vehicle::engine::server_init(w, f.host);
    let s = f.message().submarine.unwrap();
    assert_eq!((s.oxygen, s.rudder), (0.625, -1.0));
}

#[test]
fn a_fish_mount_without_a_fish_says_so() {
    let f = Fresh::new(&["FishMount", "StorageContainer", "DecayEntity"], json!({"startHealth": 100.0, "inventorySlots": 1}));
    assert_eq!(f.message().simple_int.unwrap().value, -1);
}
