//! A client's RPC messages at a locked car: the keycode at its fuel, doors and storage, and the plain opens,
//! with the checks vanilla makes before each (`vehicle::keycode`, `vehicle::loot`).

use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};
use rsf_net::{Packet, Payload, RpcMessage, TickStream};
use serde_json::{Value, json};

use super::base_harness::string_arg;
use super::damage_fixture::{player, truth_files};
use super::harness::{Harness, packets, tick};
use crate::base::flags::{ON, RESERVED10};
use crate::combat::health_port::{get_health, set_health};
use crate::combat::hurt::Combat;
use crate::combat::wounded::WOUNDED;
use crate::deployable::ctx;
use crate::entity::Networkable;
use crate::entity::player::{Player, life};
use crate::loot::panel::{Looting, clear};
use crate::math::Vec3;
use crate::sim::Content;
use crate::vehicle::modular_car::lock;
use crate::vehicle::mount::mounted_on;

mod contents;
mod seats;
mod tower;
mod turret;
mod usables;
mod windows;

const CAR: u32 = 0x7400_0001;
const FUEL: u32 = 0x7400_0002;
const COCKPIT: u32 = 0x7400_0003;
const SEAT: u32 = 0x7400_0004;
const TRUNK: u32 = 0x7400_0005;
const BOX: u32 = 0x7400_0006;
const CODE_ENTRY_FAILED: u32 = 0x7400_0007;
const TOWER: u32 = 0x7400_0008;
const TURRET: u32 = 0x7400_0009;
const TURRET_SEAT: u32 = 0x7400_000a;
const FUEL_PATH: &str = "assets/test/fuel.prefab";
const SEAT_PATH: &str = "assets/test/seat.prefab";
const OPEN_FUEL: &str = "ModularCar.RPC_OpenFuel";
const FUEL_CODE: &str = "ModularCar.RPC_OpenFuelWithKeycode";
const MOUNT_CODE: &str = "ModularCar.RPC_TryMountWithKeycode";
const OPEN_BOX: &str = "VehicleModuleStorage.RPC_Open";
const BOX_CODE: &str = "VehicleModuleStorage.RPC_TryOpenWithKeycode";
const DESTROY_LOCK: &str = "VehicleModuleSeating.RPC_DestroyLock";

const NEAR: Vec3 = Vec3::new(5.0, 1.0, 4.0);
/// Past every 3 m check, inside the car's network range.
const FAR: Vec3 = Vec3::new(5.0, 1.0, 15.0);

pub(super) fn rpc_id(key: &str) -> u32 {
    *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0
}

fn content() -> Content {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    pool["byName"]["codeentryfailed"] = json!(CODE_ENTRY_FAILED);
    pool["byName"]["rpc_openfuel"] = json!(rpc_id(OPEN_FUEL));
    files[0] = pool.to_string();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut add = |id: u32, path: &str, own: &[&str], base: &[&str], fields: Value| {
        let chain = [own, base].concat();
        list.push(json!({"prefabID": id, "path": path, "type": chain[0], "typeChain": chain, "fields": fields, "flags": 0}));
    };
    const VEHICLE: [&str; 4] = ["BaseVehicle", "BaseMountable", "BaseCombatEntity", "BaseEntity"];
    const STORAGE: [&str; 4] = ["StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"];
    let car = json!({"startHealth": 300.0, "fuelStoragePrefab": FUEL_PATH, "rigidBody": "Rigidbody:car"});
    add(CAR, "assets/test/car.prefab", &["ModularCar", "BaseModularVehicle", "GroundVehicle"], &VEHICLE, car);
    let cockpit = json!({"startHealth": 200.0, "seating": {"doorsAreLockable": true}, "mountPoints": [{"isDriver": true, "prefab": SEAT_PATH}]});
    add(COCKPIT, "assets/test/cockpit.prefab", &["VehicleModuleSeating", "BaseVehicleModule"], &VEHICLE, cockpit);
    add(SEAT, SEAT_PATH, &["ModularCarSeat", "MouseSteerableSeat", "BaseVehicleSeat", "BaseVehicleMountPoint"], &VEHICLE[1..], json!({"startHealth": 100.0}));
    add(TRUNK, "assets/test/trunk.prefab", &["VehicleModuleStorage", "VehicleModuleSeating", "BaseVehicleModule"], &VEHICLE, json!({"startHealth": 200.0, "mountPoints": [{"prefab": SEAT_PATH}]}));
    add(TOWER, "assets/test/tower.prefab", &["SiegeTower", "BaseSiegeWeapon", "GroundVehicle"], &VEHICLE, json!({"startHealth": 300.0, "uprightAngle": 0.6}));
    add(TURRET, "assets/test/turret.prefab", &["MountedWeapon"], &VEHICLE[2..], json!({"startHealth": 300.0, "_weapon": "Item:gun", "_flipPitch": false}));
    let aim = json!({"startHealth": 100.0, "yawClamp": {"x": -50.0, "y": 50.0}, "pitchClamp": {"x": -5.0, "y": 30.0}});
    add(TURRET_SEAT, "assets/test/turretseat.prefab", &["MountedWeaponSeat", "BaseVehicleSeat"], &VEHICLE[1..], aim);
    add(FUEL, FUEL_PATH, &[], &STORAGE,json!({"startHealth": 100.0, "inventorySlots": 1}));
    add(BOX, "assets/test/box.prefab",&[], &STORAGE, json!({"startHealth": 100.0, "inventorySlots": 6}));
    files[1] = Value::Array(list).to_string();
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    let points = json!([{"$type": "MountPoints", "dismountPositions": [{"x": 2.0, "y": 0.0, "z": 0.0}]}]);
    let bounds = json!({"center": {"x": 0.0, "y": 1.0, "z": 0.0}, "extents": {"x": 1.0, "y": 1.0, "z": 1.5}});
    let small = json!({"center": {"x": 0.0, "y": 0.5, "z": 0.0}, "extents": {"x": 0.2, "y": 0.5, "z": 0.2}});
    c["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": SEAT, "path": SEAT_PATH, "bounds": small, "components": points}));
    c["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": CAR, "path": "assets/test/car.prefab", "bounds": bounds, "components": points}));
    c["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": TOWER, "path": "assets/test/tower.prefab", "bounds": bounds, "components": []}));
    files[2] = c.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

/// What a message did.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Did {
    Nothing,
    Refused,
    Opened(Entity),
}

struct Car {
    h: Harness,
    ticks: TickStream,
    me: Entity,
    car: Entity,
    fuel: Entity,
    cockpit: Entity,
    seat: Entity,
    trunk: Entity,
    store: Entity,
}

impl Car {
    /// A car locked `1234` by someone else, the awake player beside it.
    fn locked() -> Self {
        Self::locked_in(|_| {})
    }

    /// [`Car::locked`] in a world `prepare`d before the car spawns.
    fn locked_in(prepare: impl FnOnce(&mut World)) -> Self {
        let mut h = Harness::with_content(|_| {}, content());
        h.join(1, 7);
        let me = player(&h, 1);
        let start = crate::entity::bounds::position(h.sim.world(), me).unwrap();
        let (ticks, _) = h.wake(1, Vec3::new(start.x, start.y, start.z));
        let w = h.sim.world_mut();
        prepare(w);
        // a live server's invokes run by method name (`entity::invoke_actions`)
        w.insert_resource(crate::entity::invoke_handler::InvokeHandler::default());
        crate::entity::antihack::teleport(w, me, NEAR);
        let mut spawn = |prefab: u32, parent: Option<Entity>| {
            let e = crate::entity::spawn::spawn_prefab(w, prefab, Vec3::new(5.0, 1.0, 5.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
            crate::lifecycle::server_init(w, e);
            if parent.is_some() {
                crate::children::parenting::set_parent(w, e, parent, 0, true, false);
            }
            e
        };
        let car = spawn(CAR, None);
        let (fuel, cockpit, trunk) = (spawn(FUEL, Some(car)), spawn(COCKPIT, Some(car)), spawn(TRUNK, Some(car)));
        let (seat, store) = (spawn(SEAT, Some(cockpit)), spawn(BOX, Some(trunk)));
        assert!(lock::try_add_a_lock(w, car, "1234", 42));
        h.advance(Duration::from_millis(200));
        Self { h, ticks, me, car, fuel, cockpit, seat, trunk, store }
    }

    fn world(&mut self) -> &mut World {
        self.h.sim.world_mut()
    }

    fn send(&mut self, target: Entity, key: &str, code: Option<&str>) -> Did {
        let me = self.me;
        clear(self.world(), me);
        let [entity, car] = [target, self.car].map(|e| self.h.sim.world().get::<Networkable>(e).unwrap().id.0);
        let m =RpcMessage { entity, name_id: rpc_id(key), args: code.map_or_else(Vec::new, string_arg) };
        let mut out = self.h.send(1, m.encode().unwrap());
        out.extend(self.h.advance(Duration::from_millis(200)));
        let refused = packets(&out, 1).iter().any(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == CODE_ENTRY_FAILED && r.entity == car));
        match self.world().get::<Looting>(me).and_then(|l| l.source) {
            Some(e) => Did::Opened(e),
            None if refused => Did::Refused,
            None => Did::Nothing,
        }
    }

    fn at(&mut self, at: Vec3) {
        let me = self.me;
        crate::entity::antihack::teleport(self.world(), me, at);
    }

    /// `secs` beside the car, a tick a second, in good health.
    fn stay(&mut self, secs: u32) {
        for _ in 0..secs {
            self.heal();
            let t = tick(&mut self.ticks, NEAR, Vec3::ZERO);
            self.h.send(1, t);
            self.h.advance(Duration::from_secs(1));
        }
    }

    fn whitelisted(&mut self) -> bool {
        let (car, me) = (self.car, self.me);
        lock::has_lock_permission(self.world(), car, me)
    }

    fn health(&mut self) -> f32 {
        let me = self.me;
        get_health(self.world(), me)
    }

    fn heal(&mut self) {
        let me = self.me;
        set_health(self.world(), me, 100.0);
    }
}

#[test]
fn the_fuel_tank_opens_to_the_code_alone() {
    let mut c = Car::locked();
    c.heal();
    let (car, fuel) = (c.car, c.fuel);
    assert_eq!(c.send(car, OPEN_FUEL, None), Did::Nothing, "no rights");
    let hp = c.health();
    assert_eq!(c.send(car, FUEL_CODE, Some("0000")), Did::Refused);
    assert!((hp - c.health() - 5.0).abs() < 0.5, "a wrong code shocks for 5: {hp} to {}", c.health());
    assert!(!c.whitelisted());
    assert_eq!(c.send(car, FUEL_CODE, Some("1234")), Did::Opened(fuel));
    assert_eq!(c.send(car, OPEN_FUEL, None), Did::Opened(fuel), "whitelisted");
    ctx::set(c.world(), car, ON, true);
    assert_eq!(c.send(car, OPEN_FUEL, None), Did::Nothing, "the engine runs");
}

/// `RPC_OpenFuelWithKeycode` has no distance attribute: the code counts from anywhere, the tank is 3 m away.
#[test]
fn a_far_right_code_whitelists_but_opens_no_tank() {
    let mut c = Car::locked();
    c.at(FAR);
    let (car, fuel) = (c.car, c.fuel);
    assert_eq!(c.send(car, FUEL_CODE, Some("1234")), Did::Nothing);
    assert!(c.whitelisted());
    c.at(NEAR);
    assert_eq!(c.send(car, OPEN_FUEL, None), Did::Opened(fuel));
}

#[test]
fn the_storage_opens_to_the_code_within_3_m() {
    let mut c = Car::locked();
    c.heal();
    let (trunk, store) = (c.trunk, c.store);
    assert_eq!(c.send(trunk, OPEN_BOX, None), Did::Nothing, "no rights");
    assert_eq!(c.send(trunk, BOX_CODE, Some("0000")), Did::Refused);
    c.at(FAR);
    let hp = c.health();
    assert_eq!(c.send(trunk, BOX_CODE, Some("0000")), Did::Nothing, "MaxDistance(3)");
    assert_eq!(c.send(trunk, BOX_CODE, Some("1234")), Did::Nothing, "MaxDistance(3)");
    assert!(!c.whitelisted() && c.health() >= hp);
    c.at(NEAR);
    assert_eq!(c.send(trunk, BOX_CODE, Some("1234")), Did::Opened(store));
    assert_eq!(c.send(trunk, OPEN_BOX, None), Did::Opened(store), "whitelisted");
    c.at(FAR);
    assert_eq!(c.send(trunk, OPEN_BOX, None), Did::Nothing, "MaxDistance(3)");
}

/// The code and fuel handlers ask only whether the player is dead (`HasLockPermission`); a wounded one loots.
#[test]
fn a_dead_player_opens_nothing_a_wounded_one_does() {
    let mut c = Car::locked();
    let (car, me, fuel, trunk, store) = (c.car, c.me, c.fuel, c.trunk, c.store);
    assert_eq!(c.send(car, FUEL_CODE, Some("1234")), Did::Opened(fuel));
    c.world().get_mut::<Player>(me).unwrap().lifestate = life::DEAD;
    for (target, key, code) in [(car, OPEN_FUEL, None), (car, FUEL_CODE, Some("1234")), (trunk, OPEN_BOX, None), (trunk, BOX_CODE, Some("1234"))] {
        assert_eq!(c.send(target, key, code), Did::Nothing, "dead: {key}");
    }
    let mut p = c.world().get_mut::<Player>(me).unwrap();
    (p.lifestate, p.flags) = (life::ALIVE, p.flags | WOUNDED);
    assert_eq!(c.send(car, OPEN_FUEL, None), Did::Opened(fuel));
    assert_eq!(c.send(trunk, OPEN_BOX, None), Did::Opened(store));
}

#[test]
fn eight_wrong_codes_lock_everyone_out_for_900_s() {
    let mut c = Car::locked();
    let (car, fuel, trunk) = (c.car, c.fuel, c.trunk);
    for n in 0..8 {
        c.heal();
        assert!(!ctx::has(c.world(), car, RESERVED10), "blocked after {n}");
        let hp = c.health();
        assert_eq!(c.send(car, FUEL_CODE, Some("0000")), Did::Refused);
        assert!((hp - c.health() - 5.0 * (n + 1) as f32).abs() < 0.5, "shock {n}: {hp} to {}", c.health());
    }
    c.heal();
    assert!(ctx::has(c.world(), car, RESERVED10));
    let hp = c.health();
    assert_eq!(c.send(car, FUEL_CODE, Some("1234")), Did::Refused, "the right code too");
    assert_eq!(c.send(trunk, BOX_CODE, Some("1234")), Did::Refused, "at every handler");
    assert!(c.health() > hp - 0.5 && !c.whitelisted(), "no shock while blocked");
    c.stay(890);
    assert!(ctx::has(c.world(), car, RESERVED10));
    c.stay(20);
    assert!(!ctx::has(c.world(), car, RESERVED10));
    assert_eq!(c.send(car, FUEL_CODE, Some("1234")), Did::Opened(fuel));
}

#[test]
fn a_wrecked_cockpit_gives_up_the_lock() {
    let mut c = Car::locked();
    let (car, cockpit, trunk, fuel) = (c.car, c.cockpit, c.trunk, c.fuel);
    let hp = |c: &mut Car, e: Entity, hp: f32| c.world().get_mut::<Combat>(e).unwrap().health = hp;
    c.send(cockpit, DESTROY_LOCK, None);
    assert!(lock::has_a_lock(c.world(), car), "a whole cockpit");
    hp(&mut c, trunk, 10.0);
    c.send(trunk, DESTROY_LOCK, None);
    assert!(lock::has_a_lock(c.world(), car), "no driver's seat");
    hp(&mut c, cockpit, 40.0);
    c.at(FAR);
    c.send(cockpit, DESTROY_LOCK, None);
    assert!(lock::has_a_lock(c.world(), car), "MaxDistance(3)");
    c.at(NEAR);
    c.send(cockpit, DESTROY_LOCK, None);
    assert!(!lock::has_a_lock(c.world(), car), "a fifth of its health");
    assert_eq!(c.send(car, FUEL_CODE, Some("1234")), Did::Refused, "no lock: every code is refused");
    assert_eq!(c.send(car, OPEN_FUEL, None), Did::Opened(fuel), "and the tank is open to all");
}
