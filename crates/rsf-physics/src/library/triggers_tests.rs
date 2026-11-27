use std::sync::Arc;

use super::super::{codec, codec_triggers};
use super::*;
use crate::layers::layer;
use crate::math::v3;
use crate::world::{ColliderRef, PhysicsWorld, QueryFilter, TriggerRef};

fn library() -> ColliderLibrary {
    let mesh = Arc::new(TriMesh::new(vec![v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0)], &[0, 1, 2]).unwrap_or_else(|| panic!("mesh")));
    let solid = Part { layer: layer::WORLD, exclude_layers: 0, chain: vec![], shape: PartShape::Box { center: Vec3::ZERO, size: Vec3::ONE } };
    let mut lib = ColliderLibrary::new("b".into(), HashMap::from([(7, vec![solid])]), vec![]);
    let capsule = PartShape::Capsule { center: v3(0.0, 0.5, 0.0), radius: 0.5, height: 1.1, direction: 1 };
    let trig = |shape| Part { layer: layer::BUSH, exclude_layers: 0, chain: vec![], shape };
    lib.triggers.meshes.push(mesh);
    lib.triggers.parts.insert(9, vec![trig(capsule), trig(PartShape::Mesh { mesh: 0, convex: false })]);
    let kind = DestroyKind::Random { seed: 3, probability: 0.5 };
    lib.triggers.destroyers.insert(9, vec![TriggerDestroyer { kind, chain: vec![], triggers: vec![1] }]);
    lib
}

#[test]
fn sidecar_round_trips_and_leaves_the_main_file_alone() {
    let lib = library();
    let bytes = codec_triggers::encode(&lib.build, &lib.triggers);
    let (build, t) = codec_triggers::decode(&bytes).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(build, "b");
    assert_eq!(t.parts, lib.triggers.parts);
    assert_eq!(t.destroyers, lib.triggers.destroyers);
    assert_eq!(t.meshes.len(), 1);
    let plain = ColliderLibrary::new("b".into(), lib.prefabs.clone(), vec![]);
    assert_eq!(codec::encode(&lib), codec::encode(&plain), "triggers stay out of colliders.bin");
    assert_eq!(codec::decode(&codec::encode(&lib)).map(|l| l.trigger_count()).ok(), Some(0));
}

#[test]
fn only_queries_that_opt_in_hit_triggers() {
    let lib = library();
    let mut placed = Vec::new();
    lib.instantiate_triggers(9, v3(10.0, 0.0, 10.0), Quat::IDENTITY, Vec3::ONE, 0, &mut placed);
    assert_eq!(placed.len(), 2);
    let mut world = PhysicsWorld::new(None, Vec::new());
    world.set_static_triggers(placed);
    let filter = QueryFilter::mask(1 << layer::BUSH);
    let (from, down) = (v3(10.0, 5.0, 10.0), v3(0.0, -1.0, 0.0));
    assert!(world.raycast(from, down, 10.0, &filter).is_none());
    let hit = world.raycast(from, down, 10.0, &filter.with_triggers()).unwrap_or_else(|| panic!("no hit"));
    assert_eq!(hit.collider, ColliderRef::Trigger(TriggerRef::Static(0)));
    assert!((hit.point.y - 1.05).abs() < 1e-4, "capsule top {}", hit.point.y);
    assert!(!world.check_sphere(v3(10.0, 0.5, 10.0), 0.1, &filter));
    assert!(world.check_sphere(v3(10.0, 0.5, 10.0), 0.1, &filter.with_triggers()));
    let h = world.add_trigger(Collider { geom: crate::shape::Geom::Sphere { center: v3(30.0, 0.0, 0.0), radius: 1.0 }, layer: layer::BUSH, owner: 5, px: None });
    assert!(world.check_sphere(v3(30.0, 0.0, 0.0), 0.1, &filter.with_triggers()));
    world.remove_trigger(h);
    assert!(!world.check_sphere(v3(30.0, 0.0, 0.0), 0.1, &filter.with_triggers()));
}

#[test]
fn destroyers_remove_their_triggers() {
    let lib = library();
    let all = |k: u32| lib.destroyed(9, v3(k as f32 * 37.0, 0.0, k as f32 * 911.0), Quat::IDENTITY, Vec3::ONE, 12345, |_| false).triggers;
    let gone: Vec<Vec<u32>> = (0..64).map(all).collect();
    assert!(gone.iter().any(|g| g == &[1]) && gone.iter().any(Vec::is_empty));
}
