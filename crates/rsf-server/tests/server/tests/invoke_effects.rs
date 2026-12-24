//! Scheduled methods seen through their effect: each comes due on a live server's `InvokeHandler`
//! (`entity::invoke_actions`), nothing calls the body directly. Also the fixture of
//! `junk_pile_effects` and `vehicle_decay_effects`.

use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};
use serde_json::{Value, json};

use super::damage_fixture::truth_files;
use super::harness::Harness;
use crate::base::flags::{self, RESERVED10};
use crate::combat::hit::HitInfo;
use crate::entity::invoke_handler::InvokeHandler;
use crate::math::Vec3;
use crate::sim::Content;
use crate::truth::Prefabs;
use crate::truth::field_poses::FieldPoses;

pub const WORKCART: u32 = 0x7500_0001;
pub const LAND_PILE: u32 = 0x7500_0002;
pub const WATER_PILE: u32 = 0x7500_0003;
pub const CRATE: u32 = 0x7500_0004;
pub const SCIENTIST_CRATE: u32 = 0x7500_0005;
pub const BAG: u32 = 0x7500_0006;
pub const CAR: u32 = 0x7500_0007;
pub const BIKE: u32 = 0x7500_0008;
pub const HELI: u32 = 0x7500_0009;
pub const BALLOON: u32 = 0x7500_000a;
pub const ROWBOAT: u32 = 0x7500_000b;
pub const TUG: u32 = 0x7500_000c;
pub const SUB: u32 = 0x7500_000d;
pub const HORSE: u32 = 0x7500_000e;
pub const WAGON: u32 = 0x7500_000f;
pub const SEAT: u32 = 0x7500_0010;

const COMBAT: [&str; 2] = ["BaseCombatEntity", "BaseEntity"];
const VEHICLE: [&str; 4] = ["BaseVehicle", "BaseMountable", "BaseCombatEntity", "BaseEntity"];

fn content() -> Content {
    let mut files = truth_files();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut add = |id: u32, own: &[&str], base: &[&str], fields: Value| {
        let chain = [own, base].concat();
        list.push(json!({"prefabID": id, "path": format!("assets/test/{id:x}.prefab"), "type": chain[0], "typeChain": chain, "fields": fields, "flags": 0}));
    };
    let health = json!({"startHealth": 500.0});
    add(WORKCART, &["TrainEngine", "TrainCar"], &VEHICLE, json!({"startHealth": 800.0, "decayTimeMultiplier": 1.0}));
    add(WAGON, &["TrainCar"], &VEHICLE, json!({"startHealth": 800.0, "decayTimeMultiplier": 4.0}));
    add(SEAT, &["BaseVehicleSeat", "BaseVehicleMountPoint"], &VEHICLE[1..], health.clone());
    add(LAND_PILE, &["JunkPile"], &["BaseEntity"], json!({}));
    add(WATER_PILE, &["JunkPileWater", "JunkPile"], &["BaseEntity"], json!({}));
    add(CRATE, &["StorageContainer"], &COMBAT, health.clone());
    add(SCIENTIST_CRATE, &["StorageContainer"], &COMBAT, health.clone());
    add(BAG, &["SleepingBag", "DecayEntity"], &COMBAT, health.clone());
    add(CAR, &["ModularCar", "BaseModularVehicle", "GroundVehicle"], &VEHICLE, json!({"startHealth": 500.0, "moduleSockets": [{}, {}]}));
    add(BIKE, &["Bike", "GroundVehicle"], &VEHICLE, json!({"startHealth": 500.0, "poweredBy": "Fuel"}));
    add(HELI, &["Minicopter", "PlayerHelicopterWithFlares", "PlayerHelicopter", "BaseHelicopter"], &VEHICLE, health.clone());
    add(BALLOON, &["HotAirBalloon"], &COMBAT, health.clone());
    add(ROWBOAT, &["MotorRowboat", "BaseBoat"], &VEHICLE, health.clone());
    add(TUG, &["Tugboat", "MotorRowboat", "BaseBoat"], &VEHICLE, health.clone());
    add(SUB, &["BaseSubmarine"], &VEHICLE, health.clone());
    add(HORSE, &["RidableHorse"], &VEHICLE, health);
    files[1] = Value::Array(list).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

/// A sim whose scheduled methods run on the handler, as on a live server.
pub fn live() -> Harness {
    let mut h = Harness::with_content(|_| {}, content());
    h.sim.world_mut().insert_resource(InvokeHandler::default());
    h
}

pub fn spawn(w: &mut World, prefab: u32, at: Vec3) -> Entity {
    let e = crate::entity::spawn::spawn_prefab(w, prefab, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    e
}

pub fn stay(h: &mut Harness, secs: u32) {
    for _ in 0..secs {
        h.advance(Duration::from_secs(1));
    }
}

#[test]
fn a_damaged_train_engine_recovers_after_10_s() {
    let mut h = live();
    let at = Vec3::new(5.0, 1.0, 5.0);
    let w = h.sim.world_mut();
    let zero = json!(["00000000", "00000000", "00000000"]);
    let one = json!(["3f800000", "3f800000", "3f800000"]);
    let col = json!({"type": "BoxCollider", "collider": "BoxCollider", "path": "engine", "activeSelf": true, "localPosition": zero,
        "localRotation": ["00000000", "00000000", "00000000", "3f800000"], "lossyScale": one, "center": zero, "size": one});
    let poses = json!({"prefabs": [{"path": "", "prefabID": WORKCART, "fields": {"engineWorldCol": col}}]}).to_string();
    w.resource_mut::<Prefabs>().field_poses = Arc::new(FieldPoses::from_json(&poses).unwrap());
    let e = spawn(w, WORKCART, at);
    let mut info = HitInfo::default();
    info.damage_types.0[0] = 151.0;
    crate::vehicle::engine::train_damage::hurt(w, e, &info);
    assert!(flags::has(w, e, RESERVED10), "past engineDamageToSlow");
    stay(&mut h, 9);
    assert!(flags::has(h.sim.world(), e, RESERVED10), "slowed for engineSlowedTime");
    stay(&mut h, 3);
    assert!(!flags::has(h.sim.world(), e, RESERVED10));
}
