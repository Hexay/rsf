//! Spheres exactly one radius from a generated wall: touching counts, one ulp further does not.

use super::TriMesh;
use crate::math::{Quat, Vec3, v3};
use crate::shape::{Geom, Volume};
use std::sync::Arc;

const WALL_X: f32 = 855.75;

/// A 36 x 5 wall in the mesh's own x = 0 plane, posed at `WALL_X`.
fn wall() -> Geom {
    let corners = vec![v3(0.0, 0.0, -18.0), v3(0.0, 5.0, -18.0), v3(0.0, 5.0, 18.0), v3(0.0, 0.0, 18.0)];
    let mesh = TriMesh::new(corners, &[0, 1, 2, 0, 2, 3]).unwrap_or_else(|| panic!("mesh"));
    Geom::Mesh { mesh: Arc::new(mesh), position: v3(WALL_X, -30.25, 412.5), rotation: Quat::IDENTITY, scale: Vec3::ONE, convex: false }
}

/// How many of a grid of spheres centred at `x`, all facing the wall's inside, overlap it.
fn touching(x: f32, radius: f32) -> (usize, usize) {
    let wall = wall();
    let centers = (1..40).flat_map(|i| (1..20).map(move |j| v3(x, -30.25 + j as f32 * 0.25, 394.5 + i as f32 * 0.9)));
    centers.fold((0, 0), |(hits, all), center| (hits + usize::from(wall.overlaps(&Volume::Sphere { center, radius })), all + 1))
}

#[test]
fn a_sphere_one_radius_from_a_wall_touches_it() {
    for (x, radius) in [(855.25, 0.5), (856.25, 0.5), (855.5, 0.25), (854.25, 1.5)] {
        let (hits, all) = touching(x, radius);
        assert_eq!(hits, all, "centre x {x}, radius {radius}");
    }
}

#[test]
fn a_sphere_one_ulp_further_than_its_radius_misses() {
    assert_eq!(touching(855.25f32.next_down(), 0.5).0, 0);
    assert_eq!(touching(856.25f32.next_up(), 0.5).0, 0);
}
