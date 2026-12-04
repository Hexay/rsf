//! The building fixture's physics: box skin colliders, a player capsule, a sloped terrain and
//! optional World boxes (approximations, not baked; see `super::building_fixture`).

use std::collections::HashMap;
use std::sync::Arc;

use rsf_physics::library::{ColliderLibrary, Part, PartShape};
use rsf_physics::{Collider, Geom, PhysicsWorld, Terrain, v3};

use super::building_fixture::DOOR;
use super::harness::SIZE;
use crate::physics::Physics;
use crate::testing::SYNTHETIC_RES;

const PLAYER: u32 = 4_108_440_852;

fn bx(layer: u8, c: [f32; 3], s: [f32; 3]) -> Part {
    Part {
        layer,
        exclude_layers: 0,
        chain: Vec::new(),
        shape: PartShape::Box {
            center: v3(c[0], c[1], c[2]),
            size: v3(s[0], s[1], s[2]),
        },
    }
}

/// Box skin colliders on the Construction layer per grade skin prefab (a wall's on its `full`
/// variant, `super::skin_fixture`), a player capsule, and optional static World boxes `(center, size)`.
pub fn physics(pool: &HashMap<String, u32>, rocks: &[([f32; 3], [f32; 3])]) -> Physics {
    let mut prefabs = HashMap::new();
    for grade in ["twig", "wood", "stone"] {
        let skin = |name: &str| {
            pool[&format!("assets/prefabs/building core/{name}/{name}.{grade}.prefab")]
        };
        prefabs.insert(
            skin("foundation"),
            vec![bx(21, [0.0, -1.4, 0.0], [3.0, 2.8, 3.0])],
        );
        let full = pool[&super::skin_fixture::wall_full(grade)];
        prefabs.insert(full, vec![bx(21, [0.0, 1.5, 0.0], [0.2, 3.0, 3.0])]);
        prefabs.insert(
            skin("wall.doorway"),
            vec![
                bx(21, [0.0, 1.5, 1.2], [0.2, 3.0, 0.6]),
                bx(21, [0.0, 1.5, -1.2], [0.2, 3.0, 0.6]),
                bx(21, [0.0, 2.6, 0.0], [0.2, 0.8, 1.8]),
            ],
        );
    }
    // The wooden door's leaf (an approximation of the baked mesh).
    prefabs.insert(DOOR, vec![bx(21, [0.0, 1.1, 0.0], [0.1, 2.2, 1.2])]);
    prefabs.insert(
        PLAYER,
        vec![Part {
            layer: 17,
            exclude_layers: 0,
            chain: Vec::new(),
            shape: PartShape::Capsule {
                center: v3(0.0, 0.9, 0.0),
                radius: 0.5,
                height: 1.8,
                direction: 1,
            },
        }],
    );
    let library = ColliderLibrary::new("fixture".into(), prefabs, Vec::new());
    let short = |y: f32| (((y + 500.0) / 1000.0) * 32766.0).round() as i16;
    let heights: Vec<i16> = (0..SYNTHETIC_RES * SYNTHETIC_RES)
        .map(|i| short(-20.0 + 50.0 * (i % SYNTHETIC_RES) as f32 / (SYNTHETIC_RES - 1) as f32))
        .collect();
    let statics = rocks
        .iter()
        .map(|(c, s)| Collider {
            geom: Geom::Box(rsf_physics::Obb {
                center: v3(c[0], c[1], c[2]),
                rotation: rsf_physics::Quat::IDENTITY,
                half: v3(s[0] * 0.5, s[1] * 0.5, s[2] * 0.5),
            }),
            layer: 16,
            owner: 0,
            px: None,
        })
        .collect();
    Physics {
        world: Arc::new(PhysicsWorld::new(
            Terrain::new(SIZE, heights.clone(), &heights),
            statics,
        )),
        library: Arc::new(library),
        world_models: Arc::default(),
    }
}
