//! A finished boat's small engine and anchor through their RPCs.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::Payload;

use super::base_harness::move_item;
use super::boat_drive::{Finished, finished};
use super::boat_edit::stand;
use super::boat_fixture::{ANCHOR, ENGINE, ENGINE_FUEL};
use super::boat_wheel::become_user;
use super::building_fixture::WOOD;
use super::building_harness::Builder;
use crate::base::flags::{BUSY, ON, RESERVED3, RESERVED4, RESERVED12, RESERVED13};
use crate::deployable::ctx;

/// The RPC from beside `e`, within its 3 m.
fn send(b: &mut Builder, e: Entity, key: &str) {
    stand(b, e, rsf_physics::v3(0.0, 0.2, 1.5));
    let name_id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
    let entity = ctx::net_id(b.h.sim.world(), e);
    b.h.send(1, rsf_net::RpcMessage { entity, name_id, args: vec![] }.encode().unwrap());
    b.h.advance(Duration::from_millis(400));
}

/// `prefab` on the boat's deck, a child of `parent`.
fn aboard(b: &mut Builder, prefab: u32, parent: Entity) -> Entity {
    let e = super::boat_block::deploy(b, prefab, 0.0, 0.0);
    attach(b, e, parent)
}

fn attach(b: &mut Builder, e: Entity, parent: Entity) -> Entity {
    crate::children::parenting::set_parent(b.h.sim.world_mut(), e, Some(parent), 0, true, false);
    b.h.advance(Duration::from_millis(100));
    e
}

#[test]
fn an_engine_runs_on_fuel_only() {
    let Finished { mut b, boat, wheel, .. } = finished();
    let engine = aboard(&mut b, ENGINE, boat);
    let tank = aboard(&mut b, ENGINE_FUEL, engine);
    let has = |b: &Builder, flag: i32| ctx::has(b.h.sim.world(), engine, flag);
    send(&mut b, engine, "SmallEngine.TurnOn");
    assert!(!has(&b, ON), "the tank is empty");

    let player = b.player();
    let main = &b.h.sim.world().get::<crate::entity::inventory::PlayerInventory>(player).unwrap().containers.0[crate::item::moves::MAIN];
    let fuel = main.items.iter().find(|i| i.itemid == WOOD).unwrap().uid;
    send(&mut b, engine, "SmallEngine.RPC_OpenFuel");
    let into = b.h.sim.world().get::<crate::loot::LootInventory>(tank).unwrap().0.uid;
    move_item(&mut b, 1, fuel, into, -1, 50);
    let inside = b.h.sim.world().get::<crate::loot::LootInventory>(tank).unwrap().0.items.len();
    assert_eq!(inside, 1, "the tank opened and took it");
    assert!(has(&b, RESERVED4), "it shows its fuel");
    send(&mut b, engine, "SmallEngine.TurnOn");
    assert!(has(&b, ON));
    send(&mut b, engine, "SmallEngine.SV_ToggleReverse");
    assert!(has(&b, RESERVED3));
    send(&mut b, engine, "SmallEngine.SV_ToggleReverse");
    assert!(!has(&b, RESERVED3));

    crate::deployable::boat_lock::try_add_a_lock(b.h.sim.world_mut(), wheel, "1234", player);
    become_user(&mut b, 8);
    send(&mut b, engine, "SmallEngine.TurnOff");
    assert!(has(&b, ON), "not by a stranger to a locked boat");
    become_user(&mut b, 7);
    send(&mut b, engine, "SmallEngine.TurnOff");
    assert!(!has(&b, ON));
}

#[test]
fn an_anchor_takes_three_seconds_each_way() {
    let Finished { mut b, boat, .. } = finished();
    let over = aboard(&mut b, ANCHOR, boat);
    send(&mut b, over, "Anchor.LowerAnchor");
    assert_eq!(ctx::flags(b.h.sim.world(), over) & BUSY, 0, "the hull is in the rope's way");

    // at the hull's edge, its rope end above the netting
    let turned = crate::math::Vec3::new(0.0, 180.0, 0.0);
    let at = rsf_physics::v3(0.0, 7.5, -1.5);
    let anchor = crate::entity::spawn::create_entity(b.h.sim.world_mut(), ANCHOR, at.into(), turned).unwrap();
    attach(&mut b, anchor, boat);
    let flags = |b: &Builder| ctx::flags(b.h.sim.world(), anchor) & (ON | BUSY | RESERVED3 | RESERVED12 | RESERVED13);
    send(&mut b, anchor, "Anchor.RaiseAnchor");
    assert_eq!(flags(&b), 0, "it is up already");
    send(&mut b, anchor, "Anchor.LowerAnchor");
    assert_eq!(flags(&b), BUSY | RESERVED12);
    b.h.advance(Duration::from_secs(3));
    assert_eq!(flags(&b), ON | RESERVED3, "it holds");
    send(&mut b, anchor, "Anchor.RaiseAnchor");
    assert_eq!(flags(&b), ON | BUSY | RESERVED3 | RESERVED13);
    b.h.advance(Duration::from_secs(3));
    assert_eq!(flags(&b), 0);
}
