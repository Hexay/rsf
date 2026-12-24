//! `BaseEntity.IsVisible` when the first hit is the direct parent (`entity::guards`).

use bevy_ecs::prelude::*;
use rsf_physics::layers::layer;
use rsf_physics::library::{ColliderLibrary, Part, PartShape};
use rsf_physics::{Vec3 as PVec3, v3};
use serde_json::{Value, json};

use super::car_lift_car::spawn;
use super::damage_fixture::truth_files;
use super::harness::Harness;
use crate::entity::guards::is_visible_from;
use crate::math::Vec3;
use crate::sim::Content;

/// 2 m cubes: a Vehicle_Detailed and a Construction one.
const VEHICLE: u32 = 0x7600_0001;
const WALL: u32 = 0x7600_0002;
/// Collider-less, their bounds inside the cubes.
const BOX: u32 = 0x7600_0003;
const SEEN_THROUGH: u32 = 0x7600_0004;
const PLAIN_LIGHT: u32 = 0x7600_0005;

const AT: Vec3 = Vec3::new(0.0, 30.0, 0.0);
const EYES: PVec3 = PVec3 { x: 2.5, y: 30.0, z: 0.0 };

fn content() -> Content {
    let mut files = truth_files();
    let mut list: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut comps: Value = serde_json::from_str(&files[2]).unwrap();
    let mut add = |id: u32, chain: &[&str], half: f32, fields: Value| {
        let path = format!("assets/test/sight{id}.prefab");
        let all = [chain, &["BaseCombatEntity", "BaseEntity"]].concat();
        list.push(json!({"prefabID": id, "path": path, "type": all[0], "typeChain": all, "fields": fields, "flags": 0}));
        let bounds = json!({"center": {"x": 0.0, "y": 0.0, "z": 0.0}, "extents": {"x": half, "y": half, "z": half}});
        comps["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": id, "path": path, "bounds": bounds, "components": []}));
    };
    let health = || json!({"startHealth": 100.0});
    add(VEHICLE, &["DecayEntity"], 1.0, health());
    add(WALL, &["DecayEntity"], 1.0, health());
    add(BOX, &["DecayEntity"], 0.3, health());
    for (id, through) in [(SEEN_THROUGH, true), (PLAIN_LIGHT, false)] {
        let fields = json!({"startHealth": 100.0, "ioType": "Electric", "inputs": [], "outputs": [], "visibilityPassesThroughParent": through});
        add(id, &["SimpleLight", "IOEntity", "DecayEntity"], 0.3, fields);
    }
    files[1] = Value::Array(list).to_string();
    files[2] = comps.to_string();
    let mut library = ColliderLibrary::default();
    for (id, layer) in [(VEHICLE, layer::VEHICLE_DETAILED), (WALL, layer::CONSTRUCTION)] {
        let shape = PartShape::Box { center: PVec3::ZERO, size: v3(2.0, 2.0, 2.0) };
        library.insert_prefab(id, vec![Part { layer, exclude_layers: 0, chain: Vec::new(), shape }]);
    }
    let physics = crate::physics::Physics { library: std::sync::Arc::new(library), ..crate::physics::Physics::empty() };
    Content { truth: crate::truth::parse(&files).unwrap(), physics: Some(physics), ..Default::default() }
}

fn seen(w: &World, e: Entity) -> bool {
    is_visible_from(w, e, EYES, 3.0)
}

/// Whether a `child` standing in a `host`, its child or not, is seen from outside.
fn seen_in(host: u32, child: u32, parented: bool) -> bool {
    let mut h = Harness::with_content(|_| {}, content());
    let w = h.sim.world_mut();
    let p = spawn(w, host, AT, None);
    let e = spawn(w, child, AT, parented.then_some(p));
    seen(w, e)
}

#[test]
fn a_vehicles_child_is_seen_through_its_detailed_colliders() {
    assert!(seen_in(VEHICLE, BOX, true));
    assert!(!seen_in(VEHICLE, BOX, false), "not its parent");
    assert!(!seen_in(WALL, BOX, true), "a Construction collider");
}

#[test]
fn a_light_with_the_field_set_is_seen_through_any_parent() {
    assert!(seen_in(WALL, SEEN_THROUGH, true));
    assert!(!seen_in(WALL, SEEN_THROUGH, false), "not its parent");
    assert!(!seen_in(WALL, PLAIN_LIGHT, true), "the field is false");
}

#[test]
fn only_the_direct_parent_is_seen_through() {
    let mut h = Harness::with_content(|_| {}, content());
    let w = h.sim.world_mut();
    let car = spawn(w, VEHICLE, AT, None);
    let module = spawn(w, BOX, AT, Some(car));
    let inner = spawn(w, BOX, AT, Some(module));
    assert!(seen(w, module));
    assert!(!seen(w, inner), "the hit is its grandparent's");
    let other = spawn(w, VEHICLE, Vec3::new(1.2, 30.0, 0.0), None);
    assert!(!seen(w, module), "{other:?} stands in front");
}
