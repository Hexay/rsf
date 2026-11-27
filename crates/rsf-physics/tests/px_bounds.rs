//! `math::px_bounds` against UnityPlayer.so 26139947's own `Gu::computeBounds` (0x201ec50): rows saved by
//! `rsf-physics bounds-check --save` (f32 hex): `cb <kind> <a b c q p> <inflation> | <min max>` for primitives,
//! `cm <type> <tight> <scale centre extents q p> <inflation> <n> <vertices> | <min max>` for meshes.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use rsf_physics::math::px_bounds::PxShape;
use rsf_physics::mesh::TriMesh;
use rsf_physics::{Aabb, quat, v3};

fn word(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap())
}

fn shape(w: &[&str]) -> (PxShape, f32) {
    if w[0] == "cm" {
        let v: Vec<f32> = w[3..20].iter().map(|s| word(s)).collect();
        let (s, c, e) = (v3(v[0], v[1], v[2]), v3(v[3], v[4], v[5]), v3(v[6], v[7], v[8]));
        let (q, p) = (quat(v[9], v[10], v[11], v[12]), v3(v[13], v[14], v[15]));
        let n: usize = w[20].parse().unwrap();
        let verts = (0..n).map(|i| v3(word(w[21 + 3 * i]), word(w[22 + 3 * i]), word(w[23 + 3 * i]))).collect();
        let shape = if w[1] == "4" && w[2] == "1" {
            PxShape::TightConvex { p, q, scale: s, hull: Arc::new(TriMesh::new(verts, &[0, 0, 0]).unwrap()) }
        } else {
            PxShape::Mesh { p, q, scale: s, local: Aabb { min: c - e, max: c + e } }
        };
        return (shape, v[16]);
    }
    let v: Vec<f32> = w[2..].iter().map(|s| word(s)).collect();
    let (q, p) = (quat(v[3], v[4], v[5], v[6]), v3(v[7], v[8], v[9]));
    let shape = match w[1] {
        "0" => PxShape::Sphere { p, radius: v[0] },
        "2" => PxShape::Capsule { p, half_axis: rsf_physics::math::physx::basis_vector0(q) * v[1], radius: v[0] },
        _ => PxShape::Box { p, q, half: v3(v[0], v[1], v[2]) },
    };
    (shape, v[10])
}

#[test]
fn compute_bounds_matches_native() {
    let text = include_str!("data/px_bounds.txt");
    let (mut rows, mut meshes, mut bad) = (0, 0, Vec::new());
    for line in text.lines() {
        let (case, answer) = line.split_once(" | ").unwrap();
        let w: Vec<&str> = case.split(' ').collect();
        let (s, inflation) = shape(&w);
        let b = s.bounds(inflation);
        let ours: Vec<String> = [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z].iter().map(|x| format!("{:08x}", x.to_bits())).collect();
        rows += 1;
        meshes += usize::from(w[0] == "cm");
        if ours.join(" ") != answer {
            bad.push(line);
        }
    }
    assert!(rows > 1000 && meshes > 300, "{rows} rows, {meshes} meshes");
    assert!(bad.is_empty(), "{} of {rows} differ, first: {}", bad.len(), bad[0]);
}
