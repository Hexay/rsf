//! `VehicleModuleTaxi.RPC_KickPassengers`: the driver, the button behind them, puts the passengers out.

use bevy_ecs::prelude::*;
use serde_json::{Value, json};

use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, player};
use super::held_tools::{call, content_with};
use crate::math::Vec3;
use crate::truth::Prefabs;
use crate::truth::field_poses::FieldPoses;
use crate::vehicle::mount::{mount_player, mounted_on};
use crate::vehicle::spawned::MountPointSeats;

const CAR: u32 = 0x7714_0001;
const TAXI: u32 = 0x7714_0002;
const DRIVER: u32 = 0x7714_0003;
const PASSENGER: u32 = 0x7714_0004;

fn path(id: u32) -> String {
    format!("assets/test/taxi{id:x}.prefab")
}

fn add_prefabs(entities: &mut Vec<Value>, components: &mut Vec<Value>) {
    for id in [CAR, TAXI, DRIVER, PASSENGER] {
        let bounds = json!({"center": {"x": 0.0, "y": 0.5, "z": 0.0}, "extents": {"x": 0.2, "y": 0.5, "z": 0.2}});
        components.push(json!({"prefabID": id, "path": path(id), "bounds": bounds, "components": [
            {"$type": "MountPoints", "dismountPositions": [{"x": 2.0, "y": 0.0, "z": 0.0}]}]}));
    }
    let point = |i: u32| json!([{"prefab": path(i), "isDriver": i == DRIVER}]);
    for (id, chain, points) in [
        (CAR, &["ModularCar", "BaseModularVehicle", "GroundVehicle", "BaseVehicle"][..], json!([])),
        (TAXI, &["VehicleModuleTaxi", "VehicleModuleStorage", "VehicleModuleSeating", "BaseVehicleModule", "BaseVehicle"], point(PASSENGER)),
        (DRIVER, &["BaseVehicleSeat", "BaseVehicleMountPoint"], json!([])),
        (PASSENGER, &["BaseVehicleSeat", "BaseVehicleMountPoint"], json!([])),
    ] {
        let all = [chain, &["BaseMountable", "BaseCombatEntity", "BaseEntity"]].concat();
        entities.push(json!({"prefabID": id, "path": path(id), "type": all[0], "typeChain": all, "flags": 0,
            "fields": {"startHealth": 100.0, "maxMountDistance": 2.5, "mountPoints": points}}));
    }
}

/// A at the wheel, B in the taxi module `behind` metres behind the wheel: the module, B's seat.
fn ride(behind: f32) -> (Fight, Entity, Entity) {
    let mut f = Fight::with(content_with(add_prefabs));
    let button = json!({"activeSelf": true, "center": ["00000000", "3f9b469a", "3f0ccccd"], "collider": "SphereCollider",
        "localPosition": ["00000000", "00000000", "00000000"], "localRotation": ["00000000", "00000000", "00000000", "3f800000"],
        "lossyScale": ["3f800000", "3f800000", "3f800000"], "path": "KickButtonInteraction", "radius": "3dcccccd", "type": "SphereCollider"});
    let poses = json!({"prefabs": [{"prefabID": TAXI, "path": path(TAXI), "fields": {"kickButtonCollider": button}}]});
    let (a, b) = (player(&f.h, 1), player(&f.h, 2));
    let p = f.a_pos;
    let w = f.h.sim.world_mut();
    w.resource_mut::<Prefabs>().field_poses = std::sync::Arc::new(FieldPoses::from_json(&poses.to_string()).unwrap());
    let at = Vec3::new(p.x, p.y, p.z);
    let back = Vec3::new(p.x, p.y, p.z - behind);
    let car = spawn(w, CAR, at, None);
    let wheel = spawn(w, DRIVER, at, Some(car));
    let taxi = spawn(w, TAXI, back, Some(car));
    let seat = spawn(w, PASSENGER, back, Some(taxi));
    w.entity_mut(taxi).insert(MountPointSeats(vec![(0, seat)]));
    mount_player(w, a, wheel, p);
    mount_player(w, b, seat, p);
    assert_eq!((mounted_on(w, wheel), mounted_on(w, seat)), (Some(a), Some(b)));    (f, taxi, seat)
}

fn kick(f: &mut Fight, taxi: Entity) {
    let target = id(f.h.sim.world(), taxi);
    call(f, target, "VehicleModuleTaxi.RPC_KickPassengers", vec![]);
}

#[test]
fn the_driver_puts_the_passenger_out() {
    let (mut f, taxi, seat) = ride(1.2);
    kick(&mut f, taxi);
    assert_eq!(mounted_on(f.h.sim.world(), seat), None);
}

#[test]
fn a_button_in_front_of_the_driver_does_nothing() {
    let (mut f, taxi, seat) = ride(0.0);
    kick(&mut f, taxi);
    assert!(mounted_on(f.h.sim.world(), seat).is_some());
}

/// A before a car of two taxi modules: the first one's seat half a metre to the side of A's aim, the second's on it.
fn two_modules() -> (Fight, Entity, Entity) {
    let mut f = Fight::with(content_with(add_prefabs));
    let p = f.a_pos;
    let w = f.h.sim.world_mut();
    let car = spawn(w, CAR, p, None);
    let [side, ahead] = [0.5, 0.0].map(|x| {
        let at = Vec3::new(p.x + x, p.y + 0.5, p.z + 1.0);
        let module = spawn(w, TAXI, at, Some(car));
        let seat = spawn(w, PASSENGER, at, Some(module));
        w.entity_mut(module).insert(MountPointSeats(vec![(0, seat)]));
        seat
    });
    (f, side, ahead)
}

#[test]
fn a_mount_request_takes_the_nearest_seat_of_the_whole_car() {
    let (mut f, side, ahead) = two_modules();
    let target = id(f.h.sim.world(), side);
    call(&mut f, target, "BaseMountable.RPC_WantsMount", vec![]);
    let w = f.h.sim.world();
    assert_eq!((mounted_on(w, side), mounted_on(w, ahead)), (None, Some(player(&f.h, 1))));
}

#[test]
fn a_mount_request_on_a_module_stays_in_the_module() {
    let (mut f, side, ahead) = two_modules();
    let module = crate::children::parent_of(f.h.sim.world(), side).unwrap();
    let target = id(f.h.sim.world(), module);
    call(&mut f, target, "BaseMountable.RPC_WantsMount", vec![]);
    let w = f.h.sim.world();
    assert_eq!((mounted_on(w, side), mounted_on(w, ahead)), (Some(player(&f.h, 1)), None));
}

#[test]
fn a_seat_swap_reaches_the_other_module() {
    let (mut f, side, ahead) = two_modules();
    let (a, p) = (player(&f.h, 1), f.a_pos);
    mount_player(f.h.sim.world_mut(), a, side, p);
    super::death_marker::console(&mut f.h, 1, "vehicle.swapseats");
    let w = f.h.sim.world();
    assert_eq!((mounted_on(w, side), mounted_on(w, ahead)), (None, Some(a)));
}

#[test]
fn a_player_beside_the_car_puts_nobody_out() {
    let (mut f, taxi, seat) = ride(1.2);
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let wheel = w.get::<crate::vehicle::Mounted>(a).unwrap().seat;
    crate::vehicle::dismount::dismount_player(w, a, wheel, None);
    kick(&mut f, taxi);
    assert!(mounted_on(f.h.sim.world(), seat).is_some());
}
