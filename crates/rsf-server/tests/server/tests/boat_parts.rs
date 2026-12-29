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

/// `amount` of the player's wood into the engine's tank, by hand.
fn fill(b: &mut Builder, engine: Entity, tank: Entity, amount: i32) {
    let player = b.player();
    let main = &b.h.sim.world().get::<crate::entity::inventory::PlayerInventory>(player).unwrap().containers.0[crate::item::moves::MAIN];
    let fuel = main.items.iter().find(|i| i.itemid == WOOD).unwrap().uid;
    send(b, engine, "SmallEngine.RPC_OpenFuel");
    let into = b.h.sim.world().get::<crate::loot::LootInventory>(tank).unwrap().0.uid;
    move_item(b, 1, fuel, into, -1, amount.cast_unsigned());
    assert_eq!(fuel_in(b, tank), Some(amount), "the tank opened and took it");
}

fn fuel_in(b: &Builder, tank: Entity) -> Option<i32> {
    b.h.sim.world().get::<crate::loot::LootInventory>(tank).unwrap().0.items.first().map(|i| i.amount)
}

/// `fuelPerSec` 0.4: an item on the 41st fixed step, then every 40. EntityFuelSystem.cs:135, SmallEngine.cs:348.
#[test]
fn an_engine_burns_its_fuel_and_stops() {
    let Finished { mut b, boat, .. } = finished();
    let engine = aboard(&mut b, ENGINE, boat);
    let tank = aboard(&mut b, ENGINE_FUEL, engine);
    fill(&mut b, engine, tank, 2);
    let burn = |b: &mut Builder| {
        let now = crate::determinism::start::time(b.h.sim.world());
        crate::deployable::small_engine::try_use_fuel(b.h.sim.world_mut(), engine, now)
    };
    assert!(!burn(&mut b), "off");
    send(&mut b, engine, "SmallEngine.TurnOn");
    assert!((0..40).all(|_| burn(&mut b)));
    assert_eq!(fuel_in(&b, tank), Some(2));
    assert!(burn(&mut b));
    assert_eq!(fuel_in(&b, tank), Some(1));
    assert!((0..40).all(|_| burn(&mut b)));
    // ItemManager.DoRemoves: ServerMgr.DoHeartbeat, every second
    b.h.advance(Duration::from_millis(1100));
    let flags = |b: &Builder| ctx::flags(b.h.sim.world(), engine) & (ON | RESERVED4);
    assert_eq!((fuel_in(&b, tank), flags(&b)), (None, ON), "used up and still on");
    assert!(burn(&mut b), "one more push");
    assert_eq!(flags(&b), RESERVED4);
    assert!(!burn(&mut b));
}

/// EntityFuelSystem.cs:130 inside a fixed step: the tap records its draw as the boat's, and the check falls due by the step's time.
#[test]
fn a_running_engine_draws_its_next_fuel_check_in_the_boats_step() {
    let Finished { mut b, boat, .. } = finished();
    let engine = aboard(&mut b, ENGINE, boat);
    let tank = aboard(&mut b, ENGINE_FUEL, engine);
    fill(&mut b, engine, tank, 2);
    send(&mut b, engine, "SmallEngine.TurnOn");
    let mut vanilla = crate::rand::UnityRandom::init_state(5);
    let (before, wait) = (vanilla.s, vanilla.range(1.0, 2.0));
    let call = std::array::from_fn(|i| if i < 4 { before[i] } else { vanilla.s[i - 4] });
    let w = b.h.sim.world_mut();
    w.insert_resource(crate::rand::Draws::new([("PlayerBoat.VehicleFixedUpdate".to_owned(), vec![call])].into()));
    let next = |w: &bevy_ecs::prelude::World| w.get::<crate::building::Placed>(engine).unwrap().boat.next_fuel_check;
    let due = next(w);
    assert!(crate::deployable::small_engine::try_use_fuel(w, engine, due));
    assert_eq!(next(w), due, "not before it is past");
    assert!(crate::deployable::small_engine::try_use_fuel(w, engine, due + 0.0625));
    assert_eq!(next(w), due + 0.0625 + wait);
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
    fill(&mut b, engine, tank, 50);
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

/// `PlayerBoat.PostServerLoad`'s `Init(loading: true)`: `Anchored` isn't saved. The boat's record comes before its anchor's.
#[test]
fn a_loaded_boat_is_held_by_its_lowered_anchor() {
    use crate::entity::saved::Restored;
    for live in [false, true] {
        let Finished { mut b, boat, .. } = finished();
        let anchor = aboard(&mut b, ANCHOR, boat);
        let w = b.h.sim.world_mut();
        w.get_resource_or_init::<crate::gather::pins::SpawnPins>().live_save = live;
        ctx::set(w, anchor, RESERVED3 | ON, true);
        assert!(!crate::vehicle::player_boat_anchored::anchored(w, boat));
        for e in [boat, anchor] {
            let rec = w.get::<Restored>(e).map(|r| r.0.clone()).unwrap_or_default();
            w.entity_mut(e).insert(crate::persist::load::SavedRecord(Box::new(rec)));
        }
        crate::persist::load::post_load(w);
        assert!(crate::vehicle::player_boat_anchored::anchored(w, boat), "live {live}");
    }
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
    let held = |b: &Builder| {
        let (w, now) = (b.h.sim.world(), crate::determinism::start::time(b.h.sim.world()));
        let left = w.get::<crate::vehicle::Vehicle>(boat).unwrap().drift_delayed_until - crate::sim::real_time(w, now);
        let delayed = crate::vehicle::player_boat_anchored::drift_delayed(w, boat);
        (crate::vehicle::player_boat_anchored::anchored(w, boat), delayed, (21_590.0..21_610.0).contains(&left))
    };
    assert_eq!(held(&b), (true, true, true), "no drift ashore for 6 h");
    send(&mut b, anchor, "Anchor.RaiseAnchor");
    assert_eq!(flags(&b), ON | BUSY | RESERVED3 | RESERVED13);
    assert!(held(&b).0, "until it is up");
    b.h.advance(Duration::from_secs(3));
    assert_eq!(flags(&b), 0);
    assert_eq!(held(&b), (false, false, false));
}
