use std::sync::Arc;

use super::*;
use crate::layers::{bit, layer};
use crate::math::{Quat, v3};
use crate::mesh::TriMesh;
use crate::narrow::gjk::Obb;
use crate::shape::Volume;

const DOWN: Vec3 = v3(0.0, -1.0, 0.0);

fn flat_terrain() -> Terrain {
    let data = vec![16383i16; 65 * 65];
    Terrain::new(256, data.clone(), &data).unwrap_or_else(|| panic!("terrain"))
}

fn ground_y() -> f32 {
    POSITION_Y + 16383.0 * crate::terrain::SHORT_2_FLOAT * crate::terrain::SIZE_Y
}

use crate::terrain::POSITION_Y;

fn world() -> PhysicsWorld {
    let quad = Arc::new(
        TriMesh::new(
            vec![
                v3(-1.0, 0.0, -1.0),
                v3(-1.0, 0.0, 1.0),
                v3(1.0, 0.0, -1.0),
                v3(1.0, 0.0, 1.0),
            ],
            &[0, 1, 2, 2, 1, 3],
        )
        .unwrap_or_else(|| panic!("mesh")),
    );
    let statics = vec![
        Collider {
            geom: Geom::Box(Obb {
                center: v3(10.0, 2.0, 0.0),
                rotation: Quat::IDENTITY,
                half: Vec3::ONE,
            }),
            layer: layer::WORLD,
            owner: 0,
            px: None,
        },
        Collider {
            geom: Geom::Sphere {
                center: v3(-10.0, 2.0, 0.0),
                radius: 1.0,
            },
            layer: layer::DEFAULT,
            owner: 0,
            px: None,
        },
        Collider {
            geom: Geom::Mesh {
                mesh: quad,
                position: v3(0.0, 5.0, 20.0),
                rotation: Quat::IDENTITY,
                scale: v3(3.0, 1.0, 3.0),
                convex: false,
            },
            layer: layer::CONSTRUCTION,
            owner: 0,
            px: None,
        },
    ];
    PhysicsWorld::new(Some(flat_terrain()), statics)
}

#[test]
fn a_down_ray_hits_the_nearest_of_mesh_and_terrain() {
    let w = world();
    let all = QueryFilter::default();
    let hit = w
        .raycast(v3(0.5, 50.0, 20.5), DOWN, 1000.0, &all)
        .unwrap_or_else(|| panic!("no hit"));
    assert_eq!(hit.collider, ColliderRef::Static(2));
    assert!(
        (hit.distance - 45.0).abs() < 1e-4 && hit.triangle.is_some(),
        "{hit:?}"
    );
    let terrain_only = QueryFilter::mask(bit(layer::TERRAIN));
    let hit = w
        .raycast(v3(0.5, 50.0, 20.5), DOWN, 1000.0, &terrain_only)
        .unwrap_or_else(|| panic!("no hit"));
    assert_eq!(hit.collider, ColliderRef::Terrain);
    assert!((hit.point.y - ground_y()).abs() < 1e-3, "{hit:?}");
}

#[test]
fn masks_and_max_distance_filter_hits() {
    let w = world();
    let origin = v3(0.0, 2.0, 0.0);
    let x = v3(1.0, 0.0, 0.0);
    assert!(
        w.raycast(origin, x, 100.0, &QueryFilter::mask(bit(layer::WORLD)))
            .is_some()
    );
    assert!(
        w.raycast(origin, x, 100.0, &QueryFilter::mask(bit(layer::DEFAULT)))
            .is_none()
    );
    assert!(w.raycast(origin, x, 8.5, &QueryFilter::default()).is_none());
    let mut all = Vec::new();
    w.raycast_all(
        v3(-20.0, 2.0, 0.0),
        x,
        100.0,
        &QueryFilter::default(),
        &mut all,
    );
    assert_eq!(all.len(), 2, "{all:?}");
}

#[test]
fn spherecast_and_overlaps() {
    let w = world();
    let hit = w.spherecast(
        v3(0.0, 2.0, 0.0),
        v3(1.0, 0.0, 0.0),
        0.5,
        100.0,
        &QueryFilter::default(),
    );
    let hit = hit.unwrap_or_else(|| panic!("no hit"));
    assert!(
        (hit.distance - 8.5).abs() < 1e-3 && (hit.point.x - 9.0).abs() < 1e-3,
        "{hit:?}"
    );
    assert!(w.check_sphere(v3(10.0, 3.4, 0.0), 0.5, &QueryFilter::default()));
    assert!(!w.check_sphere(v3(10.0, 3.6, 0.0), 0.5, &QueryFilter::default()));
    assert!(w.check_sphere(v3(0.0, ground_y() + 0.3, 0.0), 0.5, &QueryFilter::default()));
    assert!(!w.check_sphere(
        v3(0.0, ground_y() + 0.3, 0.0),
        0.5,
        &QueryFilter::mask(bit(layer::WORLD))
    ));
    assert!(w.check_box(
        v3(0.0, 5.2, 20.0),
        v3(0.5, 0.5, 0.5),
        Quat::IDENTITY,
        &QueryFilter::mask(bit(layer::CONSTRUCTION))
    ));
    let mut found = Vec::new();
    w.overlap(
        &Volume::Capsule {
            a: v3(-12.0, 2.0, 0.0),
            b: v3(12.0, 2.0, 0.0),
            radius: 0.2,
        },
        &QueryFilter::default(),
        &mut found,
    );
    found.sort_by_key(|r| format!("{r:?}"));
    assert_eq!(found, vec![ColliderRef::Static(0), ColliderRef::Static(1)]);
}

#[test]
fn dynamic_colliders_move_and_vanish_and_respect_ignore() {
    let w = world();
    let capsule = |x: f32| Geom::Capsule {
        a: v3(x, ground_y() + 0.5, 50.0),
        b: v3(x, ground_y() + 1.3, 50.0),
        radius: 0.5,
        physx: None,
    };
    let h = w.add_dynamic(Collider {
        geom: capsule(0.0),
        layer: layer::PLAYER_SERVER,
        owner: 7,
        px: None,
    });
    let players = QueryFilter::mask(bit(layer::PLAYER_SERVER));
    let ray = |w: &PhysicsWorld, f: &QueryFilter| {
        w.raycast(
            v3(-100.0, ground_y() + 1.0, 50.0),
            v3(1.0, 0.0, 0.0),
            1000.0,
            f,
        )
    };
    let hit = ray(&w, &players).unwrap_or_else(|| panic!("no hit"));
    assert_eq!((hit.collider, hit.owner), (ColliderRef::Dynamic(h), 7));
    assert!((hit.distance - 99.5).abs() < 1e-3);
    assert!(ray(&w, &players.ignoring(7)).is_none());
    assert!(w.set_dynamic_geom(h, capsule(40.0), None));
    assert!((ray(&w, &players).map_or(0.0, |h| h.distance) - 139.5).abs() < 1e-3);
    assert!(w.remove_dynamic(h).is_some());
    assert!(ray(&w, &players).is_none());
    assert!(
        !w.set_dynamic_geom(h, capsule(0.0), None),
        "a stale handle stays stale"
    );
    let h2 = w.add_dynamic(Collider {
        geom: capsule(0.0),
        layer: layer::PLAYER_SERVER,
        owner: 8,
        px: None,
    });
    assert_ne!(h, h2);
    assert_eq!(w.describe(ColliderRef::Dynamic(h)), None);
}

/// tools/fuzz `panic-world-dynamic-rs-179`: a collider at 1e30 stretches the extent to the edge
/// of i32 cell space, where the ray walk's cell steps overflowed.
#[test]
fn dynamic_rays_survive_a_collider_at_the_edge_of_cell_space() {
    let w = world();
    let players = QueryFilter::mask(bit(layer::PLAYER_SERVER));
    for x in [1e30, -1e30] {
        w.add_dynamic(Collider {
            geom: Geom::Sphere { center: v3(x, 0.0, x), radius: 1.0 },
            layer: layer::PLAYER_SERVER,
            owner: 9,
            px: None,
        });
    }
    for (o, d) in [(v3(1e30, 0.0, 1e30), v3(1.0, 0.0, 0.0)), (v3(-1e30, 0.0, -1e30), v3(-1.0, 0.0, 0.0))] {
        let _ = w.spherecast(o, d, 1.0, 100.0, &players);
    }
}

#[test]
fn an_exact_tie_between_one_entitys_parts_goes_to_the_earlier_then_once_moved_the_later() {
    let w = world();
    let sphere = |y: f32| Geom::Sphere { center: v3(500.0, y, 500.0), radius: 0.5 };
    let parts: Vec<_> = (0..2).map(|_| w.add_dynamic(Collider { geom: sphere(100.0), layer: 0, owner: 7, px: None })).collect();
    let cast = || w.spherecast(v3(500.0, 110.0, 500.0), DOWN, 0.05, 20.0, &QueryFilter::default()).map(|h| h.collider);
    assert_eq!(cast(), Some(ColliderRef::Dynamic(parts[0])));
    for &h in &parts {
        w.set_dynamic_geom(h, sphere(101.0), None);
    }
    assert_eq!(cast(), Some(ColliderRef::Dynamic(parts[1])));
}

#[test]
fn the_world_is_send_and_sync_for_parallel_queries() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<PhysicsWorld>();
    let w = world();
    std::thread::scope(|s| {
        for i in 0..4 {
            let w = &w;
            s.spawn(move || {
                let origin = v3(0.5 + i as f32 * 0.01, 50.0, 20.5);
                assert!(
                    w.raycast(origin, DOWN, 1000.0, &QueryFilter::default())
                        .is_some()
                );
            });
        }
    });
}

#[test]
fn box_casts_hit_box_sphere_mesh_and_terrain_but_not_start_overlaps() {
    let w = world();
    let all = QueryFilter::default();
    let cast = |c: Vec3, q: Quat| w.box_cast(c, Vec3::ONE * 0.5, DOWN, q, 200.0, &all).map(|h| (h.collider, h.distance));
    let near = |h: Option<(ColliderRef, f32)>, r: ColliderRef, t: f32| h.is_some_and(|(c, d)| c == r && (d - t).abs() < 1e-3);
    assert!(near(cast(v3(10.0, 20.0, 0.0), Quat::IDENTITY), ColliderRef::Static(0), 16.5));
    assert!(near(cast(v3(-10.0, 20.0, 0.0), Quat::IDENTITY), ColliderRef::Static(1), 16.5));
    assert!(near(cast(v3(2.9, 20.0, 20.0), Quat::IDENTITY), ColliderRef::Static(2), 14.5));
    let tilt = crate::math::unity::euler(0.0, 0.0, 45.0);
    assert!(near(cast(v3(0.0, 20.0, 20.0), tilt), ColliderRef::Static(2), 15.0 - 0.5 * 2f32.sqrt()));
    let ground = ground_y();
    assert!(near(cast(v3(0.0, ground + 30.0, 0.0), Quat::IDENTITY), ColliderRef::Terrain, 29.5));
    // Starts inside the mesh plane: the mesh is dropped, the terrain below still hits.
    let inside = cast(v3(0.0, 5.2, 20.0), Quat::IDENTITY);
    assert!(inside.is_some_and(|(c, _)| c == ColliderRef::Terrain), "{inside:?}");
    let up = w.box_cast(v3(0.0, 4.0, 20.0), Vec3::ONE * 0.5, v3(0.0, 1.0, 0.0), Quat::IDENTITY, 50.0, &all);
    assert!(up.is_none(), "back face: {up:?}");
}
