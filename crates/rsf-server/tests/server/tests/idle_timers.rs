//! Invokes a live server queues whose body must do something: a chicken's eggs, a monument blocker's decay, a boat's
//! night lights and the map marker of a vending machine that moves.

use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};
use rsf_proto::generated::protobuf::MonumentBlocker;
use serde_json::{Value, json};

use super::harness::Harness;
use crate::base::flags::RESERVED5;
use crate::deployable::ctx;
use crate::deployable::display::vending_marker::VendMarker;
use crate::entity::Transform;
use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::saved::Restored;
use crate::entity::world_item::WorldItem;
use crate::gather::resource::Resource;
use crate::math::Vec3;
use crate::metabolism::tod::{TimeCurves, TodClock};
use crate::sim::Content;
use crate::testing::synthetic_truth_files;

const CHICKEN: u32 = 152_398_164;
const TUTORIAL_CHICKEN: u32 = 2_830_011_179;
const BLOCKER: u32 = 50_677_491;
const PLAIN: u32 = 0x7300_0001;
const EGG: i64 = 0x7300_0002;

fn content() -> Content {
    let mut files = synthetic_truth_files();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.push(json!({"itemid": EGG, "shortname": "egg", "displayName": "Egg", "stackable": 10, "flags": "0", "itemType": "Generic",
        "condition": {"enabled": false, "max": 0.0}, "components": []}));
    files[3] = Value::Array(items).to_string();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut add = |id: u32, path: &str, chain: &[&str], fields: Value| {
        e.push(json!({"prefabID": id, "path": path, "type": chain[0], "typeChain": chain, "fields": fields}));
    };
    let chicken = |egg: Value| json!({"EggDefinition": egg, "EggDropFrequency": 30.0, "EggDropLocalPos": {"x": 0.0, "y": 0.25, "z": -0.3}});
    add(CHICKEN, "assets/test/chicken.prefab", &["Chicken", "BaseEntity"], chicken(json!("item:egg")));
    add(TUTORIAL_CHICKEN, "assets/test/chicken.tutorial.prefab", &["Chicken", "BaseEntity"], chicken(Value::Null));
    add(BLOCKER, "assets/test/blocker.prefab", &["MonumentBlocker", "StagedResourceEntity", "ResourceEntity", "BaseEntity"],
        json!({"startHealth": 100.0, "DecayPerMinuteTick": 1.0, "DecayGracePeriodMinutes": 1440.0}));
    add(PLAIN, "assets/test/plain.prefab", &["BaseEntity"], json!({}));
    files[1] = Value::Array(e).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

/// A server booted as the binary boots, one player at the origin.
fn booted() -> Harness {
    let mut h = Harness::with_content(|c| c.spawn_point = Some(([0.0, 1.0, 0.0], Some(0.0))), content());
    crate::determinism::start::install_free(h.sim.world_mut());
    h.join(1, 100);
    h
}

fn spawn(w: &mut World, prefab: u32, at: Vec3) -> Entity {
    let e = crate::entity::spawn::spawn_prefab(w, prefab, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    e
}

fn pass(h: &mut Harness, seconds: u32) {
    for _ in 0..seconds * 4 {
        h.advance(Duration::from_millis(250));
    }
}

/// Where the eggs laid within `minutes` first lay.
fn eggs(prefab: u32, at: Vec3, minutes: u32) -> Vec<Vec3> {
    let mut h = booted();
    spawn(h.sim.world_mut(), prefab, at);
    let mut laid = std::collections::BTreeMap::new();
    for _ in 0..minutes * 60 {
        pass(&mut h, 1);
        let w = h.sim.world_mut();
        let mut q = w.query::<(Entity, &WorldItem, &Transform)>();
        for (e, _, t) in q.iter(w).filter(|(_, i, _)| i64::from(i.0.itemid) == EGG) {
            laid.entry(e).or_insert(t.position);
        }
    }
    laid.into_values().collect()
}

#[test]
fn a_chicken_lays_eggs_behind_it_while_a_player_is_near() {
    let laid = eggs(CHICKEN, Vec3::new(20.0, 1.0, 0.0), 10);
    // 49 in 100 of the 13 to 40 checks
    assert!((2..=30).contains(&laid.len()), "{laid:?}");
    assert!(laid.iter().all(|p| (p.x - 20.0).abs() < 1e-3 && (p.z + 0.3).abs() < 1e-3), "{laid:?}");
    assert!(eggs(CHICKEN, Vec3::new(200.0, 1.0, 0.0), 10).is_empty(), "nobody within 100 m");
    assert!(eggs(TUTORIAL_CHICKEN, Vec3::new(20.0, 1.0, 0.0), 10).is_empty(), "no EggDefinition");
}

#[test]
fn a_monument_blocker_decays_once_its_grace_is_over_and_the_grace_is_saved() {
    let mut h = booted();
    let w = h.sim.world_mut();
    let e = spawn(w, BLOCKER, Vec3::new(20.0, 1.0, 0.0));
    let health = |h: &Harness| h.sim.world().get::<Resource>(e).unwrap().health;
    pass(&mut h, 130);
    assert_eq!(health(&h), 100.0, "in its first day");
    let saved = |h: &mut Harness| {
        let save = crate::world::sav::from_bytes(&crate::persist::write::to_bytes(h.sim.world_mut()).0).unwrap();
        save.entities.iter().find_map(|s| s.monument_blocker.as_deref().map(|m| m.grace_period_timer))
    };
    let grace = saved(&mut h).unwrap();
    assert!((119.0..122.0).contains(&grace), "two ticks: {grace}");

    let mut h = booted();
    let w = h.sim.world_mut();
    let e = crate::entity::spawn::spawn_prefab(w, BLOCKER, Vec3::new(20.0, 1.0, 0.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    w.get_mut::<Restored>(e).unwrap().0.monument_blocker = Some(Box::new(MonumentBlocker { grace_period_timer: 1440.0 * 60.0 - 90.0 }));
    crate::lifecycle::server_init(w, e);
    pass(&mut h, 200);
    let left = h.sim.world().get::<Resource>(e).unwrap().health;
    assert_eq!(left, 98.0, "the ticks at 120 s and 180 s");
    assert_eq!(crate::monument_blocker::health_sync(h.sim.world(), e), Some(98.0), "what the client's health bar shows");
}

#[test]
fn a_scientist_boat_lights_up_at_night() {
    let mut h = booted();
    let w = h.sim.world_mut();
    w.insert_resource(TodClock::load(638_000_000_000_000_000, TimeCurves::new(&std::array::from_fn(|h| h as f32)), 45.0));
    let boat = spawn(w, PLAIN, Vec3::new(20.0, 1.0, 0.0));
    let ai = spawn(w, PLAIN, Vec3::new(20.0, 1.0, 0.0));
    w.entity_mut(ai).insert(crate::spawn_group::boat::BoatAi { boat, scientist: None });
    // as BoatAI.SetupInternal queues it
    invoke_randomized(w, ai, "BoatAI.NightCheck", 0.0, 30.0, 0.05);
    let lit = |h: &mut Harness, hour: f32| {
        h.sim.world_mut().resource_mut::<TodClock>().set_hour(hour);
        pass(h, 31);
        ctx::has(h.sim.world(), boat, RESERVED5)
    };
    assert_eq!([12.0, 21.0, 2.0, 9.0].map(|t| lit(&mut h, t)), [false, true, true, false]);
}

#[test]
fn a_moving_vending_machines_marker_follows_it() {
    let mut h = booted();
    let w = h.sim.world_mut();
    let from = Vec3::new(20.0, 1.0, 0.0);
    let [boat, machine, marker, fixed, fixed_marker] = [(); 5].map(|()| spawn(w, PLAIN, from));
    let to = crate::weapons::world_object::Parented { parent: boat, bone: 0, local_pos: rsf_physics::Vec3::ZERO, local_rot: rsf_physics::Quat::IDENTITY };
    w.entity_mut(machine).insert(to);
    for (m, vm) in [(marker, machine), (fixed_marker, fixed)] {
        let vm = Some(ctx::net_id(w, vm));
        w.entity_mut(m).insert(VendMarker { shop_name: "Boat shop".into(), vm });
        // as SetVendingMachine queues it
        invoke_randomized(w, m, "VendingMachineMapMarker.TryUpdatePosition", 30.0, 30.0, 10.0);
    }
    let there = Vec3::new(60.0, 1.0, 10.0);
    for e in [boat, machine, fixed] {
        w.get_mut::<Transform>(e).unwrap().position = there;
    }
    pass(&mut h, 41);
    let at = |e: Entity| h.sim.world().get::<Transform>(e).unwrap().position;
    assert_eq!(at(marker), there);
    assert_eq!(at(fixed_marker), from, "a machine without a parent never moves its marker");
}
