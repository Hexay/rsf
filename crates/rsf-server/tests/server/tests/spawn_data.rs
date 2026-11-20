//! Spawn configuration: spawns.json parsing, prefab lists, decor jitter, the RNG contract.

use serde_json::json;

use super::spawn::{MONUMENT, def, layers, world};
use crate::math::Vec3;
use crate::spawn::decor::{self, DecorComponent};
use crate::spawn::prefabs;
use crate::spawn::{Quat, SpawnFilter, SpawnRng, XorshiftRng};
use crate::truth::spawns::SpawnPopulations;

#[test]
fn spawn_prefab_resolution() {
    let known = [
        (
            3,
            "Assets/bundled/Prefabs/autospawn/resource/loot/Trash-Pile-1.prefab",
        ),
        (
            1,
            "Assets/bundled/Prefabs/autospawn/resource/loot/Loot-Barrel-1.prefab",
        ),
        (
            2,
            "Assets/bundled/Prefabs/autospawn/resource/loot/sub/X.prefab",
        ),
        (4, "assets/prefabs/misc/junkpile/junkpile_a.prefab"),
    ]
    .map(|(id, p)| (id, p.to_owned()));
    let mut d = def(1.0);
    d.resource_folder = "resource/loot".into();
    let ids: Vec<u32> = prefabs::resolve(&d, &known).iter().map(|p| p.id).collect();
    assert_eq!(ids, [1, 3]);
    d.resource_list = vec![
        "assets/prefabs/misc/junkpile/junkpile_a.prefab".into(),
        "missing".into(),
    ];
    assert_eq!(prefabs::resolve(&d, &known).len(), 1);
}

#[test]
fn spawn_populations_json() {
    let json = r#"{"handler": {"PlacementMask": 8388608, "PlacementCheckMask": -962362623,
        "PlacementCheckHeight": 50.0, "RadiusCheckMask": 2228224, "RadiusCheckDistance": 5.0,
        "BoundsCheckMask": 1, "MinSpawnsPerTick": 100, "MaxSpawnsPerTick": 100, "TickInterval": 60.0},
      "populations": [{"$name": "loot", "$type": "DensitySpawnPopulation", "_targetDensity": 25.0,
        "Filter": {"BiomeType": "-1", "SplatType": "Grass, Forest", "TopologyAll": "0",
          "TopologyAny": "Monument", "TopologyNot": "Cliff, Summit, -201"},
        "ResourceList": [], "FilterOutMonuments": []},
        {"$name": "tug", "$type": "SpawnPointSpawnPopulation", "ResourceList": ["a.prefab"]}],
      "convarPopulations": []}"#;
    let s = SpawnPopulations::from_json(json).unwrap();
    assert_eq!(s.handler.placement_check_mask, (-962362623i32) as u32);
    let loot = &s.populations[0];
    assert_eq!(loot.filter.splat_type, 48);
    assert_eq!(loot.filter.topology_any, MONUMENT);
    assert_eq!(loot.filter.topology_not, 2 | 4 | -201);
    let defaults = (
        loot.cluster_size_max,
        loot.spawn_attempts_initial,
        loot.target_density,
    );
    assert_eq!(defaults, (1, 20, 25.0));
    assert!(!s.populations[1].is_density() && s.populations[1].filter == SpawnFilter::default());
    assert!(SpawnPopulations::from_json(&json.replace("Monument", "Nope")).is_err());
}

#[test]
fn spawn_decor_jitter() {
    let w = world(layers(4, |_, _| 0));
    let comps: Vec<DecorComponent> = [
        json!({"$type": "DecorScale", "$name": "tree", "MinScale": {"x": 1.0, "y": 1.0, "z": 1.0},
               "MaxScale": {"x": 1.25, "y": 1.5, "z": 1.25}}),
        json!({"$type": "DecorRotate", "$name": "tree"}),
        json!({"$type": "Spawnable", "$name": "tree"}),
        json!({"$type": "DecorOffset", "$name": "tree/child", "MinOffset": {"x": 5.0, "y": 0.0, "z": 0.0},
               "MaxOffset": {"x": 5.0, "y": 0.0, "z": 0.0}}),
    ]
    .iter()
    .filter_map(DecorComponent::from_json)
    .collect();
    assert_eq!(comps.len(), 3);
    let pos = Vec3::new(-120.5, 3.0, 77.25);
    let one = Vec3::new(1.0, 1.0, 1.0);
    let (p, r, s) = decor::apply(&comps, pos, Quat::IDENTITY, one, 12345, &w);
    assert_eq!(p, pos, "the non-root offset is never applied");
    assert!((1.0..=1.25).contains(&s.x) && s.x == s.z);
    assert!(((s.y - 1.0) - 2.0 * (s.x - 1.0)).abs() < 1e-5);
    assert!(r.x.abs() < 1e-6 && r.z.abs() < 1e-6 && r != Quat::IDENTITY);
    let one = Vec3::new(1.0, 1.0, 1.0);
    assert_eq!(decor::scale_only(&comps, pos, Quat::IDENTITY, one, 12345, &w), s);
    assert_ne!(decor::scale_only(&comps, pos, Quat::IDENTITY, one, 54321, &w), s);
}

#[test]
fn spawn_rng_unity_semantics() {
    let mut r = XorshiftRng(1);
    assert_eq!(r.range_i(4, 4), 4);
    assert!((0..1000).all(|_| (0..3).contains(&r.range_i(0, 3))));
}
