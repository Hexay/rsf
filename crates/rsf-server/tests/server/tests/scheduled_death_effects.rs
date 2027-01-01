//! `BasePlayer.ScheduledDeath` on a live server's `InvokeHandler`: who dies asleep in a safe zone, when,
//! and what the death says.

use std::path::Path;

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::{quat, v3};
use rsf_proto::generated::protobuf::{ApartmentBuilding, ApartmentRoom};
use serde_json::{Value, json};

use super::harness::{Harness, SEED, SIZE};
use super::invoke_effects::stay;
use crate::entity::invoke_handler::{InvokeHandler, Key};
use crate::entity::player::{Player, flags, life};
use crate::entity::saved::Restored;
use crate::entity::scheduled_death::SCHEDULED_DEATH;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::math::Vec3;
use crate::sim::Content;
use crate::testing::synthetic_truth_files;
use crate::truth::triggers::MonumentTriggers;
use crate::world::safe_zones::{SafeZone, SafeZones, Shape};

const USER: u64 = 22_000_000;
const BUILDING: u32 = 0x7600_0001;
const ROOM: u32 = 0x7600_0002;
const RADIUS: f32 = 20.0;

fn content() -> Content {
    let mut files = synthetic_truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    for (id, class, half) in [(BUILDING, "ApartmentBuilding", 1.0), (ROOM, "ApartmentRoom", 3.0)] {
        let path = format!("assets/test/{id:x}.prefab");
        e.push(json!({"prefabID": id, "path": path, "type": class, "typeChain": [class, "BaseEntity"], "fields": {}}));
        let bounds = json!({"center": {"x": 0.0, "y": 0.0, "z": 0.0}, "extents": {"x": half, "y": half, "z": half}});
        c["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": id, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "bounds": bounds, "components": []}));
    }
    files[1] = Value::Array(e).to_string();
    files[2] = c.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

/// A user awake in a world whose one safe zone is around it.
fn awake(handler: bool) -> (Harness, Entity, Vec3) {
    let mut h = Harness::with_content(|_| {}, content());
    if handler {
        h.sim.world_mut().insert_resource(InvokeHandler::default());
    }
    h.join(1, USER);
    let e = super::damage_fixture::player(&h, 1);
    let at = h.sim.world().get::<Transform>(e).unwrap().position;
    h.wake(1, at);
    zone_at(&mut h, at);
    stay(&mut h, 2);
    assert!(!asleep(&h, e));
    (h, e, at)
}

fn zone_at(h: &mut Harness, at: Vec3) {
    h.sim.world_mut().insert_resource(sphere_zone(at, RADIUS));
}

pub(super) fn sphere_zone(at: Vec3, radius: f32) -> SafeZones {
    let center = v3(at.x, at.y, at.z);
    let zone = SafeZone {
        center,
        radius,
        position: center,
        rotation: quat(0.0, 0.0, 0.0, 1.0),
        lossy_scale: v3(1.0, 1.0, 1.0),
        max_depth: 20.0,
        max_altitude: -1.0,
        shape: Shape::Sphere(radius),
        interest_layers: 131_072 | 0x200,
    };
    SafeZones(vec![zone], Default::default())
}

fn asleep(h: &Harness, e: Entity) -> bool {
    h.sim.world().get::<Player>(e).unwrap().has(flags::SLEEPING)
}

fn sleep(h: &mut Harness, e: Entity) {
    crate::entity::respawn::start_sleeping(h.sim.world_mut(), e);
    assert!(asleep(h, e));
}

fn dead(h: &Harness, e: Entity) -> bool {
    h.sim.world().get::<Player>(e).is_none_or(|p| p.lifestate == life::DEAD)
}

fn due_in(w: &World, e: Entity) -> Option<f32> {
    let now = crate::determinism::start::time(w);
    let h = w.resource::<InvokeHandler>();
    let k = Key::named(e, SCHEDULED_DEATH);
    let queued = h.queued().iter().find(|a| a.key == k).map(|a| a.initial);
    queued.or_else(|| h.listed_all().find(|(a, _)| a.key == k).map(|(_, due)| due - now))
}

#[test]
fn a_sleeper_in_a_safe_zone_dies_after_the_delay() {
    let (mut h, e, _) = awake(true);
    sleep(&mut h, e);
    assert_eq!(due_in(h.sim.world(), e), Some(1200.0));
    stay(&mut h, 1198);
    assert!(!dead(&h, e), "too early");
    stay(&mut h, 4);
    assert!(dead(&h, e));
    let story = crate::combat::persistence::last_life_story(h.sim.world(), USER).expect("its life ended");
    let info = story.death_info.unwrap();
    assert_eq!(info.attacker_name.as_deref(), Some("safezone"));
    assert_eq!(info.last_damage_type, crate::combat::damage::SUICIDE as i32);
    assert_eq!(story.generic_stats.iter().filter(|s| s.key.as_deref() == Some("death_suicide")).count(), 0, "no initiator");
}

#[test]
fn a_disconnected_sleeper_dies_and_is_gone() {
    let (mut h, e, _) = awake(true);
    h.disconnect(1);
    assert!(asleep(&h, e));
    stay(&mut h, 1198);
    assert!(!dead(&h, e), "too early");
    stay(&mut h, 5);
    assert!(h.sim.world().get_entity(e).is_err(), "KillMessage");
}

#[test]
fn outside_a_safe_zone_nothing_is_scheduled() {
    let (mut h, e, at) = awake(true);
    zone_at(&mut h, Vec3::new(at.x + 200.0, at.y, at.z));
    stay(&mut h, 2);
    sleep(&mut h, e);
    assert_eq!(due_in(h.sim.world(), e), None);
}

#[test]
fn waking_up_cancels_it() {
    let (mut h, e, _) = awake(true);
    sleep(&mut h, e);
    stay(&mut h, 600);
    assert!(due_in(h.sim.world(), e).is_some());
    crate::entity::player::end_sleeping(h.sim.world_mut(), e);
    assert!(!asleep(&h, e));
    stay(&mut h, 700);
    assert!(!dead(&h, e));
    assert_eq!(due_in(h.sim.world(), e), None);
}

/// A pinned replay has no handler: the recording's death is the only one.
#[test]
fn without_a_handler_nobody_dies() {
    let (mut h, e, _) = awake(false);
    sleep(&mut h, e);
    stay(&mut h, 1300);
    assert!(!dead(&h, e));
}

/// The rooms' owners against `USER`; `room` metres from the sleeper.
fn dies_in_a_room_of(owner: u64, room: f32) -> bool {
    let (mut h, e, at) = awake(true);
    let w = h.sim.world_mut();
    for (prefab, x) in [(BUILDING, 5.0), (ROOM, room)] {
        let spot = Vec3::new(at.x + x, at.y, at.z);
        let r = crate::entity::spawn::spawn_prefab(w, prefab, spot, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
        let mut rec = w.get::<Restored>(r).map(|r| r.0.clone()).unwrap_or_default();
        if prefab == ROOM {
            rec.apartment_room = Some(Box::new(ApartmentRoom { owners: vec![owner], ..Default::default() }));
        } else {
            rec.apartment_building = Some(Box::new(ApartmentBuilding::default()));
        }
        w.entity_mut(r).insert(Restored(rec));
    }
    sleep(&mut h, e);
    stay(&mut h, 1202);
    dead(&h, e)
}

#[test]
fn only_its_own_apartment_room_saves_a_sleeper() {
    assert!(!dies_in_a_room_of(USER, 0.0), "in its own room");
    assert!(dies_in_a_room_of(USER, 8.0), "outside its own room");
    assert!(dies_in_a_room_of(USER + 1, 0.0), "in somebody else's");
}

/// Saved asleep and loaded in a live server's boot, whose safe zones come from the truth directory.
#[test]
fn a_loaded_sleeper_has_four_times_the_delay() {
    const PATH: &str = "m/village.prefab/SafeZone";
    let (mut h, e, at) = awake(true);
    h.disconnect(1);
    let id: NetId = h.sim.world().get::<Networkable>(e).unwrap().id;
    let save = crate::world::sav::from_bytes(&crate::persist::write::to_bytes(h.sim.world()).0).unwrap();
    let truth = Path::new(env!("CARGO_TARGET_TMPDIR")).join("scheduled_death");
    std::fs::create_dir_all(&truth).unwrap();
    let bits = |v: f32| format!("{:08x}", v.to_bits());
    let zones = json!({"safeZones": [{"$path": PATH, "center": [bits(at.x), bits(at.y), bits(at.z)], "radius": bits(RADIUS)}]});
    std::fs::write(truth.join(format!("safezones.{SIZE}.{SEED}.json")), zones.to_string()).unwrap();
    let mut c = Content { save: Some(save), ..content() };
    c.truth.prefabs.monument_triggers = MonumentTriggers::from_json(
        r#"{"failed":[],"prefabs":[{"prefabID":9,"path":"m/village.prefab","triggers":[
            {"$type":"TriggerSafeZone","$path":"SafeZone","$interestLayers":131584,"$colliders":[]}]}]}"#,
    )
    .unwrap()
    .into();
    let start = |cfg: &mut crate::config::ServerConfig| {
        cfg.determ.start_follows = true;
        cfg.truth = truth.clone();
    };
    let mut h = Harness::with_content(start, c);
    crate::determinism::start::install_free(h.sim.world_mut());
    let e = h.sim.world().resource::<NetIndex>().0[&id];
    assert_eq!(due_in(h.sim.world(), e), Some(4800.0));
    stay(&mut h, 4797);
    assert!(!dead(&h, e), "too early");
    stay(&mut h, 6);
    assert!(dead(&h, e));
}
