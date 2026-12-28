//! A cuffed player put on a seat or moved between seats (`RPC_ReqForceMountNearest`, `RPC_ReqForceSwapSeat`).

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part, PartShape};
use rsf_physics::v3;
use serde_json::{Value, json};

use super::car_lift_car::spawn;
use super::damage_fixture::{Fight, player};
use super::held_tools::{CUFFS, content_with, holding_in};
use super::restrained::{at, cuffed_in};
use crate::base::flags;
use crate::entity::saved::Restored;
use crate::math::Vec3;
use crate::physics::Physics;
use crate::vehicle::Mounted;
use crate::vehicle::modular_car::lock;

const CHAIR: u32 = 0x7700_0001;
/// `AllowForceMountWhenRestrained` off.
const THRONE: u32 = 0x7700_0002;
/// Mount points: passenger, passenger, driver.
const WAGON: u32 = 0x7700_0003;
/// Mount points: driver, passenger.
const CART: u32 = 0x7700_0004;
const PASSENGER: u32 = 0x7700_0005;
const DRIVER: u32 = 0x7700_0006;
const TABLE: u32 = 0x7700_0007;
const CAR: u32 = 0x7700_0008;
const MODULE: u32 = 0x7700_0009;
const CAR_SEAT: u32 = 0x7700_000a;
const FORCE_MOUNT:&str = "BasePlayer.RPC_ReqForceMountNearest";
const FORCE_SWAP: &str = "BasePlayer.RPC_ReqForceSwapSeat";

fn path(id: u32) -> String {
    format!("assets/test/seat{id:x}.prefab")
}

fn add_prefabs(entities: &mut Vec<Value>, components: &mut Vec<Value>) {
    for id in [CHAIR, THRONE] {
        let bounds = json!({"center": {"x": 0.0, "y": 0.5, "z": 0.0}, "extents": {"x": 0.2, "y": 0.5, "z": 0.2}});
        components.push(json!({"prefabID": id, "path": path(id), "bounds": bounds, "components": [
            {"$type": "MountPoints", "dismountPositions": [{"x": 2.0, "y": 0.0, "z": 0.0}]}]}));
    }
    let points = |ids: &[u32]| -> Value { ids.iter().map(|&i| json!({"prefab": path(i), "isDriver": i == DRIVER})).collect() };
    for (id, chain, forced, mount_points) in [
        (CHAIR, &["BaseChair"][..], true, json!([])),
        (THRONE, &["BaseChair"], false, json!([])),
        (WAGON, &["BaseVehicle"], true, points(&[PASSENGER, PASSENGER, DRIVER])),
        (CART, &["BaseVehicle"], true, points(&[DRIVER, PASSENGER])),
        (TABLE, &["CardTable", "BaseCardGameEntity", "BaseVehicle"], true, points(&[PASSENGER, PASSENGER])),
        (CAR, &["ModularCar", "BaseModularVehicle", "GroundVehicle", "BaseVehicle"], true, json!([])),
        (MODULE, &["VehicleModuleSeating", "BaseVehicleModule", "BaseVehicle"], true, points(&[CAR_SEAT, CAR_SEAT])),
        (CAR_SEAT, &["ModularCarSeat", "BaseVehicleSeat", "BaseVehicleMountPoint"], true, json!([])),
        (PASSENGER, &["BaseVehicleSeat", "BaseVehicleMountPoint"], true, json!([])),
        (DRIVER, &["BaseVehicleSeat", "BaseVehicleMountPoint"], true, json!([])),
    ] {
        let all = [chain, &["BaseMountable", "BaseCombatEntity", "BaseEntity"]].concat();
        entities.push(json!({"prefabID": id, "path": path(id), "type": all[0], "typeChain": all, "flags": 0,
            "fields": {"startHealth": 100.0, "maxMountDistance": 2.5, "AllowForceMountWhenRestrained": forced, "mountPoints": mount_points,
                "seating": {"doorsAreLockable": true}}}));
    }
}

fn world() -> (Fight, Entity) {
    let mut library = ColliderLibrary::default();
    for id in [CHAIR, THRONE] {
        let shape = PartShape::Box { center: v3(0.0, 0.5, 0.0), size: v3(0.4, 1.0, 0.4) };
        library.insert_prefab(id, vec![Part { layer: 8, exclude_layers: 0, chain: Vec::new(), shape }]);
    }
    let mut content = content_with(add_prefabs);
    content.physics = Some(Physics { library: Arc::new(library), ..Physics::empty() });
    let (f, b, _) = cuffed_in(holding_in(content, CUFFS));
    (f, b)
}

/// `prefab`, `ahead` metres in front of B.
fn place(f: &mut Fight, prefab: u32, ahead: f32) -> Entity {
    let at = Vec3::new(f.b_pos.x, f.b_pos.y, f.b_pos.z + ahead);
    spawn(f.h.sim.world_mut(), prefab, at, None)
}

fn seat(f: &Fight, e: Entity) -> Option<Entity> {
    f.h.sim.world().get::<Mounted>(e).map(|m| m.seat)
}

/// A vehicle with `prefabs` as its seats, B on seat `on`.
fn riding(f: &mut Fight, b: Entity, vehicle: u32, prefabs: &[u32], on: usize) -> Vec<Entity> {
    let v = place(f, vehicle, 1.0);
    let at = Vec3::new(f.b_pos.x, f.b_pos.y, f.b_pos.z + 1.0);
    let w = f.h.sim.world_mut();
    let seats: Vec<_> = prefabs.iter().map(|&p| spawn(w, p, at, Some(v))).collect();
    crate::vehicle::mount::mount_player(w, b, seats[on], f.b_pos);
    assert_eq!(seat(f, b), Some(seats[on]));
    seats
}

#[test]
fn a_cuffed_player_is_put_on_the_nearest_seat() {
    let (mut f, b) = world();
    place(&mut f, CHAIR, 1.6);
    let near = place(&mut f, CHAIR, 0.8);
    at(&mut f, b, FORCE_MOUNT);
    assert_eq!(seat(&f, b), Some(near));
}

#[test]
fn a_seat_that_takes_no_cuffed_player_is_passed_over() {
    let (mut f, b) = world();
    place(&mut f, THRONE, 0.8);
    at(&mut f, b, FORCE_MOUNT);
    assert_eq!(seat(&f, b), None);
    let chair = place(&mut f, CHAIR, 1.6);
    f.wait(0.5);
    at(&mut f, b, FORCE_MOUNT);
    assert_eq!(seat(&f, b), Some(chair));
}

#[test]
fn a_free_player_is_put_nowhere() {
    let (mut f, _) = world();
    let a = player(&f.h, 1);
    place(&mut f, CHAIR, 0.8);
    at(&mut f, a, FORCE_MOUNT);
    assert_eq!(seat(&f, a), None);
}

#[test]
fn a_forced_swap_goes_to_the_first_seat() {
    let (mut f, b) = world();
    let seats = riding(&mut f, b, WAGON, &[PASSENGER, PASSENGER, DRIVER], 1);
    at(&mut f, b, FORCE_SWAP);
    assert_eq!(seat(&f, b), Some(seats[0]));
}

#[test]
fn a_forced_swap_never_gives_the_drivers_seat() {
    let (mut f, b) = world();
    let seats = riding(&mut f, b, CART, &[DRIVER, PASSENGER], 1);
    at(&mut f, b, FORCE_SWAP);
    assert_eq!(seat(&f, b), Some(seats[1]));
}

/// B forced to swap in a centrally locked car whose code only `owner` knows: whether B moved, and the whitelist after.
fn swapped_in_locked_car(owner: u64) -> (bool, Vec<u64>) {
    let (mut f, b) = world();
    let car = place(&mut f, CAR, 1.0);
    let at_car = Vec3::new(f.b_pos.x, f.b_pos.y, f.b_pos.z + 1.0);
    let w = f.h.sim.world_mut();
    let module = spawn(w, MODULE, at_car, Some(car));
    let seats = [(); 2].map(|()| spawn(w, CAR_SEAT, at_car, Some(module)));
    crate::vehicle::mount::mount_player(w, b, seats[1], f.b_pos);
    assert!(lock::try_set_new_code(w, car, "1234", owner));
    flags::set_local(w, car, flags::RESERVED2, true);
    at(&mut f, b, FORCE_SWAP);
    let list = f.h.sim.world().get::<Restored>(car).unwrap().0.modular_car.as_deref().unwrap().whitelist_users.clone();
    (seat(&f, b) == Some(seats[0]), list)
}

#[test]
fn who_knows_the_cars_code_moves_a_cuffed_player_inside() {
    assert_eq!(swapped_in_locked_car(7), (true, vec![7]));
    assert_eq!(swapped_in_locked_car(99), (false, vec![99]));
}

#[test]
fn a_chair_that_is_a_vehicles_seat_is_the_one_mounted() {
    let (mut f, _) = world();
    let a = player(&f.h, 1);
    let pos = f.a_pos;
    let table = spawn(f.h.sim.world_mut(), TABLE, Vec3::new(pos.x, pos.y, pos.z + 1.2), None);
    let mut chair = |ahead: f32| spawn(f.h.sim.world_mut(), CHAIR, Vec3::new(pos.x, pos.y, pos.z + ahead), Some(table));
    let seats = [chair(-1.2), chair(1.2)];
    for s in seats {
        at(&mut f, s, "BaseMountable.RPC_WantsMount");
        assert_eq!(seat(&f, a), Some(s));
        crate::vehicle::dismount::dismount_player_lite(f.h.sim.world_mut(), a, s);
        f.h.sim.world_mut().get_mut::<crate::entity::Transform>(a).unwrap().position = pos;
        f.wait(0.5);
    }
}

#[test]
fn nobody_swaps_seats_at_a_card_table() {
    let (mut f, _) = world();
    let a = player(&f.h, 1);
    let seats = riding(&mut f, a, TABLE, &[PASSENGER, PASSENGER], 1);
    crate::vehicle::swap::try_move_player_to_seat(f.h.sim.world_mut(), a, 0);
    assert_eq!(seat(&f, a), Some(seats[1]));
}

#[test]
fn a_cuffed_player_swaps_no_seats_alone() {
    let (mut f, b) = world();
    let seats = riding(&mut f, b, WAGON, &[PASSENGER, PASSENGER, DRIVER], 1);
    crate::vehicle::swap::try_move_player_to_seat(f.h.sim.world_mut(), b, 0);
    assert_eq!(seat(&f, b), Some(seats[1]));
}
