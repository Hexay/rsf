//! The hold time of a dropped backpack (`WorldItem.PickupTimer`, `pickupInWorldDelay`).

use std::time::Duration;

use bevy_ecs::prelude::World;
use rsf_physics::v3;

use super::gather::Player;
use super::pickup_rules::*;
use crate::conn::convars::ConsoleVars;
use crate::entity::world_item::drop;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::gather::give::create;
use crate::item::Item;
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::loot::pickup::PICKUP;
use crate::math::Vec3;
use crate::truth::Prefabs;

pub(super) const PICKUP_TIMER: u32 = 2_145_528_377;

const VARS: &str = r#"[{"fullName":"antihack.rpc_timer_forgiveness","current":"2","type":"Single","flags":["ServerAdmin"],"variable":true}]"#;

fn dropped(p: &mut Player, item: Item) -> u64 {
    let at = Vec3::new(p.pos.x + 1.0, p.pos.y + 1.0, p.pos.z);
    drop_visible(p.h.sim.world_mut(), item, at)
}

/// The synthetic generic_world has no bounds, and nothing without bounds passes IsVisible; these are the real ones.
pub(super) fn drop_visible(w: &mut World, item: Item, at: Vec3) -> u64 {
    let e = drop(w, item, at).unwrap();
    let (id, prefab) = w.get::<Networkable>(e).map(|n| (n.id.0, n.prefab_id)).unwrap();
    let bounds = rsf_physics::vanilla::Bounds { center: v3(0.0, 0.0, 0.0), extents: v3(0.1, 0.1, 0.1) };
    w.resource_mut::<Prefabs>().get_mut(prefab).unwrap().bounds = Some(bounds);
    id
}

fn dropped_new(p: &mut Player, itemid: i32, n: i32) -> u64 {
    let item = create(p.h.sim.world_mut(), itemid, n).unwrap();
    dropped(p, item)
}

fn exists(p: &Player, id: u64) -> bool {
    p.h.sim.world().resource::<NetIndex>().0.contains_key(&NetId(id))
}

#[test]
fn a_dropped_item_overflows_into_the_worn_backpack() {
    let mut p = overflowing();
    let id = dropped_new(&mut p, SCRAP, 3);
    rpc(&mut p, id, PICKUP);
    assert_eq!((in_backpack(&p, SCRAP), in_container(&p, BELT, SCRAP)), (3, 0));
}

/// Its volume when filled (2) is above main's and the belt's (0) and a backpack's (1).
#[test]
fn a_filled_backpack_fits_nowhere_beside_a_worn_one() {
    let mut p = with_items();
    wear_backpack(&mut p);
    p.wait(6.0);
    let bag = filled_backpack(p.h.sim.world_mut());
    let id = dropped(&mut p, bag);
    rpc(&mut p, id, PICKUP_TIMER);
    p.wait(3.5);
    rpc(&mut p, id, PICKUP);
    assert!(!exists(&p, id), "the old world item is gone");
    assert_eq!((in_container(&p, MAIN, BAG), in_container(&p, BELT, BAG), in_backpack(&p, BAG)), (0, 0, 0));
}

#[test]
fn a_dropped_backpack_needs_its_hold_time() {
    let mut p = with_items();
    p.wait(6.0);
    let id = dropped_new(&mut p, BAG, 1);
    rpc(&mut p, id, PICKUP);
    assert!(exists(&p, id), "no PickupTimer: pickupStartTime is 0");
    rpc(&mut p, id, PICKUP_TIMER);
    p.wait(2.0);
    rpc(&mut p, id, PICKUP);
    assert!(exists(&p, id), "2 s of 3.5 s, 1 s forgiven");
    p.wait(3.0);
    rpc(&mut p, id, PICKUP);
    assert!(exists(&p, id), "5 s: too late as well");
    rpc(&mut p, id, PICKUP_TIMER);
    p.wait(3.5);
    rpc(&mut p, id, PICKUP);
    assert!(!exists(&p, id));
    assert_eq!(in_container(&p, WEAR, BAG), 1);
}

#[test]
fn the_hold_time_follows_rpc_timer_forgiveness() {
    let mut p = with_items();
    p.wait(6.0);
    p.h.sim.world_mut().insert_resource(ConsoleVars::from_json(VARS).unwrap());
    let id = dropped_new(&mut p, BAG, 1);
    rpc(&mut p, id, PICKUP_TIMER);
    p.wait(2.0);
    rpc(&mut p, id, PICKUP);
    assert!(!exists(&p, id));
}

#[test]
fn another_dropped_item_needs_no_hold_time() {
    let mut p = with_items();
    p.wait(6.0);
    let item = create(p.h.sim.world_mut(), SCRAP, 3).unwrap();
    let id = dropped(&mut p, item);
    p.h.advance(Duration::from_millis(100));
    rpc(&mut p, id, PICKUP);
    assert!(!exists(&p, id));
}
