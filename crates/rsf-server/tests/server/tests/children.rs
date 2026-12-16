//! Template children (`children::spawn_for`): a parented child joins its parent's group with its
//! local pose in the snapshot, a loose one gets its own cell, and both go when the root is killed.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use rsf_net::Packet;
use rsf_proto::generated::protobuf::{BaseEntity, Entity as ProtoEntity};

use super::gather::player;
use super::harness::*;
use crate::children::templates::{Attach, ChildDef, ChildTemplates};
use crate::children::{SpawnedBy, spawn_for};
use crate::entity::{NetId, NetIndex, Networkable, kill::kill};
use crate::math::Vec3;
use crate::testing::synthetic::{BARREL, HEMP};

fn def(prefab: u32, attach: Attach, dies: bool) -> ChildDef {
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
        reparent: None,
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
