//! A chicken coop's animals in its save: a submitted egg's two minutes run down, and a loaded
//! coop keeps the seconds its record had left (accept-everyday-v10a on vanilla).

use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{ChickenCoop, ChickenStatus};
use serde_json::{Value, json};

use super::damage_fixture::truth_files;
use super::harness::Harness;
use crate::deployable::ctx::Rpc;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::math::Vec3;
use crate::sim::Content;

const COOP: u32 = 0x7612_0001;
const EGG: i32 = 99_100_001;

fn harness() -> Harness {
    let mut files = truth_files();
    let mut prefabs: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    prefabs.push(json!({"prefabID": COOP, "path": "assets/test/coop.prefab", "type": "ChickenCoop",
        "typeChain": ["ChickenCoop", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"inventorySlots": 4, "startHealth": 250.0}}));
    files[1] = Value::Array(prefabs).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.retain(|i| i["shortname"] != "egg");
    items.push(json!({"itemid": EGG, "shortname": "egg", "stackable": 10, "flags": "0", "itemType": "Generic", "category": "Food", "components": []}));
    files[3] = Value::Array(items).to_string();
    let content = Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() };
    Harness::with_content(|_| {}, content)
}

fn coop(w: &mut World) -> Entity {
    let e = crate::entity::spawn::spawn_prefab(w, COOP, Vec3::new(0.0, 5.0, 0.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    e
}

/// The chickens of `e`'s save at the world's time.
fn chickens(w: &World, e: Entity) -> Vec<(u64, f32)> {
    let saved = crate::entity::save::save(w, e, SaveInfo::disk(crate::deployable::ctx::now(w), 0)).unwrap();
    let coop = saved.chicken_coop.expect("ChickenCoop.Save always writes");
    coop.chickens.iter().map(|c| (c.spawned_chicken.0, c.time_until_hatch)).collect()
}

#[test]
fn a_submitted_egg_counts_down_from_two_minutes() {
    let mut h = harness();
    let w = h.sim.world_mut();
    let e = coop(w);
    assert_eq!(chickens(w, e), []);
    let mut egg = crate::item_create::create(w, EGG, 2).unwrap();
    egg.position = 0;
    w.get_mut::<LootInventory>(e).unwrap().0.items.push(egg);
    let player = w.spawn(Looting { source: Some(e), ..Default::default() }).id();
    let submit = crate::deployable::farm::handler("ChickenCoop.SubmitEggForHatching").unwrap();
    submit(w, &Rpc { player, target: e, key: "ChickenCoop.SubmitEggForHatching", args: &[] }).unwrap();
    assert_eq!(chickens(w, e), [(0, 120.0)]);
    let before = crate::deployable::ctx::now(w);
    h.advance(Duration::from_secs(4));
    let w = h.sim.world_mut();
    assert_eq!(chickens(w, e), [(0, before + 120.0 - crate::deployable::ctx::now(w))]);
}

#[test]
fn a_loaded_coop_keeps_the_seconds_left() {
    let mut h = harness();
    let w = h.sim.world_mut();
    let e = coop(w);
    let status = |id, left| ChickenStatus { spawned_chicken: NetworkableId(id), time_until_hatch: left };
    let record = ChickenCoop { chickens: vec![status(77, -40.0), status(0, 87.5)] };
    w.get_mut::<Restored>(e).unwrap().0.chicken_coop = Some(Box::new(record));
    crate::lifecycle::server_init(w, e);
    assert_eq!(chickens(w, e), [(77, -40.0), (0, 87.5)]);
}
