//! A modular car on a car lift: grabbed, lifted, let go (`deployable::car_lift`).

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_io::garage::LiftState;
use rsf_physics::library::{ColliderLibrary, Part, PartShape};
use rsf_physics::{Quat, Vec3 as PVec3, quat, v3};
use serde_json::{Value, json};

use super::damage_fixture::{player, truth_files};
use super::harness::Harness;
use crate::base::flags;
use crate::deployable::car_lift::host::snap_step;
use crate::deployable::car_lift::platform::{Anim, snap_pose};
use crate::deployable::car_lift::CarLift;
use crate::deployable::car_lift::zone::frame;
use crate::entity::Networkable;
use crate::math::Vec3;
use crate::sim::Content;
use crate::vehicle::engine::Engine;
use crate::vehicle::modular_car::lift_hold;

const LIFT: u32 = 0x7500_0001;
pub(super) const CAR: u32 = 0x7500_0002;
pub(super) const COCKPIT: u32 = 0x7500_0003;
pub(super) const ENGINE: u32 = 0x7500_0004;
pub(super) const COCKPIT_ITEM: i32 = 750_003;
pub(super) const ENGINE_ITEM: i32 = 750_004;
pub(super) const SEAT: u32 = 0x7500_0005;
pub(super) const GEN: u32 = 0x7500_0006;
pub(super) const TRUNK: u32 = 0x7500_0007;
pub(super) const BOX: u32 = 0x7500_0008;
pub(super) const TANK: u32 = 0x7500_0009;
pub(super) const LOCKER: u32 = 0x7500_000a;
pub(super) const CAMPER: u32 = 0x7500_000b;
pub(super) const OVEN: u32 = 0x7500_000c;
pub(super) const DRONE: u32 = 0x7500_000d;
pub(super) const DRONE_BOX: u32 = 0x7500_000e;
pub(super) const TRUNK_ITEM: i32 = 750_007;
pub(super) const METAL: i32 = 750_010;
pub(super) const CRUDE: i32 = 750_011;
pub(super) const PHONE: i32 = 750_012;
const PHONE_ENTITY: u32 = 0x7500_000f;
const LIFT_PATH: &str = "assets/test/lift.prefab";
/// Vehicle_World.
const LAYER: u8 = 13;

pub(super) fn content() -> Content {
    let mut files = truth_files();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut add = |id: u32, name: &str, chain: &[&str], fields: Value| {
        let all = [chain, &["BaseCombatEntity", "BaseEntity"]].concat();
        list.push(json!({"prefabID": id, "path": format!("assets/test/{name}.prefab"), "type": all[0], "typeChain": all, "fields": fields, "flags": 0}));
    };
    let slot = |main: bool| json!({"type": "Electric", "mainPowerSlot": main, "rootConnectionsOnly": false, "niceName": "Power", "wireColour": "Gray", "lineThickness": 0.0});
    const VEHICLE: [&str; 2] = ["BaseVehicle", "BaseMountable"];
    let car = json!({"startHealth": 300.0, "fuelStoragePrefab": "assets/test/fuel.prefab", "rigidBody": "Rigidbody:car", "moduleSockets": [{}, {}],
        "clippingAndVisChecks": true});
    add(LIFT, "lift", &["ModularCarGarage", "ContainerIOEntity", "IOEntity", "DecayEntity"], json!({"ioType": "Electric", "inputs": [slot(true)], "outputs": [], "startHealth": 100.0,
        "lootPanelName": "vehicleediting", "lockResourceCost": {"itemDef": "item:metal.fragments", "amount": 75.0}}));
    add(GEN, "generator", &["ElectricGenerator", "IOEntity", "DecayEntity"], json!({"ioType": "Electric", "electricAmount": 100.0, "inputs": [], "outputs": [slot(false)]}));
    add(CAR, "car", &[&["ModularCar", "BaseModularVehicle", "GroundVehicle"][..], &VEHICLE].concat(), car);
    let cockpit = json!({"startHealth": 200.0, "mountPoints": [{"isDriver": true, "prefab": "assets/test/seat.prefab"}]});
    add(COCKPIT, "cockpit", &[&["VehicleModuleSeating", "BaseVehicleModule"][..], &VEHICLE].concat(), cockpit);
    add(ENGINE, "engine", &[&["VehicleModuleEngine", "BaseVehicleModule"][..], &VEHICLE].concat(), json!({"startHealth": 200.0}));
    add(SEAT, "seat", &["ModularCarSeat", "MouseSteerableSeat", "BaseVehicleSeat", "BaseVehicleMountPoint", "BaseMountable"], json!({"startHealth": 100.0}));
    add(TRUNK, "trunk", &[&["VehicleModuleStorage", "VehicleModuleSeating", "BaseVehicleModule"][..], &VEHICLE].concat(), json!({"startHealth": 200.0}));
    add(BOX, "box", &["StorageContainer", "DecayEntity"], json!({"startHealth": 100.0, "inventorySlots": 6}));
    add(LOCKER, "locker", &["Locker", "StorageContainer", "DecayEntity"], json!({"startHealth": 100.0, "inventorySlots": 42}));
    add(CAMPER, "camper", &[&["VehicleModuleCamper", "VehicleModuleSeating", "BaseVehicleModule"][..], &VEHICLE].concat(), json!({"startHealth": 200.0}));
    let oven = json!({"startHealth": 100.0, "inventorySlots": 12, "fuelSlots": 1, "inputSlots": 4, "outputSlots": 7, "allowByproductCreation": true});
    add(OVEN, "caroven", &["ModularCarOven", "BaseOven", "StorageContainer", "DecayEntity"], oven);
    add(PHONE_ENTITY, "mobileinventory", &["MobileInventoryEntity"], json!({}));
    add(DRONE, "drone",&["Drone", "RemoteControlEntity"], json!({"startHealth": 100.0}));
    add(DRONE_BOX, "dronebox", &["DroneStorage", "StorageContainer", "DecayEntity"], json!({"startHealth": 100.0, "inventorySlots": 1}));
    let tank = json!({"ioType": "LiquidOil", "inputs": [], "outputs": [], "numSlots": 1, "maxStackSize": 2000, "allowedContents": "-1", "startHealth": 100.0});
    add(TANK, "tank", &["LiquidContainerCrude", "LiquidContainer", "ContainerIOEntity", "IOEntity", "DecayEntity"], tank);
    files[1] = Value::Array(list).to_string();
    let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
    // without bounds nothing is ever visible (`guards::visible_ray`)
    let bounds = json!({"center": {"x": 0.0, "y": 1.35, "z": 0.0}, "extents": {"x": 1.5, "y": 1.35, "z": 1.5}});
    let bounded =
        [(LIFT, LIFT_PATH), (LOCKER, "assets/test/locker.prefab"), (CAMPER, "assets/test/camper.prefab"), (DRONE, "assets/test/drone.prefab"), (TANK, "assets/test/tank.prefab")];
    for (id, path) in bounded {
        comps["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": id, "path": path, "bounds": bounds, "components": []}));
    }
    files[2] = comps.to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    for (itemid, name, stack) in [(METAL, "metal.fragments", 1000), (CRUDE, "crude.oil", 500)] {
        items.push(json!({"itemid": itemid, "shortname": name, "stackable": stack, "flags": "0", "itemType": "Generic","category": "Resources",
            "condition": {"enabled": false, "max": 0.0}, "components": []}));
    }
    items.push(json!({"itemid": PHONE, "shortname": "mobilephone", "stackable": 1, "flags": "0", "itemType": "Generic", "category": "Tool",
        "condition": {"enabled": false, "max": 0.0},
        "components": [{"$type": "ItemModAssociatedEntityMobile", "entityPrefab": "assets/test/mobileinventory.prefab"}]}));
    for (itemid, name) in [(COCKPIT_ITEM,"cockpit"), (ENGINE_ITEM, "engine"), (TRUNK_ITEM, "trunk")] {
        items.push(json!({"itemid": itemid, "shortname": format!("vehicle.test.{name}"), "stackable": 1, "category": "Component",
            "condition": {"enabled": true, "max": 200.0, "repairable": true},
            "components": [{"$name": format!("{name}.item"), "$type": "ItemModVehicleModule", "entityPrefab": format!("assets/test/{name}.prefab"), "socketsTaken": 1}]}));
    }
    files[3] = Value::Array(items).to_string();
    let mut truth = crate::truth::parse(&files).unwrap();
    let engine = json!({"$itemid": ENGINE_ITEM, "time": 1.0, "amountToCreate": 1, "ingredients": [{"itemDef": "item:metal.fragments", "amount": 100.0}]});
    truth.blueprints = crate::truth::blueprints::Blueprints::from_json(&json!({"blueprints": [engine]}).to_string(), &truth.items).unwrap();
    crate::truth::car_lift::apply(&mut truth.prefabs, &platform().to_string()).unwrap();
    let mut library = ColliderLibrary::default();
    let shape = PartShape::Box { center: PVec3::ZERO, size: v3(0.8, 0.8, 0.8) };
    library.insert_prefab(CAR, vec![Part { layer: LAYER, exclude_layers: 0, chain: Vec::new(), shape }]);
    let physics = crate::physics::Physics { library: std::sync::Arc::new(library), ..crate::physics::Physics::empty() };
    Content { truth, physics: Some(physics), ..Default::default() }
}

/// An arm hinged at the root, 2 m long, turned up about x by the clip.
fn platform() -> Value {
    let (s, c) = (-0.069_756_47f32, 0.997_564_1f32);
    let one = [1.0, 1.0, 1.0];
    let key = |t: f32, x: f32, w: f32| json!([t, x, 0.0, 0.0, w, s, 0.0, 0.0, c - 1.0, s, 0.0, 0.0, c - 1.0]);
    let arm = json!({"pos": [0.0, 0.5, -2.0], "rot": [0.0, 0.0, 0.0, 1.0], "scale": one, "curve": [key(0.0, 0.0, 1.0), key(1.0, s, c)]});
    let end = json!({"pos": [0.0, 0.0, 2.0], "rot": [0.0, 0.0, 0.0, 1.0], "scale": one});
    json!({LIFT_PATH: {"length": 1.0, "move_time": 1.0, "vehicle_lift": [arm, end], "vehicle_lift_pos": [arm, end],
        "occupant_zone": {"chain": [arm, end], "center": [0.0, 0.0, 0.0], "size": [2.0, 1.0, 2.0], "layers": 1 << LAYER}}})
}

pub(super) struct Rig {
    pub h: Harness,
    pub lift: Entity,
    pub car: Entity,
}

pub(super) const AT: Vec3 = Vec3::new(0.0, 30.0, 0.0);

pub(super) fn spawn(w: &mut World, prefab: u32, at: Vec3, parent: Option<Entity>) -> Entity {
    let e = crate::entity::spawn::spawn_prefab(w, prefab, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    if parent.is_some() {
        crate::children::parenting::set_parent(w, e, parent, 0, true, false);
    }
    e
}

pub(super) fn id(w: &World, e: Entity) -> u64 {
    w.get::<Networkable>(e).unwrap().id.0
}

impl Rig {
    /// A settled lift and a chassis 0.3 m beside its snap point, with a cockpit and an engine if `complete`.
    pub fn new(complete: bool, powered: bool) -> Self {
        let mut h = Harness::with_content(|_| {}, content());
        h.join(1, 7);
        let w = h.sim.world_mut();
        let lift = spawn(w, LIFT, AT, None);
        if powered {
            let g = spawn(w, GEN, AT, None);
            let (g, l) = (id(w, g), id(w, lift));
            crate::io::with_io(w, |io| rsf_io::conn::connect_to(io, g, l, 0, 0));
        }
        let mut r = Rig { h, lift, car: lift };
        r.run(2.0);
        let w = r.h.sim.world_mut();
        let at = Vec3::new(AT.x + 0.3, AT.y + 0.5, AT.z);
        r.car = spawn(w, CAR, at, None);
        if complete {
            let ids = [COCKPIT, ENGINE].map(|p| spawn(w, p, at, Some(r.car))).map(|m| id(w, m));
            crate::vehicle::attached_modules::set_attached(w, r.car, &ids);
        }
        crate::entity::colliders::rebuild_colliders(w, r.car);
        r
    }

    pub fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds * 20.0) as u32 {
            self.h.advance(Duration::from_millis(50));
        }
    }

    pub fn w(&mut self) -> &mut World {
        self.h.sim.world_mut()
    }

    fn lift(&mut self) -> CarLift {
        let e = self.lift;
        self.w().get::<CarLift>(e).unwrap().clone()
    }

    pub fn held(&mut self) -> bool {
        let car = self.car;
        lift_hold::is_kinematic(self.w(), car)
    }

    /// The player in a new driver's seat on the car's first module, 0.3 s later.
    pub fn mount(&mut self) -> Entity {
        let (me, car) = (player(&self.h, 1), self.car);
        let w = self.w();
        let cockpit = crate::vehicle::attached_modules::attached(w, car)[0];
        let seat = spawn(w, SEAT, AT, Some(cockpit));
        crate::vehicle::mount::mount_player(w, me, seat, AT);
        self.run(0.3);
        seat
    }

    pub fn cut_power(&mut self) {
        let lift = self.lift;
        let w = self.w();
        let l = id(w, lift);
        crate::io::with_io(w, |io| rsf_io::conn::clear_connections(io, l));
        self.run(0.2);
    }
}

#[test]
fn a_bare_chassis_is_grabbed_lifted_and_snapped_even_without_power() {
    let mut r = Rig::new(false, false);
    r.run(3.0);
    let (l, held) = (r.lift(), r.held());
    let g = &l.garage;
    assert!(held && g.platform_is_occupied && g.has_editable_occupant && !g.has_driveable_occupant, "{g:?}");
    assert_eq!((g.vehicle_lift_state, l.anim.sampled, l.anim.playing), (LiftState::Up, Some(1.0), false));
    let (lift, car) = (r.lift, r.car);
    let w = r.w();
    let (snap, _) = snap_pose(w, lift).unwrap();
    assert!(snap.y > AT.y + 0.7, "the platform is up: {snap:?}");
    assert_eq!(crate::entity::bounds::position(w, car), Some(snap));
    assert!(lift_hold::is_editable_now(w, car) && flags::has(w, car, flags::RESERVED6));
}

#[test]
fn a_complete_car_needs_power_and_stays_down() {
    let mut r = Rig::new(true, false);
    r.run(1.0);
    assert!(!r.held() && r.lift().garage.has_driveable_occupant);
    let mut r = Rig::new(true, true);
    r.run(1.0);
    assert!(r.held() && r.lift().garage.has_editable_occupant);
    assert_eq!(r.lift().garage.vehicle_lift_state, LiftState::Down);
    let car = r.car;
    assert!(lift_hold::immune_to_decay(r.w(), car));
}

#[test]
fn power_lost_leaves_a_complete_car_held_but_unsnapped() {
    let mut r = Rig::new(true, true);
    r.run(0.2);
    assert!(r.held());
    r.cut_power();
    let car = r.car;
    let at = crate::entity::bounds::position(r.w(), car);
    r.run(1.0);
    assert!(r.held() && !lift_hold::immune_to_decay(r.w(), car));
    assert_eq!(crate::entity::bounds::position(r.w(), car), at);
    let seat = r.mount();
    assert!(!r.held(), "its driver frees it");
    crate::vehicle::dismount::dismount_all_players(r.w(), seat);
    r.run(0.3);
    assert!(!r.held(), "not grabbed again without power");
}

#[test]
fn a_mounted_car_is_let_go_and_grabbed_again_when_empty() {
    let mut r = Rig::new(true, true);
    r.run(1.0);
    let seat = r.mount();
    assert!(!r.held() && !r.lift().garage.has_editable_occupant);
    crate::vehicle::dismount::dismount_all_players(r.w(), seat);
    r.run(0.3);
    assert!(r.held());
}

#[test]
fn a_killed_lift_frees_a_complete_car_and_takes_a_bare_chassis_with_it() {
    for (complete, survives) in [(true, true), (false, false)] {
        let mut r = Rig::new(complete, true);
        r.run(1.0);
        assert!(r.held());
        let (lift, car) = (r.lift, r.car);
        crate::entity::kill::kill(r.w(), lift);
        assert_eq!(r.w().get::<Networkable>(car).is_some(), survives, "complete {complete}");
        assert!(!survives || !r.held());
    }
}

#[test]
fn a_killed_car_empties_the_lift() {
    let mut r = Rig::new(false, true);
    r.run(3.0);
    let car = r.car;
    crate::entity::kill::kill(r.w(), car);
    r.run(2.0);
    let l = r.lift();
    assert!(!l.garage.platform_is_occupied && l.garage.locked_occupant.is_none());
    assert_eq!((l.garage.vehicle_lift_state, l.anim.sampled), (LiftState::Down, Some(0.0)));
}

#[test]
fn a_car_without_a_model_is_never_held() {
    let mut r = Rig::new(false, true);
    let car = r.car;
    r.w().entity_mut(car).remove::<Engine>();
    let at = crate::entity::bounds::position(r.w(), car);
    r.run(1.0);
    assert!(r.lift().garage.platform_is_occupied);
    assert_eq!(crate::entity::bounds::position(r.w(), car), at, "a replay's pinned car keeps its recorded pose");
    frame(r.w());
}

#[test]
fn the_clip_stops_past_its_end_and_reverses_in_place() {
    let mut a = Anim { speed: 1.0, playing: true, ..Default::default() };
    for _ in 0..32 {
        a.advance(0.031_25, 1.0);
    }
    assert_eq!((a.time, a.playing, a.sampled), (1.0, true, Some(1.0)), "still playing at the end");
    a.advance(0.031_25, 1.0);
    assert_eq!((a.time, a.playing, a.sampled), (0.0, false, Some(1.0)));
    let mut a = Anim { time: 0.875, speed: -1.0, playing: true, sampled: None };
    a.advance(0.031_25, 1.0);
    a.speed = 1.0;
    a.advance(0.031_25, 1.0);
    assert_eq!(a.time, 0.875);
}

/// Vanilla's first MagnetSnap step on a car that fell onto a lift (out/porting/lift run, lift D, 2.125 s).
#[test]
fn the_magnet_moves_a_car_as_vanilla_does() {
    let f = f32::from_bits;
    let p = |x, y, z| -> PVec3 { v3(f(x), f(y), f(z)) };
    let q = |x, y, z, w| -> Quat { quat(f(x), f(y), f(z), f(w)) };
    let snap = (p(0x4041_0bac, 0x41be_75bf, 0xc2de_0000), q(0x8000_0000, 0xbf35_04f4, 0x8000_0000, 0xbf35_04f4));
    let car = (p(0x4040_0000, 0x41c0_f8b2, 0xc2de_0000), q(0xaecb_8cb6, 0x3f35_04f5, 0, 0x3f35_04f2));
    let (at, rot) = snap_step(car, snap, snap.0);
    assert_eq!([at.x, at.y, at.z].map(f32::to_bits), [0x4040_3538, 0x41c0_78de, 0xc2de_0000]);
    assert!(rsf_unity::unity::eq(rot, snap.1));
}
