//! `livestock::feed`: a trough's food as fullness, a barrel's water as drinks.

use bevy_ecs::prelude::{Entity, World};
use rsf_ai::livestock::{Livestock, Params};
use serde_json::{Value, json};

use super::damage_fixture::truth_files;
use super::harness::Harness;
use crate::entity::Networkable;
use crate::livestock::feed;
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::sim::Content;
use crate::truth::ItemDefinitions;

const TROUGH: u32 = 3_238_272_924;
const BARREL: u32 = 3_746_060_889;
const FEED: i32 = 99_000_001;
const TREAT: i32 = 99_000_002;
const WATER: i32 = 99_000_003;
const SALT: i32 = 99_000_004;

fn world() -> Harness {
    let mut files = truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": TROUGH, "path": "assets/test/trough.prefab", "type": "HitchTrough",
        "typeChain": ["HitchTrough", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"inventorySlots": 6, "startHealth": 250.0}}));
    e.push(json!({"prefabID": BARREL, "path": "assets/test/barrel.prefab", "type": "LiquidContainer",
        "typeChain": ["LiquidContainer", "ContainerIOEntity", "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"numSlots": 1, "maxStackSize": 20000, "allowedContents": "Liquid", "startingAmount": 0}}));
    files[1] = Value::Array(e).to_string();
    let food = |coop: bool| {
        json!([{"$type": "ItemModConsumable", "amountToConsume": 1, "chickenCoopFood": coop,
            "effects": [{"type": "Hydration", "amount": 30.0}, {"type": "Calories", "amount": 100.0}]}])
    };
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.retain(|i| i["shortname"] != "water" && i["shortname"] != "water.salt");
    for (id, name, comps) in
        [(FEED, "test.feed", food(true)), (TREAT, "test.treat", food(false)), (WATER, "water", json!([])), (SALT, "water.salt", json!([]))]
    {
        items.push(json!({"itemid": id, "shortname": name, "stackable": 5000, "flags": "0", "itemType": "Generic",
            "category": "Food", "components": comps}));
    }
    files[3] = Value::Array(items).to_string();
    let content = Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() };
    Harness::with_content(|_| {}, content)
}

/// `prefab` at `x` holding `items` in list order.
fn holding(w: &mut World, prefab: u32, x: f32, items: &[(i32, i32)]) -> (Entity, u64) {
    let e = crate::entity::spawn::spawn_prefab(w, prefab, Vec3::new(x, 5.0, 0.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    for (slot, &(id, n)) in (0..).zip(items) {
        let mut item = crate::item_create::create(w, id, n).unwrap();
        item.position = slot;
        w.get_mut::<LootInventory>(e).unwrap().0.items.push(item);
    }
    (e, w.get::<Networkable>(e).unwrap().id.0)
}

fn amounts(w: &World, e: Entity) -> Vec<i32> {
    w.get::<LootInventory>(e).unwrap().0.items.iter().map(|i| i.amount).collect()
}

#[test]
fn a_trough_fills_to_its_ceiling_an_item_at_a_time() {
    let mut h = world();
    let w = h.sim.world_mut();
    assert!(w.resource::<ItemDefinitions>().get(FEED).unwrap().chicken_coop_food);
    let (e, trough) = holding(w, TROUGH, 0.0, &[(TREAT, 5), (FEED, 2)]);
    let (p, mut stored, mut fullness) = (Params::default(), 0.0, 0.5);
    let worth = 100.0 * 0.0021;

    feed::graze_trough(w, e, trough, &p, &mut stored, &mut fullness, 0.004);
    assert_eq!((fullness, stored), (0.5 + 0.004, worth - 0.004));
    assert_eq!(amounts(w, e), [5, 1], "one of the feed, none of the treat");
    feed::graze_trough(w, e, trough, &p, &mut stored, &mut fullness, 0.004);
    assert_eq!(amounts(w, e), [5, 1], "the stored rest first");
    feed::graze_trough(w, e, trough, &p, &mut stored, &mut fullness, 10.0);
    assert!((fullness - 0.8).abs() < 1e-6, "{fullness}: grass alone goes past the ceiling");
    assert_eq!(amounts(w, e), [5, 0], "used up, listed until DoRemoves");
    let left = stored;
    feed::graze_trough(w, e, trough, &p, &mut stored, &mut fullness, 10.0);
    assert_eq!(stored, left, "full");
}

#[test]
fn an_empty_trough_gives_what_is_stored() {
    let mut h = world();
    let w = h.sim.world_mut();
    let (e, trough) = holding(w, TROUGH, 0.0, &[(TREAT, 5)]);
    let p = Params::default();
    assert_eq!(feed::can_eat_from(w, e, trough, &p), None);
    let mut stored = 0.001;
    assert_eq!(feed::take_trough_fullness(w, e, trough, &p, &mut stored, 0.004), 0.001);
    assert_eq!(stored, 0.0);
}

#[test]
fn a_thirsty_animal_drinks_its_share_of_fresh_water_only() {
    let mut h = world();
    let w = h.sim.world_mut();
    let animal = Livestock { needs: vec![1.0, 1.0, 0.25], ..Default::default() };
    let drink = animal.water_for_a_drink();
    assert_eq!(drink, 150);
    let (e, barrel) = holding(w, BARREL, 0.0, &[(WATER, 200)]);
    let (_, salt) = holding(w, BARREL, 2.0, &[(SALT, 200)]);
    assert!(!feed::can_drink_from(w, e, salt, drink));
    feed::consume_from_barrel(w, e, barrel, drink);
    assert_eq!(amounts(w, e), [50]);
    feed::consume_from_barrel(w, e, barrel, drink);
    assert_eq!(amounts(w, e), [50], "less than a drink left");
}

#[test]
fn the_search_takes_the_class_within_the_radius() {
    let mut h = world();
    let w = h.sim.world_mut();
    let (_, near) = holding(w, TROUGH, 25.0, &[]);
    let (_, far) = holding(w, TROUGH, 25.5, &[]);
    let (_, barrel) = holding(w, BARREL, 1.0, &[]);
    let at = rsf_physics::v3(0.0, 5.0, 0.0);
    assert_eq!(feed::in_sphere(w, "HitchTrough", at, 25.0), [near]);
    assert_eq!(feed::in_sphere(w, "HitchTrough", at, 26.0), [near, far]);
    assert!(feed::in_sphere(w, "LiquidContainer", at, 5.0).contains(&barrel));
}
