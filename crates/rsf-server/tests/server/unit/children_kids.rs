//! `parented_children` answers as a scan of every entity's `parent_of` does, in the same order, whatever happened to the links.

use std::collections::HashSet;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as Record, ParentInfo};
use rsf_server::base::slots::{Child, children_of};
use rsf_server::children::links::sort_in_add_order;
use rsf_server::children::{parent_of, parented_children, parents};
use rsf_server::entity::net_cached::of_prefab_ids;
use rsf_server::entity::networkable_port::{register_id, unregister_id};
use rsf_server::entity::saved::Restored;
use rsf_server::entity::{NetId, NetIndex, Networkable};
use rsf_server::weapons::world_object::Parented;

fn scan(w: &mut World, parent: Entity) -> Vec<Entity> {
    let all: Vec<(u64, Entity)> = w.query::<(&Networkable, Entity)>().iter(w).map(|(n, e)| (n.id.0, e)).collect();
    let mut kids: Vec<_> = all.into_iter().filter(|&(_, e)| parent_of(w, e) == Some(parent)).collect();
    kids.sort_unstable();
    kids.into_iter().map(|(_, e)| e).collect()
}

fn id_of(e: Entity, w: &World) -> NetId {
    w.get::<Networkable>(e).unwrap().id
}

fn slot_scan(w: &mut World, parent: Entity) -> Vec<Entity> {
    let id = id_of(parent, w);
    let mut kids: Vec<_> = w.query::<(&Networkable, Entity, &Child)>().iter(w).filter(|k| k.2.parent == id).map(|k| (k.0.id, k.1)).collect();
    match w.resource::<NetIndex>().0.get(&id) {
        Some(&p) => sort_in_add_order(w, p, &mut kids),
        None => kids.sort_unstable(),
    }
    kids.into_iter().map(|k| k.1).collect()
}

fn entity(w: &mut World, id: u64) -> Entity {
    let e = w.spawn(Networkable { id: NetId(id), prefab_id: 1 + u32::from(id.is_multiple_of(3)), group: None, creation_frame: 0 }).id();
    register_id(w, e);
    e
}

fn under(parent: Entity) -> Parented {
    Parented { parent, bone: 0, local_pos: Default::default(), local_rot: Default::default() }
}

fn saved_under(uid: u64) -> Restored {
    let parent = ParentInfo { uid: rsf_proto::generated::global::NetworkableId(uid), bone: 0 };
    Restored(Record { parent: Some(Box::new(parent)), ..Default::default() })
}

#[test]
fn children_match_a_scan_through_every_change() {
    let mut w = World::new();
    w.insert_resource(NetIndex::default());
    // spawned from the highest id down, so that spawn order is not net id order
    let mut all: Vec<Entity> = (1..=40).rev().map(|id| entity(&mut w, id)).collect();
    let (mut seed, mut next_id, mut found) = (7u64, 41, 0);
    let mut draw = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % n
    };
    for step in 0..3000 {
        let i = draw(all.len());
        let (e, other) = (all[i], all[draw(all.len())]);
        match draw(12) {
            0..=2 => {
                // an id nobody has yet too: the parent may come later
                let parent = NetId(draw(next_id as usize + 3) as u64 + 1);
                w.entity_mut(e).insert(Child { parent, bone: 0 });
            }
            3..=5 => {
                w.entity_mut(e).insert(under(other));
            }
            6 => {
                w.entity_mut(e).remove::<Child>();
            }
            7 => {
                w.entity_mut(e).remove::<Parented>();
            }
            8 => unregister_id(&mut w, e),
            9 => register_id(&mut w, e),
            10 => {
                unregister_id(&mut w, e);
                w.despawn(e);
                all[i] = entity(&mut w, next_id);
                next_id += 1;
            }
            _ => {
                let uid = draw(next_id as usize) as u64 + 1;
                let id = NetId(next_id);
                let new = w.spawn((Networkable { id, prefab_id: 1, group: None, creation_frame: 0 }, saved_under(uid))).id();
                register_id(&mut w, new);
                next_id += 1;
                let old = std::mem::replace(&mut all[i], new);
                unregister_id(&mut w, old);
                w.despawn(old);
            }
        }
        for &p in &all {
            let want = scan(&mut w, p);
            found += want.len();
            assert_eq!(parented_children(&w, p), want, "step {step}");
            let id = id_of(p, &w);
            assert_eq!(children_of(&mut w, id), slot_scan(&mut w, p), "step {step}");
        }
        let named: HashSet<Entity> = w.query::<Entity>().iter(&w).filter_map(|e| parent_of(&w, e)).collect();
        assert_eq!(parents(&w), named, "step {step}");
        let mut of_two: Vec<(u64, Entity)> = w.query::<(&Networkable, Entity)>().iter(&w).filter(|(n, _)| n.prefab_id == 2).map(|(n, e)| (n.id.0, e)).collect();
        of_two.sort_unstable();
        assert_eq!(of_prefab_ids(&w, |id| id == 2), of_two, "step {step}");
    }
    assert!(found > 10_000, "{found}");
}
