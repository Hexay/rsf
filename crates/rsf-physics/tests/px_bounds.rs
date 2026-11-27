//! `math::px_bounds` against UnityPlayer.so 26139947's own `Gu::computeBounds` (0x201ec50): rows saved by
//! `rsf-physics bounds-check --save` (`cb <kind> <a b c q p> <inflation> | <min max>`, f32 hex).
#![allow(clippy::unwrap_used)]

use rsf_physics::math::px_bounds::PxShape;
use rsf_physics::{quat, v3};

#[test]
fn compute_bounds_matches_native() {
    let text = include_str!("data/px_bounds.txt");
    let word = |s: &str| f32::from_bits(u32::from_str_radix(s, 16).unwrap());
    let (mut rows, mut bad) = (0, Vec::new());
    for line in text.lines() {
        let (case, answer) = line.split_once(" | ").unwrap();
        let w: Vec<&str> = case.split(' ').collect();
        let v: Vec<f32> = w[2..].iter().map(|s| word(s)).collect();
        let (q, p, inflation) = (quat(v[3], v[4], v[5], v[6]), v3(v[7], v[8], v[9]), v[10]);
        let shape = match w[1] {
            "0" => PxShape::Sphere { p, radius: v[0] },
            "2" => PxShape::Capsule { p, half_axis: rsf_physics::math::physx::basis_vector0(q) * v[1], radius: v[0] },
            _ => PxShape::Box { p, q, half: v3(v[0], v[1], v[2]) },
        };
        let b = shape.bounds(inflation);
        let ours: Vec<String> = [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z].iter().map(|x| format!("{:08x}", x.to_bits())).collect();
        rows += 1;
        if ours.join(" ") != answer {
            bad.push(line);
        }
    }
    assert!(rows > 1000, "{rows} rows");
    assert!(bad.is_empty(), "{} of {rows} differ, first: {}", bad.len(), bad[0]);
}
