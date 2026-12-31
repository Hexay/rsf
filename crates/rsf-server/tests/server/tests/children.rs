//! Template children (`children::spawn_for`): a parented child joins its parent's group with its
//! local pose in the snapshot, a loose one gets its own cell, and both go when the root is killed.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use rsf_net::Packet;
use rsf_proto::generated::protobuf::{BaseEntity, Entity as ProtoEntity};
use serde_json::{Value, json};

use super::damage_fixture::truth_files;
use super::gather::player;
use super::harness::*;
use crate::children::templates::{Attach, ChildDef, ChildTemplates};
use crate::children::{SpawnedBy, spawn_for};
use crate::entity::groups::SubscriberIndex;
use crate::entity::{NetId, NetIndex, Networkable, Transform, kill::kill};
use crate::math::Vec3;
use crate::net::ConnId;
use crate::sim::Content;
use crate::testing::synthetic::{BARREL, HEMP};

pub(super) fn def(prefab: u32, attach: Attach, dies: bool) -> ChildDef {
    ChildDef {
        prefab,
        attach,
        pos: rsf_physics::v3(0.0, 1.0, 0.5),
        rot: rsf_physics::quat(0.0, 0.0, 0.0, 1.0),
        special_group: None,
        saved: true,
        dies_with_root: dies,
        marker: false,
        skip: false,
        embedded: false,
        nested_at: None,
        reparent: None,
        keeper: None,
        disk: ProtoEntity {
            base_entity: Some(Box::new(BaseEntity::default())),
            ..Default::default()
        },
    }
}

#[test]
fn template_children_spawn_with_their_root_and_die_with_it() {
    let mut p = player();
    let barrel = p.spawn(BARREL, Vec3::new(2.0, 0.0, 0.0));
    let w = p.h.sim.world_mut();
    let defs = vec![
        def(HEMP, Attach::Parent { index: 0, bone: 7 }, true),
        def(HEMP, Attach::Loose, true),
        def(HEMP, Attach::Loose, false),
    ];
    w.insert_resource(ChildTemplates(HashMap::from([(BARREL, Arc::new(defs))])));
    let root = w.resource::<NetIndex>().0[&NetId(barrel)];
    spawn_for(w, root);
    let mut kids: Vec<(u64, Option<u32>, bool)> = w
        .query::<(&Networkable, Option<&SpawnedBy>)>()
        .iter(w)
        .filter(|(n, _)| n.prefab_id == HEMP)
        .map(|(n, s)| (n.id.0, n.group, s.is_some()))
        .collect();
    kids.sort_unstable();
    assert_eq!(kids.len(), 3);
    let root_group = w.get::<Networkable>(root).unwrap().group;
    assert_eq!(kids[0].1, root_group, "a parented child shares its parent's group");
    assert_eq!(kids.iter().map(|k| k.2).collect::<Vec<_>>(), [true, true, false]);
    let out = p.h.advance(Duration::from_millis(100));
    let parented = packets(&out, 1).into_iter().find_map(|pk| match pk {
        Packet::Entities(e) if e.entity.base_networkable.as_ref().is_some_and(|b| b.uid.0 == kids[0].0) => Some(e.entity),
        _ => None,
    });
    let parented = parented.expect("the parented child is networked");
    assert_eq!(parented.parent.as_ref().map(|p| (p.uid.0, p.bone)), Some((barrel, 7)));
    assert_eq!(parented.base_entity.as_ref().map(|b| (b.pos.y, b.pos.z)), Some((1.0, 0.5)));
    let w = p.h.sim.world_mut();
    kill(w, root);
    let index = &w.resource::<NetIndex>().0;
    assert!(!index.contains_key(&NetId(kids[0].0)) && !index.contains_key(&NetId(kids[1].0)));
    assert!(index.contains_key(&NetId(kids[2].0)), "a child that outlives its root stays");
}

const ROOT: u32 = 0x7601_0001;

/// Player 1 joined, then a fresh entity of `class` 3 m away with `defs`: what player 1 gets, and the children's ids.
fn fresh(class: &[&str], fields: Value, defs: Vec<ChildDef>) -> (Vec<Packet>, Vec<u64>) {
    let mut files = truth_files();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let chain = [class, &["DecayEntity", "BaseCombatEntity", "BaseEntity"]].concat();
    list.push(json!({"prefabID": ROOT, "path": "assets/test/root.prefab", "type": chain[0], "typeChain": chain, "fields": fields, "flags": 0}));
    files[1] = Value::Array(list).to_string();
    let content = Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() };
    let mut h = Harness::with_content(|_| {}, content);
    h.join(1, 7);
    h.advance(Duration::from_secs(2));
    let w = h.sim.world_mut();
    let me = w.resource::<SubscriberIndex>().0[&ConnId(1)];
    let at = w.get::<Transform>(me).unwrap().position;
    let made = defs.len();
    w.insert_resource(ChildTemplates(HashMap::from([(ROOT, Arc::new(defs))])));
    crate::entity::spawn::create_entity(w, ROOT, Vec3::new(at.x + 3.0, at.y, at.z), Vec3::ZERO).unwrap();
    let mut kids: Vec<u64> = w.query::<&Networkable>().iter(w).filter(|n| n.prefab_id == HEMP).map(|n| n.id.0).collect();
    kids.sort_unstable();
    let kids = kids.split_off(kids.len() - made);
    let out = h.advance(Duration::from_millis(500));
    (packets(&out, 1), kids)
}

fn snapshots(got: &[Packet], id: u64) -> usize {
    got.iter().filter(|p| matches!(p, Packet::Entities(e) if e.entity.base_networkable.as_ref().is_some_and(|b| b.uid.0 == id))).count()
}

/// ServerInit's child spawns before its parent has a group: only the group transition's queue sends it.
#[test]
fn a_child_of_server_init_is_sent_once() {
    for class in ["SteeringWheel", "BiofuelGenerator", "WeaponRack"] {
        let (got, kids) = fresh(&[class], json!({"startHealth": 100.0}), vec![def(HEMP, Attach::Parent { index: 0, bone: 0 }, true)]);
        assert_eq!(snapshots(&got, kids[0]), 1, "{class}");
    }
}

/// ModularCar.ServerInit makes the modules (and they their storages); an embedded child follows base.Spawn's send.
#[test]
fn a_cars_modules_are_sent_once_and_its_embedded_child_twice() {
    let embedded = ChildDef { embedded: true, ..def(HEMP, Attach::Parent { index: 0, bone: 0 }, true) };
    let defs = vec![def(HEMP, Attach::Parent { index: 0, bone: 0 }, true), def(HEMP, Attach::Parent { index: 1, bone: 0 }, true), embedded];
    let (got, kids) = fresh(&["ModularCar", "BaseModularVehicle", "GroundVehicle", "BaseVehicle", "BaseMountable"], json!({"startHealth": 100.0}), defs);
    assert_eq!(kids.iter().map(|&k| snapshots(&got, k)).collect::<Vec<_>>(), [1, 1, 2]);
}

/// SlotMachine.Spawn spawns its storage at the world origin and parents it afterwards. Gotcha: this player's
/// subscriptions may reach the origin's cell, then it also gets Spawn's own send, without a parent.
#[test]
fn a_child_parented_after_its_spawn_changes_group_and_is_sent_once() {
    let (got, kids) = fresh(&["SlotMachine", "BaseMountable"], json!({"startHealth": 100.0}), vec![def(HEMP, Attach::Parent { index: 0, bone: 0 }, true)]);
    let change = got.iter().position(|p| matches!(p, Packet::GroupChange(g) if g.id == kids[0])).unwrap();
    let parented = |p: &Packet| match p {
        Packet::Entities(e) if e.entity.base_networkable.as_ref().is_some_and(|b| b.uid.0 == kids[0]) => Some(e.entity.parent.is_some()),
        _ => None,
    };
    assert!(got[..change].iter().filter_map(parented).all(|p| !p), "not parented yet");
    assert_eq!(got[change..].iter().filter_map(parented).collect::<Vec<_>>(), [true]);
}

/// SendNetworkUpdate_Flags returns before `isSpawned`: flags set in ServerInit go with the first snapshot.
#[test]
fn flags_set_in_server_init_send_no_entity_flags() {
    let fields = json!({"startHealth": 100.0, "recyclerType": "Green"});
    let (got, _) = fresh(&["Recycler", "StorageContainer"], fields, vec![]);
    assert!(got.iter().any(|p| matches!(p, Packet::Entities(e) if e.entity.base_entity.as_ref().is_some_and(|b| b.flags & 0x8_0000 != 0))), "the first snapshot has Reserved11");
    assert!(!got.iter().any(|p| matches!(p, Packet::EntityFlags(_))));
}
