//! A monument quarry (`deployable::quarry`): data/quarry_fixture.json holds build 26139947's
//! miningquarry_static, its three children's records and the deposit's items, filtered from
//! out/truth/26139947 (entities.json, components.json, items.json) by path and shortname.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{BaseEntity, Entity as ProtoEntity};
use serde_json::Value;

use super::damage_fixture::truth_files;
use super::harness::Harness;
use crate::base::flags::ON;
use crate::children::templates::{Attach, ChildDef, ChildTemplates};
use crate::deployable::quarry::{self, Quarry};
use crate::entity::Transform;
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::sim::Content;
use crate::truth::ItemDefinitions;

const DATA: &str = include_str!("data/quarry_fixture.json");
const QUARRY: u32 = 3_424_003_500;
const CHILDREN: [u32; 3] = [167_149_050, 875_142_383, 362_963_830];

fn content() -> Content {
    let d: Value = serde_json::from_str(DATA).unwrap();
    let mut files = truth_files();
    super::base_fixture::pool_names(&mut files, &d["pool"]);
    let mut ents: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    ents.extend(d["entities"].as_array().unwrap().iter().cloned());
    files[1] = Value::Array(ents).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    let have: HashSet<String> = items.iter().filter_map(|i| i["shortname"].as_str().map(str::to_owned)).collect();
    items.extend(d["items"].as_array().unwrap().iter().filter(|i| !have.contains(i["shortname"].as_str().unwrap())).cloned());
    files[3] = Value::Array(items).to_string();
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    c["prefabs"].as_array_mut().unwrap().extend(d["components"].as_array().unwrap().iter().cloned());
    files[2] = c.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn child(prefab: u32) -> ChildDef {
    ChildDef {
        prefab,
        attach: Attach::Parent { index: 0, bone: 0 },
        pos: rsf_physics::v3(0.0, 1.0, 0.0),
        rot: rsf_physics::quat(0.0, 0.0, 0.0, 1.0),
        special_group: None,
        saved: false,
        dies_with_root: true,
        marker: false,
        skip: false,
        embedded: false,
        nested_at: None,
        reparent: None,
        keeper: None,
        disk: ProtoEntity { base_entity: Some(Box::new(BaseEntity::default())), ..Default::default() },
    }
}

/// A fresh static quarry 3 m from player 1, its children spawned.
fn quarry() -> (Harness, Entity) {
    let mut h = Harness::with_content(|_| {}, content());
    h.join(1, 7);
    let w = h.sim.world_mut();
    let pos = w.query::<&Transform>().iter(w).next().unwrap().position;
    w.insert_resource(ChildTemplates(HashMap::from([(QUARRY, Arc::new(CHILDREN.map(child).to_vec()))])));
    let at = Vec3::new(pos.x + 3.0, pos.y, pos.z);
    let q = crate::entity::spawn::create_prefab(w, QUARRY, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, q);
    crate::children::spawn_for(w, q);
    (h, q)
}

fn give(w: &mut World, c: Entity, name: &str, n: i32) -> bool {
    let id = w.resource::<ItemDefinitions>().by_name(name).unwrap().itemid;
    let item = crate::item_create::create(w, id, n).unwrap();
    let Some(LootInventory(mut inv)) = w.entity_mut(c).take::<LootInventory>() else { panic!("no inventory") };
    let ok = crate::loot::move_or_remove(w, Some(c), &mut inv, item);
    w.entity_mut(c).insert(LootInventory(inv));
    ok
}

fn amounts(w: &World, c: Entity) -> Vec<(String, i32)> {
    let defs = w.resource::<ItemDefinitions>();
    w.get::<LootInventory>(c).unwrap().0.items.iter().map(|i| (defs.get(i.itemid).unwrap().shortname.clone(), i.amount)).collect()
}

#[test]
fn a_barrel_of_diesel_runs_the_mixed_table_one_tick_per_process_rate() {
    let (mut h, e) = quarry();
    let w = h.sim.world_mut();
    let q = w.get::<Quarry>(e).unwrap().clone();
    assert_eq!(quarry::deposit_of(w, e).map(|d| d.entries.len()), Some(6), "staticType None: four solids, two liquids");
    let (switch, hopper, fuel) = (q.engine_switch.unwrap(), q.hopper.unwrap(), q.fuel_storage.unwrap());
    assert!(!give(w, fuel, "stones", 5), "fuel storage takes diesel only");
    assert!(give(w, fuel, "diesel_barrel", 1));
    quarry::engine_switch(w, e, true);
    assert!(crate::deployable::ctx::has(w, e, ON) && crate::deployable::ctx::has(w, switch, ON));
    assert_eq!(amounts(w, fuel), [("diesel_barrel".to_owned(), 0)], "FuelCheck used the barrel, listed until DoRemoves");
    h.advance(Duration::from_millis(5100));
    let w = h.sim.world();
    assert!(amounts(w, fuel).is_empty());
    // 40 work: floor(40 / 0.3), floor(40 / 5), floor(40 / 7.5); not 75 (hq) nor the liquids.
    let want = [("stones", 133), ("metal.ore", 8), ("sulfur.ore", 5)].map(|(n, a)| (n.to_owned(), a));
    assert_eq!(amounts(w, hopper), want);
    assert_eq!(w.get::<Quarry>(e).unwrap().pending_work, 960.0);
}

#[test]
fn a_loaded_quarrys_hopper_and_fuel_storage_draw_decay_before_the_next_record() {
    use crate::persist::disk::DiskOnly;
    use crate::privilege::{decay::DecayState, decay::DrawnVariance, decay_load};
    use crate::rand::shared::Shared;
    let (mut h, e) = quarry();
    let w = h.sim.world_mut();
    let q = w.get::<Quarry>(e).unwrap().clone();
    let at = w.get::<Transform>(e).unwrap().position;
    let next = crate::entity::spawn::create_prefab(w, CHILDREN[1], at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    for r in [e, next] {
        w.entity_mut(r).insert(DiskOnly::default());
    }
    w.resource_mut::<crate::ServerConfig>().determ.lockstep = 1.0;
    w.insert_resource(Shared::new(5, 0, Vec::new()));
    decay_load::install(w);
    let drawn = |c: Entity| w.get::<DecayState>(c).map(|s| s.variance).or_else(|| w.get::<DrawnVariance>(c).map(|v| v.0));
    let got = [q.hopper.unwrap(), q.fuel_storage.unwrap(), next].map(drawn);
    w.insert_resource(Shared::new(5, 0, Vec::new()));
    let want = [(); 3].map(|()| Some(crate::rand::range(w, "DecayEntity.ServerInit", 0.95, 1.0)));
    assert_eq!(got, want);
}

#[test]
fn no_fuel_leaves_the_engine_off_and_the_disk_save_carries_the_children() {
    let (mut h, e) = quarry();
    let w = h.sim.world_mut();
    quarry::engine_switch(w, e, true);
    assert!(!crate::deployable::ctx::has(w, e, ON));
    let hopper = w.get::<Quarry>(e).unwrap().hopper.unwrap();
    assert!(give(w, hopper, "stones", 7));
    let info = crate::entity::save::SaveInfo { for_connection: crate::net::ConnId(0), time: 0.0, frame: 0, for_disk: true, real: None };
    let mut msg = ProtoEntity::default();
    quarry::save(w, e, info, &mut msg);
    let x = msg.mining_quarry.unwrap().extractor.unwrap();
    assert_eq!(x.output_contents.unwrap().contents.len(), 1);
    assert!(x.fuel_contents.unwrap().contents.is_empty());
}
