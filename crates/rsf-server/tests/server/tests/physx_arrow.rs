//! A shot arrow that sticks stays where it hit in the PhysX scene and sends no position (`DroppedItem.StickIn`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::MutexGuard;

use bevy_ecs::prelude::Entity;
use rsf_net::Packet;
use rsf_physics::Vec3 as PVec3;

use super::damage_fixture::{Fight, player};
use super::guns_fixture::validate_logs;
use super::harness::{Harness, packets};
use super::physx_player_boat::{boot, one_scene};
use super::weapons::{SPINE3, draw_bow, flown, shoot, strike, world_items};
use super::weapons_fixture::{ARROW, hold, rpc};
use crate::combat::data::CombatData;
use crate::truth::StringPool;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::guns::magazine::Magazine;
use crate::item_physics::parented::is_kinematic;
use crate::math::Vec3;
use crate::rand::Draws;
use crate::weapons::world_object::Parented;

/// Gentle ground.
const LAND: [f32; 2] = [13.0, -123.0];
const STEP: f32 = 0.0625;
/// accept-commands-v1's first two calls: one sticks in a stag (break, stick, `OnParented`), the next breaks (one draw).
const CALLS: [[u32; 8]; 2] = [
    [2460904787, 1587001654, 2404157773, 754599467, 754599467, 3453973010, 778189974, 3314540278],
    [2621122948, 2621150331, 2731808124, 431537693, 2621150331, 2731808124, 431537693, 1552597927],
];

/// Gotcha: `f` drops before `_lock`.
struct Range {
    f: Fight,
    _lock: MutexGuard<'static, ()>,
    held: u64,
}

fn range() -> Range {
    let lock = one_scene();
    let mut sim = boot();
    let combat = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(crate::config::DEFAULT_COMBAT);
    let combat = CombatData::from_json(&std::fs::read_to_string(combat).unwrap(), sim.world().resource::<StringPool>()).unwrap();
    sim.world_mut().insert_resource(combat);
    let mut f = Fight::joined(Harness::from_sim(sim));
    for (conn, x) in [(1, LAND[0]), (2, LAND[0] + 1.0)] {
        let p = player(&f.h, conn);
        let w = f.h.sim.world_mut();
        let at = Vec3::new(x, w.resource::<crate::world::WorldInfo>().height.height(x, LAND[1]), LAND[1]);
        crate::entity::antihack::teleport(w, p, at);
        if conn == 1 { f.a_pos = at } else { f.b_pos = at }
    }
    f.wait(1.0);
    let held = draw_bow(&mut f);
    let w = f.h.sim.world();
    let bow = w.resource::<NetIndex>().0[&NetId(held)];
    assert_eq!(w.get::<Magazine>(bow).map(|m| m.contents), Some(1), "the bow is drawn");
    f.h.sim.world_mut().insert_resource(Draws::new(HashMap::from([("BasePlayer.CreateWorldProjectile".to_owned(), CALLS.to_vec())])));
    Range { f, _lock: lock, held }
}

fn id(f: &Fight, e: Entity) -> u64 {
    f.h.sim.world().get::<Networkable>(e).unwrap().id.0
}

/// A shoots B in the chest; the arrow in B.
fn arrow_in_b(r: &mut Range) -> Entity {
    let vel = rsf_physics::v3(50.0, 0.0, 0.0);
    let b = id(&r.f, player(&r.f.h, 2));
    let ((), refused) = validate_logs(|| {
        shoot(&mut r.f, r.held, ARROW, 1, vel);
        let (hit, hv) = flown(&r.f, vel, 0.014, 0.75, 0.005);
        strike(&mut r.f, 1, b, SPINE3, hit, hv, 0.014);
    });
    let items = world_items(&mut r.f);
    let (e, _) = items.iter().find(|(_, i)| i.0.itemid == ARROW).unwrap_or_else(|| panic!("no arrow in the world: {refused:?}"));
    assert_eq!(r.f.h.sim.world().get::<Parented>(*e).map(|p| p.parent), Some(player(&r.f.h, 2)));
    *e
}

fn arrows(f: &mut Fight) -> usize {
    world_items(f).iter().filter(|(_, i)| i.0.itemid == ARROW).count()
}

/// `EntityPosition`s of `e` that A gets over `steps` fixed steps.
fn positions(f: &mut Fight, e: Entity, steps: u32) -> usize {
    let uid = id(f, e);
    (0..steps).flat_map(|_| packets(&f.wait(STEP), 1)).filter(|p| matches!(p, Packet::EntityPosition(e) if e.id == uid)).count()
}

fn at(f: &Fight, e: Entity) -> PVec3 {
    f.h.sim.world().get::<Transform>(e).unwrap().position.into()
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn an_arrow_stuck_in_a_player_sends_no_position() {
    let mut r = range();
    let e = arrow_in_b(&mut r);
    let local = r.f.h.sim.world().get::<Parented>(e).unwrap().local_pos;
    // past the first `SleepCheck` (5.5 s + 1.1)
    assert_eq!(positions(&mut r.f, e, 120), 0);
    assert_eq!(r.f.h.sim.world().get::<Parented>(e).unwrap().local_pos, local);
    assert!(is_kinematic(r.f.h.sim.world(), e));
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_stuck_arrow_takes_its_parenting_draw_in_the_recorded_call() {
    let mut r = range();
    arrow_in_b(&mut r);
    let (bow, held) = (r.f.a_item, r.held);
    hold(&mut r.f, bow, 2.0);
    rpc(&mut r.f, held, crate::weapons::bow::BOW_RELOAD, Vec::new());
    let vel = rsf_physics::v3(0.0, -50.0, 0.0);
    shoot(&mut r.f, held, ARROW, 2, vel);
    let (hit, hv) = flown(&r.f, vel, 0.029, 0.75, 0.005);
    strike(&mut r.f, 2, 0, 0, hit, hv, 0.029);
    assert_eq!(arrows(&mut r.f), 1, "vanilla's second arrow broke");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn an_arrow_falls_and_is_sent_once_its_holder_is_gone() {
    let mut r = range();
    let e = arrow_in_b(&mut r);
    let before = at(&r.f, e);
    crate::item_physics::parented::on_parent_removed(r.f.h.sim.world_mut(), e);
    let sent = positions(&mut r.f, e, 24);
    assert!(at(&r.f, e).y < before.y - 0.5, "from {before:?} to {:?}", at(&r.f, e));
    assert!(sent > 3, "{sent} positions");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_saved_arrow_in_a_wall_stays_in_it() {
    let mut r = range();
    let e = arrow_in_b(&mut r);
    let w = r.f.h.sim.world_mut();
    let info = crate::entity::save::SaveInfo { for_connection: crate::net::ConnId(0), time: 0.0, frame: 0, real: None, for_disk: true };
    let mut rec = crate::entity::save::save(w, e, info).unwrap();
    rec.parent = None;
    rec.base_networkable.as_mut().unwrap().uid.0 = 9_000_001;
    let pos = &mut rec.base_entity.as_mut().unwrap().pos;
    (pos.x, pos.z) = (LAND[0] + 3.0, LAND[1]);
    pos.y = w.resource::<crate::world::WorldInfo>().height.height(pos.x, pos.z) + 2.0;
    let saved = crate::persist::load::spawn_records(w, &[rec], &mut |_| {}).unwrap()[0];
    let before = at(&r.f, saved);
    assert_eq!(positions(&mut r.f, saved, 24), 0);
    assert_eq!(at(&r.f, saved), before);
}
