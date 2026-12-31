//! An electric furnace's `spawnedIo` (ElectricOven.ServerInit / Save / Load):
//! data/electric_furnace_fixture.json holds build 26139947's electricfurnace.deployed and
//! electricfurnace.io records, filtered from out/truth/26139947 (entities.json, components.json).

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseEntity, Entity as ProtoEntity, SimpleUID};
use serde_json::Value;

use super::damage_fixture::truth_files;
use super::harness::Harness;
use crate::base::oven::{self, Oven};
use crate::children::templates::{Attach, ChildDef, ChildTemplates};
use crate::entity::Transform;
use crate::math::Vec3;
use crate::sim::Content;

const DATA: &str = include_str!("data/electric_furnace_fixture.json");
const FURNACE: u32 = 3_808_299_817;
const IO: u32 = 2_678_691_787;

fn content() -> Content {
    let d: Value = serde_json::from_str(DATA).unwrap();
    let mut files = truth_files();
    let mut ents: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    ents.extend(d["entities"].as_array().unwrap().iter().cloned());
    files[1] = Value::Array(ents).to_string();
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    c["prefabs"].as_array_mut().unwrap().extend(d["components"].as_array().unwrap().iter().cloned());
    files[2] = c.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn io_child() -> ChildDef {
    ChildDef {
        prefab: IO,
        attach: Attach::Parent { index: 0, bone: 0 },
        pos: rsf_physics::v3(0.0, 0.5, 0.0),
        rot: rsf_physics::quat(0.0, 0.0, 0.0, 1.0),
        special_group: None,
        saved: true,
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

/// A fresh electric furnace 3 m from player 1, its children spawned when `children`.
fn furnace(children: bool) -> (Harness, Entity) {
    let mut h = Harness::with_content(|_| {}, content());
    h.join(1, 7);
    let w = h.sim.world_mut();
    let pos = w.query::<&Transform>().iter(w).next().unwrap().position;
    w.insert_resource(ChildTemplates(HashMap::from([(FURNACE, Arc::new(vec![io_child()]))])));
    let at = Vec3::new(pos.x + 3.0, pos.y, pos.z);
    let e = crate::entity::spawn::create_prefab(w, FURNACE, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    if children {
        crate::children::spawn_for(w, e);
    }
    (h, e)
}

fn saved_uid(w: &World, e: Entity) -> u64 {
    let mut msg = ProtoEntity::default();
    oven::save(w, e, true, &mut msg);
    msg.simple_uid.map_or(0, |s| s.uid.0)
}

#[test]
fn a_fresh_furnace_links_and_saves_its_io_child_before_any_cooking() {
    let (mut h, e) = furnace(true);
    let w = h.sim.world_mut();
    let io = crate::children::children_of(w, e);
    assert_eq!(io.len(), 1);
    let id = crate::deployable::ctx::net_id(w, io[0]);
    assert_ne!(id, 0);
    assert_eq!(saved_uid(w, e), id);
}

#[test]
fn a_restored_furnace_keeps_its_saved_uid() {
    let (mut h, e) = furnace(false);
    let w = h.sim.world_mut();
    assert_eq!(saved_uid(w, e), 0, "no child spawned");
    let rec = ProtoEntity { simple_uid: Some(Box::new(SimpleUID { uid: NetworkableId(4242) })), ..Default::default() };
    w.entity_mut(e).insert(crate::persist::load::SavedRecord(Box::new(rec)));
    oven::server_init(w, e, true);
    assert_eq!(w.get::<Oven>(e).map(|s| s.spawned_io), Some(4242));
    assert_eq!(saved_uid(w, e), 4242);
}
