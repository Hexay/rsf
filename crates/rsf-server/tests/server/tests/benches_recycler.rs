//! The recycler as a client uses it: opened, loaded, switched on and off by `Recycler.SVSwitch` through its guards.

use std::path::PathBuf;
use std::time::Duration;

use bevy_ecs::prelude::*;
use serde_json::{Value, json};

use super::benches::{POWDER, SPEAR};
use super::blueprints::*;
use crate::base::flags::ON;
use crate::loot::panel::RPC_OPEN_LOOT;

const RECYCLER: u32 = 0x7200_0004;
const SCRAP: i32 = -932_201_673;
const WOOD: i32 = -151_838_493;

pub(super) fn prefab() -> (u32, &'static str, &'static str, Value) {
    let fields = json!({"startHealth": 200.0, "inventorySlots": 12, "allowedContents": "0", "recyclerType": "Green", "onlyOneUser": true,
        "dropPosition": {"x": 0.0, "y": 1.5, "z": 0.0}, "startSound": "assets/test/start.prefab", "stopSound": "assets/test/stop.prefab"});
    (RECYCLER, "assets/test/recycler.prefab", "Recycler", fields)
}

/// Half back every 2 s.
fn lab(name: &str) -> (Lab, PathBuf) {
    lab_at(name, 0.5)
}

fn lab_at(name: &str, efficiency: f64) -> (Lab, PathBuf) {
    lab_with(name, efficiency, &Extra::default())
}

fn lab_with(name: &str, efficiency: f64, extra: &Extra) -> (Lab, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rsf-recycler-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = json!({"requiredFuses": [1], "recyclers": [{"recyclerType": 0, "requiredPowergridStageToUse": 0, "efficiency": efficiency, "duration": 2.0,
        "efficiencyBuffPowergridStage": 0, "powergridEfficiency": 1.0, "durationBuffPowergridStage": 0, "powergridDuration": 1.0}]});
    std::fs::write(dir.join("powergridstages.json"), config.to_string()).unwrap();
    let truth = dir.clone();
    (Lab::joined(crate::tests::harness::Harness::with_content(move |c| c.truth = truth, content(extra))), dir)
}

fn switch(l: &mut Lab, e: Entity, on: bool) {
    l.call(e, "Recycler.SVSwitch", vec![u8::from(on)]);
}

#[test]
fn a_loaded_open_recycler_gives_scrap_and_half_the_ingredients_after_its_time() {
    let (mut l, dir) = lab("runs");
    let e = l.open(RECYCLER);
    switch(&mut l, e, true);
    assert!(!l.on(e, ON), "nothing to recycle");
    l.lay(e, SPEAR, 0, 1);
    switch(&mut l, e, true);
    assert!(l.on(e, ON));
    l.c.h.advance(Duration::from_millis(1700));
    assert_eq!(l.slot(e, 6), None, "not before its duration");
    l.c.h.advance(Duration::from_millis(600));
    assert_eq!(l.slot(e, 0), None, "used up");
    assert_eq!(l.slot(e, 6), Some((SCRAP, 5, 0)), "scrapFromRecycle first");
    assert_eq!(l.slot(e, 7), Some((WOOD, 5, 0)), "10 wood at a half");
    assert!(!l.on(e, ON), "empty: it stops by itself");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn switched_off_it_stops_and_only_who_loots_it_switches_it() {
    let (mut l, dir) = lab("stops");
    let e = l.open(RECYCLER);
    l.lay(e, SPEAR, 0, 1);
    switch(&mut l, e, true);
    assert!(l.on(e, ON), "it runs before it is switched off");
    switch(&mut l, e, false);
    assert!(!l.on(e, ON));
    l.c.h.advance(Duration::from_millis(2500));
    assert_eq!(l.slot(e, 0).map(|s| s.0), Some(SPEAR), "the tick went with it");
    let other = l.spawn(RECYCLER, 1.0);
    l.send(other, RPC_OPEN_LOOT, Vec::new());
    switch(&mut l, e, true);
    assert!(!l.on(e, ON), "the player loots the other one");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_fraction_is_drawn_for_an_ingredient_and_carried_over_for_scrap() {
    let (mut l, dir) = lab_at("fraction", 0.25);
    let e = l.open(RECYCLER);
    (0..6).for_each(|at| l.lay(e, SPEAR, at, 1));
    switch(&mut l, e, true);
    let (mut scrap, mut wood) = (Vec::new(), Vec::new());
    l.c.h.advance(Duration::from_millis(300));
    for _ in 0..6 {
        l.c.h.advance(Duration::from_millis(2000));
        let sum = |id: i32| (6..12).filter_map(|at| l.slot(e, at)).filter(|s| s.0 == id).map(|s| s.1).sum::<i32>();
        scrap.push(sum(SCRAP));
        wood.push(sum(WOOD));
    }
    assert_eq!(scrap, [2, 5, 7, 10, 12, 15], "5 at a quarter is 2.5, the halves add up");
    let gains: Vec<i32> = std::iter::once(wood[0]).chain(wood.windows(2).map(|w| w[1] - w[0])).collect();
    assert!(gains.iter().all(|g| [2, 3].contains(g)), "10 wood at a quarter is 2.5: {gains:?}");
    assert!(gains.contains(&2) && gains.contains(&3), "each half is drawn: {gains:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_full_output_drops_what_comes_out_and_stops_it() {
    let (mut l, dir) = lab("full");
    let e = l.open(RECYCLER);
    (6..12).for_each(|at| l.lay(e, POWDER, at, 5));
    (0..2).for_each(|at| l.lay(e, SPEAR, at, 1));
    switch(&mut l, e, true);
    l.c.h.advance(Duration::from_millis(2300));
    let world = l.c.h.sim.world_mut();
    let mut fell: Vec<(i32, i32)> = world.query::<&crate::entity::world_item::WorldItem>().iter(world).map(|w| (w.0.itemid, w.0.amount)).collect();
    fell.sort_unstable();
    assert_eq!(fell, [(SCRAP, 5), (WOOD, 5)]);
    assert!(!l.on(e, ON), "an ingredient fell out: it stops");
    assert_eq!(l.slot(e, 1).map(|s| s.0), Some(SPEAR), "with one still to do");
    std::fs::remove_dir_all(dir).unwrap();
}

/// What `class`, held by the spear in the input, gives back of its 7 units of fuel as the recycler is switched on.
fn fuel_back(class: &str, init: fn(&mut World, Entity, Option<i32>)) -> (i32, Option<i32>) {
    const WEAPON: u32 = 0x7200_0011;
    let weapon = json!({"prefabID": WEAPON, "path": "assets/test/fuelled.prefab", "type": class, "typeChain": [class, "HeldEntity", "BaseEntity"],
        "fields": {"ammo": 0, "maxAmmo": 50, "fuelType": "item:wood"}});
    let (mut l, dir) = lab_with(class, 0.5, &Extra { prefabs: vec![weapon], ..Default::default() });
    let e = l.open(RECYCLER);
    l.lay(e, SPEAR, 0, 1);
    let w = l.spawn(WEAPON, 1.0);
    let world = l.c.h.sim.world_mut();
    init(world, w, Some(7));
    let id = world.get::<crate::entity::Networkable>(w).unwrap().id.0;
    world.get_mut::<crate::loot::LootInventory>(e).unwrap().0.items[0].held_entity = id;
    switch(&mut l, e, true);
    assert!(l.on(e, ON));
    let item = l.c.h.sim.world().get::<crate::loot::LootInventory>(e).unwrap().0.items[0].ammo_count;
    std::fs::remove_dir_all(dir).unwrap();
    (l.has(WOOD), Some(item))
}

#[test]
fn a_chainsaws_fuel_goes_back_to_who_switches_it_on() {
    assert_eq!(fuel_back("Chainsaw", crate::weapons::chainsaw::server_init), (7, Some(1)));
}

#[test]
fn a_flamethrowers_fuel_goes_back_to_who_switches_it_on() {
    assert_eq!(fuel_back("FlameThrower", crate::weapons::flamethrower::server_init), (7, Some(1)));
}

#[test]
fn a_recycle_stat_counts_in_the_life_of_who_has_it_open() {
    let (mut l, dir) = lab("stat");
    let e = l.open(RECYCLER);
    l.lay(e, SPEAR, 0, 1);
    switch(&mut l, e, true);
    l.c.h.advance(Duration::from_millis(2300));
    assert_eq!(l.slot(e, 0), None, "used up");
    let story = l.c.h.sim.world().get::<crate::entity::player::Player>(l.player).unwrap().life_story.clone().unwrap();
    let count = |key: &str| story.generic_stats.iter().find(|s| s.key.as_deref() == Some(key)).map(|s| s.value);
    assert_eq!(count(RECYCLE_STAT), Some(1));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_item_without_a_blueprint_does_not_start_it() {
    let (mut l, dir) = lab("refuses");
    let e = l.open(RECYCLER);
    l.lay(e, POWDER, 0, 5);
    switch(&mut l, e, true);
    assert!(!l.on(e, ON));
    std::fs::remove_dir_all(dir).unwrap();
}
