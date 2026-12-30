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
const CHICKEN: u32 = 0x7612_0002;
/// `Flags.Reserved1`.
const HATCHING: i32 = 0x80;

fn harness() -> Harness {
    let mut files = truth_files();
    let mut prefabs: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    prefabs.push(json!({"prefabID": COOP, "path": "assets/test/coop.prefab", "type": "ChickenCoop",
        "typeChain": ["ChickenCoop", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
        "fields": {"inventorySlots": 4, "startHealth": 250.0, "ChickenPrefab": "assets/test/chicken.prefab", "hatchEffect": "assets/test/hatch.prefab"}}));
    prefabs.push(json!({"prefabID": CHICKEN, "path": "assets/test/chicken.prefab", "type": "FarmableAnimal",
        "typeChain": ["FarmableAnimal", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0}}));
    files[1] = Value::Array(prefabs).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.retain(|i| i["shortname"] != "egg");
    items.push(json!({"itemid": EGG, "shortname": "egg", "stackable": 10, "flags": "0", "itemType": "Generic", "category": "Food", "components": []}));
    files[3] = Value::Array(items).to_string();
    let mut content = Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() };
    let point = json!({"activeSelf": true, "localPosition": ["3f800000", "3e800000", "00000000"], "localRotation": ["00000000", "00000000", "00000000", "3f800000"],
        "lossyScale": ["3f800000", "3f800000", "3f800000"], "path": "ChickenSpawnPoint", "type": "Transform"});
    let poses = json!({"prefabs": [{"path": "assets/test/coop.prefab", "prefabID": COOP, "fields": {"SpawnPoints": [point]}}]});
    content.truth.prefabs.field_poses = crate::truth::field_poses::FieldPoses::from_json(&poses.to_string()).unwrap().into();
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

/// The coop's chicken after `seconds`, with the coop's flags.
fn after(h: &mut Harness, e: Entity, seconds: u64) -> (Option<Entity>, i32) {
    for _ in 0..seconds {
        h.advance(Duration::from_secs(1));
    }
    let w = h.sim.world_mut();
    let id = chickens(w, e).first().map_or(0, |c| c.0);
    let chicken = w.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).copied();
    (chicken, crate::deployable::ctx::flags(w, e))
}

#[test]
fn a_submitted_egg_hatches_into_a_chicken_of_the_coop() {
    let mut h = harness();
    let w = h.sim.world_mut();
    let e = coop(w);
    let mut egg = crate::item_create::create(w, EGG, 1).unwrap();
    egg.position = 0;
    w.get_mut::<LootInventory>(e).unwrap().0.items.push(egg);
    let player = w.spawn(Looting { source: Some(e), ..Default::default() }).id();
    let submit = crate::deployable::farm::handler("ChickenCoop.SubmitEggForHatching").unwrap();
    submit(w, &Rpc { player, target: e, key: "ChickenCoop.SubmitEggForHatching", args: &[] }).unwrap();
    let (none, flags) = after(&mut h, e, 115);
    assert_eq!((none, flags & HATCHING), (None, HATCHING), "two minutes are not over");
    let (chicken, flags) = after(&mut h, e, 20);
    let chicken = chicken.expect("hatched at a 10 s check");
    assert_eq!(flags & HATCHING, 0);
    let w = h.sim.world_mut();
    assert_eq!(crate::children::parent_of(w, chicken), Some(e));
    let saved = crate::entity::save::save(w, chicken, SaveInfo::disk(crate::deployable::ctx::now(w), 0)).unwrap();
    let at = saved.base_entity.unwrap().pos;
    assert_eq!((at.x, at.y, at.z), (1.0, 0.25, 0.0), "at the spawn point, in the coop's space");
    let stats = saved.farmable_animal.unwrap();
    for v in [stats.hunger, stats.thirst, stats.love, stats.sunlight] {
        assert!((19.0..=40.0).contains(&v), "ApplyStartingStats: 20 to 40, {v}");
    }
    assert!(stats.animal_name.is_some());
}

#[test]
fn a_coop_loaded_while_hatching_goes_on() {
    let mut h = harness();
    let w = h.sim.world_mut();
    let e = coop(w);
    let egg = ChickenStatus { spawned_chicken: NetworkableId(0), time_until_hatch: 5.0 };
    w.get_mut::<Restored>(e).unwrap().0.chicken_coop = Some(Box::new(ChickenCoop { chickens: vec![egg] }));
    crate::deployable::ctx::set_local(w, e, HATCHING, true);
    crate::lifecycle::server_init(w, e);
    assert!(after(&mut h, e, 12).0.is_some());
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
