use super::*;
use crate::mesh::TriMesh;
use crate::mesh::hull::planes_of;
use crate::shape::Geom;
use std::sync::Arc;

const DOWN: Vec3 = v3(0.0, -1.0, 0.0);

fn cube() -> Vec<Vec3> {
    (0..8).map(|i| v3(if i & 1 == 0 { -1.0 } else { 1.0 }, if i & 2 == 0 { -1.0 } else { 1.0 }, if i & 4 == 0 { -1.0 } else { 1.0 })).collect()
}

/// A 2 m cube, twice as wide along x, 5 m up; with its cooked hull or without.
fn block(cooked: bool) -> Result<Geom, &'static str> {
    let mesh = TriMesh::new(cube(), &[0, 1, 2, 1, 3, 2, 4, 6, 5, 5, 6, 7]).ok_or("mesh")?;
    if cooked {
        mesh.set_hull(planes_of(&cube()).0, Some(Cooked { vertices: cube(), extents: Vec3::ONE, tables: None }));
    }
    Ok(Geom::Mesh { mesh: Arc::new(mesh), position: v3(0.0, 5.0, 0.0), rotation: Quat::IDENTITY, scale: v3(2.0, 1.0, 1.0), convex: true })
}

/// PhysX stops a box up to its sweep margin early, here 1.25 mm.
fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 2e-3
}

#[test]
fn each_shape_stops_where_its_lowest_part_meets_the_top() {
    let hull = Cooked { vertices: cube(), extents: Vec3::ONE, tables: None };
    let hull = PlacedHull::new(&hull, v3(0.0, 5.0, 0.0), Quat::IDENTITY, v3(2.0, 1.0, 1.0));
    let from = v3(1.7, 10.0, 0.2);
    let up = v3(0.0, 0.5, 0.0);
    let boxed = Moved::Box { center: from, rotation: Quat::IDENTITY, half: v3(0.5, 0.25, 0.5) };
    for (m, reach) in [(Moved::sphere(from, 0.5), 0.5), (Moved::capsule(from - up, from + up, 0.5), 1.0), (boxed, 0.25)] {
        let hit = hull.sweep(&m, DOWN, 20.0);
        assert!(hit.is_some_and(|(t, p, n)| close(t, 4.0 - reach) && close(p.y, 6.0) && close(n.y, 1.0)), "{m:?}: {hit:?}");
        assert!(hull.sweep(&m, DOWN, 3.9 - reach).is_none() && hull.sweep(&m, -DOWN, 20.0).is_none(), "{m:?}");
        assert!(!hull.overlaps(&m), "{m:?}");
    }
    assert!(hull.overlaps(&Moved::sphere(v3(2.3, 5.0, 0.0), 0.5)) && !hull.overlaps(&Moved::sphere(v3(2.7, 5.0, 0.0), 0.5)));
    assert!(hull.closest_point(v3(4.0, 5.5, 0.0)).is_some_and(|p| close(p.x, 2.0) && close(p.y, 5.5)));
    assert_eq!(hull.closest_point(v3(1.0, 5.0, 0.0)), None, "inside");
}

#[test]
fn a_shape_already_in_the_hull_counts_for_a_capsule_alone() -> Result<(), &'static str> {
    use crate::shape::capsule_sweep::CapsuleSweep;
    for geom in [block(true)?, block(false)?] {
        let (a, b) = (v3(0.0, 5.0, 0.0), v3(0.0, 5.5, 0.0));
        assert!(geom.sweep_sphere(0.5, a, DOWN, 20.0).is_none());
        assert!(geom.sweep_box(&Obb { center: a, rotation: Quat::IDENTITY, half: Vec3::ONE }, DOWN, 20.0).is_none());
        assert!(geom.meets_capsule_sweep(&CapsuleSweep { a, b, radius: 0.5, dir: DOWN, max: 20.0 }));
    }
    Ok(())
}

#[test]
fn overlaps_points_and_trigger_pairs_answer_alike_with_and_without_a_cooked_hull() -> Result<(), &'static str> {
    for geom in [block(true)?, block(false)?] {
        for (x, meets) in [(2.3, true), (2.7, false)] {
            let c = v3(x, 5.0, 0.0);
            let (a, b) = (c + v3(0.0, 0.5, 0.0), c - v3(0.0, 0.5, 0.0));
            let o = Obb { center: c, rotation: Quat::IDENTITY, half: v3(0.5, 0.5, 0.5) };
            assert_eq!(geom.overlaps(&Volume::Sphere { center: c, radius: 0.5 }), meets);
            assert_eq!(geom.overlaps(&Volume::Capsule { a, b, radius: 0.5 }), meets);
            assert_eq!(geom.overlaps(&Volume::Box(o)), meets);
            for other in [Geom::Sphere { center: c, radius: 0.5 }, Geom::Capsule { a, b, radius: 0.5, physx: None }, Geom::Box(o)] {
                assert!(geom.touches(&other) == meets && other.touches(&geom) == meets, "{other:?}");
            }
        }
        assert!(close(geom.closest_point(v3(4.0, 5.5, 0.0)).x, 2.0));
        assert_eq!(geom.closest_point(v3(1.0, 5.0, 0.0)), v3(1.0, 5.0, 0.0));
    }
    Ok(())
}

#[test]
fn a_far_start_answers_as_a_near_one() {
    let hull = Cooked { vertices: cube(), extents: Vec3::ONE, tables: None };
    let hull = PlacedHull::new(&hull, v3(0.0, 5.0, 0.0), Quat::IDENTITY, Vec3::ONE);
    let hit = hull.sweep(&Moved::sphere(v3(0.2, 506.0, 0.1), 0.5), DOWN, 1000.0);
    assert!(hit.is_some_and(|(t, p, _)| close(t, 499.5) && close(p.y, 6.0)), "{hit:?}");
}
