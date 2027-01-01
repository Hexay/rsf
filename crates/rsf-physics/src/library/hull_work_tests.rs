//! The hull of every convex collider in the game: the first ray at one builds it inside a frame, so its work is bounded.

use std::collections::BTreeSet;
use std::path::Path;

use super::{ColliderLibrary, PartShape};
use crate::math::{Vec3, v3};
use crate::mesh::hull::planes_of;

/// A thin board of `k` x `k` points a side, turned out of the axes, each point up to some roundings of an f32 off its side.
fn board(k: usize, turn: f32) -> Vec<Vec3> {
    let (a, b) = (turn.sin_cos(), (turn * 1.7).sin_cos());
    let at = |i: usize| {
        let (x, y) = ((i % k) as f32 / k as f32, (i / k % k) as f32 / k as f32);
        let off = (i * 7919 % 17) as f32 * 0.5 * f32::EPSILON;
        let z = if i < k * k { -off } else { 0.05 + off };
        let (x, y) = (x * a.1 - y * a.0, x * a.0 + y * a.1);
        v3(x, y * b.1 - z * b.0, y * b.0 + z * b.1)
    };
    (0..2 * k * k).map(at).collect()
}

#[test]
fn a_nearly_flat_side_does_not_multiply_the_faces() {
    for k in 3..10 {
        for turn in 1..40 {
            let cloud = board(k, turn as f32 * 0.07);
            let (planes, work) = planes_of(&cloud);
            assert!(work.most_faces <= 2 * cloud.len() && planes.len() >= 6, "{} points, turn {turn}: {} planes, {work:?}", cloud.len(), planes.len());
        }
    }
}

#[test]
#[ignore = "needs out/physics/26139947/colliders5.bin"]
fn every_convex_colliders_hull_is_bounded_work() -> std::io::Result<()> {
    let lib = ColliderLibrary::load(Path::new("../../out/physics/26139947/colliders5.bin"))?;
    let convex = lib.prefabs.values().flatten().filter_map(|p| match p.shape {
        PartShape::Mesh { mesh, convex: true } => Some(mesh),
        _ => None,
    });
    let convex: BTreeSet<u32> = convex.collect();
    let (of, mut hulls, mut wrong) = (convex.len(), 0, Vec::new());
    for mesh in convex {
        let vertices = lib.meshes[mesh as usize].vertices();
        let (planes, work) = planes_of(vertices);
        // a closed surface of triangles has 2n - 4; the rounding try and the exact one each add a point a round
        let n = vertices.len();
        if work.most_faces > 2 * n || work.rounds > 2 * n || work.edges > 2 * n * 6 * n {
            wrong.push(format!("mesh {mesh}: {n} vertices, {work:?}"));
        }
        let size = vertices.iter().fold(0.0f32, |m, v| m.max(v.x.abs()).max(v.y.abs()).max(v.z.abs()));
        let furthest = planes.iter().flat_map(|p| vertices.iter().map(|v| p.n.dot(*v) + p.d)).fold(f32::MIN, f32::max);
        if !planes.is_empty() && (planes.len() < 4 || furthest > size * 4e-6) {
            wrong.push(format!("mesh {mesh}: {} planes, a vertex {furthest} in front of one", planes.len()));
        }
        hulls += usize::from(!planes.is_empty());
    }
    assert!(hulls == of && of > 600 && wrong.is_empty(), "{hulls} hulls of {of}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    Ok(())
}
