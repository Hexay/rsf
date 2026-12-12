//! Dropped items landing on a stack of the same item join it (`item_physics::merge`), and a
//! replay's recorded merges replace the contacts.

use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};

use super::gather::{Player, player};
use super::harness::*;
use crate::entity::invoke::{Invoke, Invokes};
use crate::entity::world_item::{WorldItem, drop};
use crate::gather::give::create;
use crate::item_physics::merge::PinnedBody;
use crate::math::Vec3;
use crate::world::WorldInfo;

const SCRAP: i32 = -932_201_673;
const STACK_FX: &str = "assets/bundled/prefabs/fx/notice/stack.world.fx.prefab";
const STACK_FX_ID: u32 = 4_000_000_001;

/// Waits `secs`; returns the entities the stack effect played on.
fn wait(p: &mut Player, secs: f32) -> Vec<u64> {
    let mut out = Vec::new();
    for _ in 0..(secs / 0.05).round() as u32 {
        let o = p.h.advance(Duration::from_millis(50));
        out.extend(packets(&o, 1).into_iter().filter_map(|k| match k {
            rsf_net::Packet::Effect(e) if e.0.pooledstringid == STACK_FX_ID => Some(e.0.entity.0),
            _ => None,
        }));
    }
    out
}

/// Pools the stack effect's name, which the test truth lacks.
fn pool_stack_fx(w: &mut World) {
    w.resource_mut::<crate::truth::StringPool>().insert(STACK_FX, STACK_FX_ID);
}

fn drop_scrap(p: &mut Player, n: i32, dx: f32, height: f32) -> Entity {
    let w = p.h.sim.world_mut();
    let g = w.resource::<WorldInfo>().height.height(p.pos.x + dx, p.pos.z + 2.0);
    let item = create(w, SCRAP, n).unwrap();
    drop(w, item, Vec3::new(p.pos.x + dx, g + height, p.pos.z + 2.0)).unwrap()
}

fn amount(p: &Player, e: Entity) -> Option<i32> {
    p.h.sim.world().get::<WorldItem>(e).map(|w| w.0.amount)
}

fn idle_destroy_at(p: &Player, e: Entity) -> f32 {
    let inv = p.h.sim.world().get::<Invokes>(e).unwrap();
    inv.0.iter().find(|(_, k, _)| *k == Invoke::IdleDestroy).unwrap().0
}

#[test]
fn an_item_landing_on_a_stack_of_its_kind_joins_it() {
    let mut p = player();
    pool_stack_fx(p.h.sim.world_mut());
    let below = drop_scrap(&mut p, 3, 0.0, 0.5);
    wait(&mut p, 2.0);
    let first_timer = idle_destroy_at(&p, below);
    let above = drop_scrap(&mut p, 2, 0.0, 1.5);
    let fx = wait(&mut p, 1.5);
    assert_eq!(amount(&p, below), Some(5), "the one it landed on takes the amount");
    assert_eq!(amount(&p, above), None, "the one that landed is destroyed");
    let id = p.h.sim.world().get::<crate::entity::Networkable>(below).unwrap().id.0;
    assert_eq!(fx, vec![id], "stack.world.fx once, on the stack");
    // The survivor's IdleDestroy restarted with the merge.
    assert!(idle_destroy_at(&p, below) > first_timer + 1.0);
}

#[test]
fn a_merge_crossing_a_world_model_size_redrops_the_stack() {
    let mut p = player();
    let w = p.h.sim.world_mut();
    pool_stack_fx(w);
    let defs = w.resource::<crate::truth::ItemDefinitions>();
    let defs: Vec<_> = defs
        .iter()
        .cloned()
        .map(|mut d| {
            if d.itemid == SCRAP {
                d.world_model_sizes = vec![5, 9];
                d.world_model_overrides = vec![0, 0];
            }
            d
        })
        .collect();
    w.insert_resource(crate::truth::ItemDefinitions::new(defs));
    let below = drop_scrap(&mut p, 3, 0.0, 0.5);
    wait(&mut p, 2.0);
    let uid = p.h.sim.world().get::<WorldItem>(below).unwrap().0.uid;
    drop_scrap(&mut p, 2, 0.0, 1.5);
    wait(&mut p, 1.5);
    let w = p.h.sim.world_mut();
    assert!(w.get_entity(below).is_err(), "the stack's old entity is killed");
    let mut q = w.query::<(Entity, &WorldItem)>();
    let found: Vec<_> = q.iter(w).map(|(e, i)| (e, i.0.uid, i.0.amount)).collect();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].1, found[0].2), (uid, 5), "the same item, re-dropped with the sum");
}

#[test]
fn a_stack_that_would_overflow_or_another_item_stays_apart() {
    let mut p = player();
    pool_stack_fx(p.h.sim.world_mut());
    let max = {
        let w = p.h.sim.world();
        w.resource::<crate::truth::ItemDefinitions>().get(SCRAP).unwrap().stackable
    };
    let below = drop_scrap(&mut p, max - 1, 0.0, 0.5);
    wait(&mut p, 2.0);
    let above = drop_scrap(&mut p, 2, 0.0, 1.5);
    let fx = wait(&mut p, 1.5);
    assert_eq!((amount(&p, below), amount(&p, above)), (Some(max - 1), Some(2)));
    assert!(fx.is_empty());
}

#[test]
fn a_replay_applies_the_recorded_merges_and_no_contacts() {
    let mut p = player();
    let w = p.h.sim.world_mut();
    pool_stack_fx(w);
    let mut pins = crate::gather::pins::SpawnPins::default();
    pins.stream = serde_json::from_str(
        r#"{"merges":[{"at":0.5,"from":901,"into":900,"from_fresh":true,"into_fresh":true},
                      {"at":0.6,"from":902,"into":900,"from_fresh":true,"into_fresh":true}]}"#,
    )
    .unwrap();
    w.insert_resource(pins);
    w.insert_resource(crate::populate::pinned::Delayed::default());
    crate::populate::pinned::start_clock(w);
    // Apart, so only the pin can merge them; touching, so no contact may.
    let a = drop_scrap(&mut p, 3, 0.0, 0.5);
    let b = drop_scrap(&mut p, 4, 3.0, 0.5);
    let c = drop_scrap(&mut p, 1, 0.0, 1.0);
    let w = p.h.sim.world_mut();
    w.entity_mut(a).insert(PinnedBody(900));
    w.entity_mut(b).insert(PinnedBody(901));
    let fx = wait(&mut p, 1.5);
    assert_eq!(amount(&p, a), Some(7), "901 joined 900 at 0.5 s");
    assert_eq!(amount(&p, b), None);
    assert_eq!(amount(&p, c), Some(1), "902 never matched, and the contact is the recording's to decide");
    assert_eq!(fx.len(), 1);
}
