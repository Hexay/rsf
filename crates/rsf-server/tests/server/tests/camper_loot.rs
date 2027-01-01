//! A camper's locker, storage and barbecue (`vehicle::camper_loot`, `base::car_oven`), a drone's storage in a safe
//! zone (`loot::drone`) and a transferring ContainerIOEntity (`loot::container_io`).

use bevy_ecs::prelude::*;
use rsf_physics::{quat, v3};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::CamperModule;

use super::car_lift_car::{BOX, CAMPER, DRONE, DRONE_BOX, LOCKER, METAL, OVEN, Rig, TANK, id, spawn};
use super::damage_fixture::player;
use crate::base::{car_oven, flags};
use crate::entity::bounds::eyes_position;
use crate::entity::saved::Restored;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::math::Vec3;
use crate::vector::RpcRead;
use crate::vehicle::camper_loot::{do_server_destroy, get_container, is_on_this_module, rpc_open_locker, rpc_open_storage};
use crate::vehicle::mount::Mounted;
use crate::world::safe_zones::{SafeZone, SafeZones, Shape};

const SEAT: u32 = 0x7500_0005;

struct Camper {
    r: Rig,
    me: Entity,
    at: Vec3,
    module: Entity,
    locker: Entity,
    oven: Entity,
    storage: Entity,
}

impl Camper {
    /// A camper on the car (or on none) with its three containers, `ahead` metres before the player.
    fn new(on_car: bool, ahead: f32) -> Self {
        let mut r = Rig::new(false, false);
        let (me, car) = (player(&r.h, 1), r.car);
        let w = r.w();
        let eyes = eyes_position(w, me);
        let at = Vec3::new(eyes.x + ahead, eyes.y - 1.0, eyes.z);
        let module = spawn(w, CAMPER, at, on_car.then_some(car));
        let [locker, oven, storage] = [LOCKER, OVEN, BOX].map(|p| spawn(w, p, at, Some(module)));
        let [locker_id, bbq_id, storage_id] = [locker, oven, storage].map(|e| NetworkableId(id(w, e)));
        w.get_mut::<Restored>(module).unwrap().0.camper_module = Some(Box::new(CamperModule { bbq_id, locker_id, storage_id }));
        Self { r, me, at, module, locker, oven, storage }
    }

    /// The player on a seat of `parent`'s.
    fn sit(&mut self, parent: Entity) {
        let (me, at) = (self.me, self.at);
        let w = self.r.w();
        let seat = spawn(w, SEAT, at, Some(parent));
        crate::vehicle::mount::mount_player(w, me, seat, at);
        assert!(w.get::<Mounted>(me).is_some());
    }

    fn looted(&mut self) -> Option<Entity> {
        let me = self.me;
        self.r.w().get::<Looting>(me).and_then(|l| l.source)
    }

    fn put(&mut self, e: Entity) {
        let w = self.r.w();
        let item = crate::item_create::create(w, METAL, 5).unwrap();
        w.get_mut::<LootInventory>(e).unwrap().0.items.push(item);
    }
}

#[test]
fn only_a_player_seated_in_the_camper_opens_its_locker_and_storage() {
    let mut c = Camper::new(true, 2.0);
    let (me, module) = (c.me, c.module);
    rpc_open_locker(c.r.w(), me, module);
    rpc_open_storage(c.r.w(), me, module);
    assert_eq!(c.looted(), None, "standing beside it");
    c.sit(module);
    rpc_open_locker(c.r.w(), me, module);
    assert_eq!(c.looted(), Some(c.locker));
    rpc_open_storage(c.r.w(), me, module);
    assert_eq!(c.looted(), Some(c.storage));
}

#[test]
fn a_camper_without_a_car_opens_nothing() {
    let mut c = Camper::new(false, 2.0);
    let (me, module) = (c.me, c.module);
    c.sit(module);
    rpc_open_locker(c.r.w(), me, module);
    assert_eq!(c.looted(), None);
}

#[test]
fn a_seat_elsewhere_counts_inside_the_campers_bounds_only() {
    for (ahead, inside) in [(0.0, true), (12.0, false)] {
        let mut c = Camper::new(true, ahead);
        let (me, module, car) = (c.me, c.module, c.r.car);
        assert!(!is_on_this_module(c.r.w(), module, me), "not seated");
        let w = c.r.w();
        let eyes = eyes_position(w, me);
        let at = Vec3::new(eyes.x, eyes.y - 1.0, eyes.z);
        let seat = spawn(w, SEAT, at, Some(car));
        crate::vehicle::mount::mount_player(w, me, seat, at);
        assert_eq!(is_on_this_module(w, module, me), inside);
    }
}

#[test]
fn the_barbecue_switches_and_opens_for_the_seated_only() {
    let mut c = Camper::new(true, 2.0);
    let (me, module, oven) = (c.me, c.module, c.oven);
    assert!(!car_oven::module_allows(c.r.w(), oven, me));
    // refused before the bool is read: no error
    car_oven::sv_switch(c.r.w(), me, oven, RpcRead(Vec::new())).unwrap();
    assert!(!crate::loot::panel::player_open_loot(c.r.w(), me, oven));
    c.sit(module);
    assert!(car_oven::module_allows(c.r.w(), oven, me));
    assert!(car_oven::sv_switch(c.r.w(), me, oven, RpcRead(Vec::new())).is_err());
    assert!(crate::loot::panel::player_open_loot(c.r.w(), me, oven));
}

#[test]
fn the_lift_shows_locker_barbecue_storage_in_that_order_and_a_destroyed_camper_drops_them() {
    let mut c = Camper::new(true, 2.0);
    let (module, locker, oven, storage) = (c.module, c.locker, c.oven, c.storage);
    assert_eq!(get_container(c.r.w(), module), None);
    for e in [storage, oven, locker] {
        c.put(e);
        assert_eq!(get_container(c.r.w(), module), Some(e));
    }
    do_server_destroy(c.r.w(), module);
    let w = c.r.w();
    for e in [storage, oven, locker] {
        assert!(w.get::<LootInventory>(e).is_none_or(|i| i.0.items.is_empty()));
    }
}

#[test]
fn a_drones_storage_stays_shut_in_a_safe_zone() {
    let mut r = Rig::new(false, false);
    let me = player(&r.h, 1);
    let w = r.w();
    let eyes = eyes_position(w, me);
    let at = Vec3::new(eyes.x + 2.0, eyes.y - 1.0, eyes.z);
    let drone = spawn(w, DRONE, at, None);
    let storage = spawn(w, DRONE_BOX, at, Some(drone));
    let center = v3(at.x, at.y, at.z);
    let zone = SafeZone {
        center,
        radius: 10.0,
        position: center,
        rotation: quat(0.0, 0.0, 0.0, 1.0),
        lossy_scale: v3(1.0, 1.0, 1.0),
        max_depth: 20.0,
        max_altitude: -1.0,
        shape: Shape::Sphere(10.0),
        interest_layers: 0,
    };
    w.insert_resource(SafeZones(vec![zone], Default::default()));
    crate::loot::drone::sv_open_storage(w, me, drone);
    assert!(w.get::<Looting>(me).is_none_or(|l| l.source.is_none()));
    w.insert_resource(SafeZones::default());
    crate::loot::drone::sv_open_storage(w, me, drone);
    assert_eq!(w.get::<Looting>(me).and_then(|l| l.source), Some(storage));
}

#[test]
fn a_transferring_container_io_entity_opens_for_nobody() {
    let mut r = Rig::new(false, false);
    let me = player(&r.h, 1);
    let w = r.w();
    let eyes = eyes_position(w, me);
    let tank = spawn(w, TANK, Vec3::new(eyes.x + 2.0, eyes.y - 1.0, eyes.z), None);
    flags::set(w, tank, flags::TRANSFERRING, true);
    assert!(!crate::loot::container_io::player_open_loot(w, me, tank));
    flags::set(w, tank, flags::TRANSFERRING, false);
    assert!(crate::loot::container_io::player_open_loot(w, me, tank));
}
