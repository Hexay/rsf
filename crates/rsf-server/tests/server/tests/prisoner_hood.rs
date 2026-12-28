//! `RPC_ReqEquipHood` and `RPC_ReqRemoveHood` as a client sends them at a cuffed player.

use std::time::Duration;

use bevy_ecs::prelude::Entity;

use super::damage_fixture::player;
use super::gun_mods::{LASER, LIGHT, PLAIN, harness};
use super::harness::Harness;
use super::metabolism_fixture::{give, rpc};
use crate::entity::Networkable;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player_flags::pf::IS_RESTRAINED;
use crate::item::container_flags::IS_LOCKED;
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::truth::Prefabs;
use crate::weapons::prisoner_hood::PRISONER_HOOD_ITEM_ID as HOOD;

const IS_ON: i32 = 2;

fn call(h: &mut Harness, key: &str) {
    let name_id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
    let them = player(h, 2);
    let id = h.sim.world().get::<Networkable>(them).unwrap().id.0;
    h.send(1, rpc(id, name_id, Vec::new()));
    h.advance(Duration::from_millis(300));
}

fn restrain(h: &mut Harness) -> Entity {
    let them = player(h, 2);
    crate::entity::sash::set_player_flag(h.sim.world_mut(), them, IS_RESTRAINED, true);
    crate::notify::gesture::set_locked_by_restraint(h.sim.world_mut(), them, true);
    them
}

/// `item` to `slot` of container `to`, whatever is there.
fn put(h: &mut Harness, conn: u64, uid: u64, to: usize, slot: i32) {
    let p = player(h, conn);
    let mut inv = h.sim.world_mut().get_mut::<PlayerInventory>(p).unwrap();
    let (c, i) = inv.containers.find(uid).unwrap();
    let mut item = inv.containers.0[c].items.remove(i);
    item.position = slot;
    inv.containers.0[to].items.push(item);
}

fn at(h: &Harness, conn: u64, itemid: i32) -> Option<(usize, i32)> {
    let inv = h.sim.world().get::<PlayerInventory>(player(h, conn)).unwrap();
    (0..3).find_map(|c| inv.containers.0[c].items.iter().find(|i| i.itemid == itemid).map(|i| (c, i.position)))
}

fn locked(h: &Harness) -> [bool; 3] {
    let inv = h.sim.world().get::<PlayerInventory>(player(h, 2)).unwrap();
    [MAIN, BELT, WEAR].map(|c| inv.containers.0[c].flags & IS_LOCKED != 0)
}

fn clear_belt(h: &mut Harness) {
    let them = player(h, 2);
    h.sim.world_mut().get_mut::<PlayerInventory>(them).unwrap().containers.0[BELT].items.clear();
}

#[test]
fn a_hood_is_put_on_a_cuffed_player() {
    let mut h = harness();
    clear_belt(&mut h);
    give(&mut h, 1, HOOD, 1);
    call(&mut h, "BasePlayer.RPC_ReqEquipHood");
    assert!(at(&h, 1, HOOD).is_some(), "the other player is not restrained");

    restrain(&mut h);
    call(&mut h, "BasePlayer.RPC_ReqEquipHood");
    assert_eq!((at(&h, 1, HOOD), at(&h, 2, HOOD).map(|(c, _)| c)), (None, Some(WEAR)));
    assert_eq!(locked(&h), [true; 3]);
}

#[test]
fn a_full_belt_gives_up_the_item_beside_the_cuffs() {
    let mut h = harness();
    h.sim.world_mut().resource_mut::<Prefabs>().get_mut(2_100_000 + LIGHT as u32).unwrap().chain.insert(0, "Handcuffs".into());
    clear_belt(&mut h);
    let cuffs = give(&mut h, 2, LIGHT, 1).0;
    put(&mut h, 2, cuffs, BELT, 0);
    let beside = give(&mut h, 2, LASER, 1).0;
    put(&mut h, 2, beside, BELT, 1);
    for slot in 2..6 {
        let uid = give(&mut h, 2, PLAIN, 1).0;
        put(&mut h, 2, uid, BELT, slot);
    }
    let them = restrain(&mut h);
    let mut inv = h.sim.world_mut().get_mut::<PlayerInventory>(them).unwrap();
    let (c, i) = inv.containers.find(cuffs).unwrap();
    inv.containers.0[c].items[i].flags |= IS_ON;
    give(&mut h, 1, HOOD, 1);

    call(&mut h, "BasePlayer.RPC_ReqEquipHood");
    assert_eq!(at(&h, 2, HOOD).map(|(c, _)| c), Some(WEAR));
    assert_eq!(at(&h, 2, LIGHT), Some((BELT, 0)));
    assert_eq!(at(&h, 2, LASER).map(|(c, _)| c), Some(MAIN));
}

#[test]
fn a_worn_hood_comes_back_to_who_takes_it_off() {
    let mut h = harness();
    let hood = give(&mut h, 2, HOOD, 1).0;
    put(&mut h, 2, hood, WEAR, 0);
    call(&mut h, "BasePlayer.RPC_ReqRemoveHood");
    assert_eq!(at(&h, 2, HOOD), Some((WEAR, 0)), "not restrained");

    restrain(&mut h);
    call(&mut h, "BasePlayer.RPC_ReqRemoveHood");
    assert_eq!(at(&h, 2, HOOD), None);
    assert!(at(&h, 1, HOOD).is_some());
    assert_eq!(locked(&h), [true; 3]);
}
