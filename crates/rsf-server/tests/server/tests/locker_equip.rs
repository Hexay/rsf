//! `RPC_Equip` of a camper's locker: refused while its module is on no vehicle (`base::locker`).

use bevy_ecs::prelude::*;

use rsf_net::Packet;

use super::car_lift_car::{LOCKER, METAL, PHONE, Rig, TRUNK, id, spawn};
use super::damage_fixture::player;
use super::harness::packets;
use crate::base::locker::rpc_equip;
use crate::base::slots::Child;
use crate::entity::associated::entity_of;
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

/// Accept-clocks-v2 #42, #43: the phone's entity goes to the locker with the phone; back out it is
/// unparented first, then parented to the player (two updates).
#[test]
fn a_phones_entity_follows_it_into_the_locker_and_back() {
    let mut r = Rig::new(false, false);
    let me = player(&r.h, 1);
    let w = r.w();
    let eyes = eyes_position(w, me);
    let locker = spawn(w, LOCKER, Vec3::new(eyes.x + 2.0, eyes.y - 1.0, eyes.z), None);
    let phone = crate::item_create::create(w, PHONE, 1).unwrap();
    let e = entity_of(w, &phone).unwrap();
    w.resource_scope(|w, defs: Mut<ItemDefinitions>| {
        w.get_mut::<PlayerInventory>(me).unwrap().containers.give(&defs, phone, Some(BELT)).unwrap();
    });
    let equip = |r: &mut Rig| {
        r.run(2.0);
        rpc_equip(r.w(), me, locker, &0i32.to_le_bytes()).unwrap();
        let parent = r.w().get::<Child>(e).map(|c| c.parent.0);
        let out = r.h.advance(std::time::Duration::from_millis(5));
        let (eid, updates) = (id(r.w(), e), packets(&out, 1));
        let updates = updates.iter().filter(|p| matches!(p, Packet::Entities(m) if m.entity.base_networkable.as_ref().is_some_and(|b| b.uid.0 == eid)));
        (parent, updates.count())
    };
    let (box_id, my_id) = (id(r.w(), locker), id(r.w(), me));
    assert_eq!(equip(&mut r).0, Some(box_id), "in the locker");
    assert_eq!(equip(&mut r), (Some(my_id), 2), "back on the player");
}

#[test]
fn a_locker_on_a_module_without_a_car_equips_nothing() {
    assert!(equips(true));
    assert!(!equips(false));
}
