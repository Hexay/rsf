//! `RPC_Equip` of a camper's locker: refused while its module is on no vehicle (`base::locker`).

use bevy_ecs::prelude::*;

use super::car_lift_car::{LOCKER, METAL, Rig, TRUNK, spawn};
use super::damage_fixture::player;
use crate::base::locker::rpc_equip;
use crate::entity::bounds::eyes_position;
use crate::entity::guards::is_visible;
use crate::entity::inventory::PlayerInventory;
use crate::item::moves::BELT;
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::truth::ItemDefinitions;

/// Whether an equip of the first set puts the player's belt item into a locker on a module, on the car or not.
fn equips(on_car: bool) -> bool {
    let mut r = Rig::new(false, false);
    let (me, car) = (player(&r.h, 1), r.car);
    let w = r.w();
    let eyes = eyes_position(w, me);
    let at = Vec3::new(eyes.x + 2.0, eyes.y - 1.0, eyes.z);
    let module = spawn(w, TRUNK, at, on_car.then_some(car));
    let locker = spawn(w, LOCKER, at, Some(module));
    assert!(is_visible(w, locker, me, 3.0), "the player sees the locker");
    let item = crate::item_create::create(w, METAL, 5).unwrap();
    let uid = item.uid;
    w.resource_scope(|w, defs: Mut<ItemDefinitions>| {
        w.get_mut::<PlayerInventory>(me).unwrap().containers.give(&defs, item, Some(BELT)).unwrap();
    });
    rpc_equip(w, me, locker, &0i32.to_le_bytes()).unwrap();
    w.get::<LootInventory>(locker).unwrap().0.items.iter().any(|i| i.uid == uid)
}

#[test]
fn a_locker_on_a_module_without_a_car_equips_nothing() {
    assert!(equips(true));
    assert!(!equips(false));
}
