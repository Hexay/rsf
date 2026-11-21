use std::sync::Arc;

use crate::math::{Quat, Vec3, v3};
use crate::mesh::TriMesh;
use crate::narrow::gjk::Obb;
use crate::shape::Geom;

fn near(a: Vec3, b: Vec3) -> bool {
    (a - b).length() < 1e-5
}

#[test]
fn a_point_inside_or_on_comes_back_unchanged() {
    let sphere = Geom::Sphere { center: v3(1.0, 0.0, 0.0), radius: 0.5 };
    let p = v3(1.2, 0.1, 0.0);
    assert_eq!(sphere.closest_point(p), p);
    let obb = Geom::Box(Obb { center: Vec3::ZERO, rotation: Quat::IDENTITY, half: v3(1.0, 1.0, 1.0) });
    assert_eq!(obb.closest_point(v3(1.0, 0.5, -0.5)), v3(1.0, 0.5, -0.5));
}

#[test]
fn primitives_clamp_to_their_surface() {
    let sphere = Geom::Sphere { center: Vec3::ZERO, radius: 2.0 };
    assert!(near(sphere.closest_point(v3(0.0, 4.0, 0.0)), v3(0.0, 2.0, 0.0)));
    let turned = Quat { x: 0.0, y: 0.70710677, z: 0.0, w: 0.70710677 };
    let obb = Geom::Box(Obb { center: v3(0.0, 0.0, 5.0), rotation: turned, half: v3(1.0, 0.5, 0.25) });
    assert!(near(obb.closest_point(v3(3.0, 2.0, 5.0)), v3(0.25, 0.5, 5.0)));
    let capsule = Geom::Capsule { a: v3(0.0, 0.0, 0.0), b: v3(0.0, 2.0, 0.0), radius: 0.5, physx: None };
    assert!(near(capsule.closest_point(v3(3.0, 6.0, 0.0)), v3(0.3, 2.4, 0.0)));
}

#[test]
fn a_convex_mesh_takes_its_hull() -> Result<(), &'static str> {
    let corners: Vec<Vec3> = (0..8).map(|i| v3([-1.0, 1.0][i & 1], [-1.0, 1.0][(i >> 1) & 1], [-1.0, 1.0][i >> 2])).collect();
    let mesh = Arc::new(TriMesh::new(corners, &[0, 1, 2, 1, 3, 2, 4, 6, 5, 5, 6, 7]).ok_or("mesh")?);
    let hull = Geom::Mesh { mesh, position: v3(10.0, 0.0, 0.0), rotation: Quat::IDENTITY, scale: v3(1.0, 0.5, 1.0), convex: true };
    assert!(near(hull.closest_point(v3(10.0, 3.0, 0.0)), v3(10.0, 0.5, 0.0)));
    assert_eq!(hull.closest_point(v3(10.2, 0.1, 0.0)), v3(10.2, 0.1, 0.0));
    Ok(())
}
