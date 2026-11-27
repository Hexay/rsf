//! `bounds-check --oracle <physx_oracle> [--n N] [--seed S] [--lines FILE] [--save FILE]`: random spheres, capsules,
//! boxes (`cb` lines), triangle meshes and convexes, tight or padded, identity or scaled (`cm` lines) at random poses
//! through `math::px_bounds` and UnityPlayer.so's `Gu::computeBounds` (0x201ec50, tools/unity-native), at inflation
//! 1 and 1.01; counts answers whose bits differ. `--save` writes `<line> | <native answer>` rows
//! (tests/data/px_bounds.txt, checked by tests/px_bounds.rs).

use rsf_physics::math::px_bounds::{self, PxShape};
use rsf_physics::{Aabb, Quat, Vec3, quat, v3};

use super::box_check::{Rng, hex};
use super::flag;
use super::oracle_lines::compare;

fn rotation(r: &mut Rng) -> Quat {
    if r.next() < 0.1 {
        return Quat::IDENTITY;
    }
    let q = quat(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0));
    let n = (q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w).sqrt().max(1e-3);
    quat(q.x / n, q.y / n, q.z / n, q.w / n)
}

fn scale(r: &mut Rng) -> Vec3 {
    match (r.next() * 3.0) as u32 {
        0 => Vec3::ONE,
        1 => {
            let s = r.range(0.2, 3.0);
            v3(s, s, s)
        }
        _ => v3(r.range(-3.0, 3.0), r.range(0.1, 3.0), r.range(-3.0, 3.0)),
    }
}

/// `cm` fields after the tag: type, tight, scale, local centre / extents, q, p, inflation, vertex count, vertices.
fn mesh_case(r: &mut Rng, q: Quat, p: Vec3, inflation: f32) -> String {
    let (kind, tight) = if r.next() < 0.5 { (5, 0) } else { (4, u8::from(r.next() < 0.6)) };
    let n = 1 + (r.next() * 40.0) as usize;
    let verts: Vec<Vec3> = (0..n).map(|_| r.vec(-4.0, 4.0)).collect();
    let local = Aabb::of_points(verts.iter().copied());
    let (c, e) = ((local.min + local.max) * 0.5, (local.max - local.min) * 0.5);
    let s = scale(r);
    let flat: Vec<f32> = verts.iter().flat_map(|v| [v.x, v.y, v.z]).collect();
    format!(
        "cm {kind} {tight} {} {} {n} {}\n",
        hex(&[s.x, s.y, s.z, c.x, c.y, c.z, e.x, e.y, e.z, q.x, q.y, q.z, q.w, p.x, p.y, p.z]),
        hex(&[inflation]),
        hex(&flat)
    )
}

fn case(r: &mut Rng) -> String {
    let q = rotation(r);
    let p = if r.next() < 0.3 { r.vec(-3.0, 3.0) } else { r.vec(-4000.0, 4000.0) };
    let inflation = if r.next() < 0.5 { 1.0 } else { px_bounds::PRUNER_INFLATION };
    if r.next() < 0.4 {
        return mesh_case(r, q, p, inflation);
    }
    let kind = [0, 2, 3][(r.next() * 3.0) as usize % 3];
    let (a, b, c) = (r.range(0.01, 3.0), r.range(0.0, 3.0), r.range(0.01, 3.0));
    format!("cb {kind} {} {}\n", hex(&[a, b, c, q.x, q.y, q.z, q.w, p.x, p.y, p.z]), hex(&[inflation]))
}

/// A line's shape and inflation, from its fields after the tag.
fn shape_of(tag: &str, w: &[&str]) -> (PxShape, f32) {
    let word = |s: &str| u32::from_str_radix(s, 16).map(f32::from_bits).unwrap_or(f32::NAN);
    if tag == "cm" {
        let v: Vec<f32> = w[2..19].iter().map(|s| word(s)).collect();
        let (s, c, e) = (v3(v[0], v[1], v[2]), v3(v[3], v[4], v[5]), v3(v[6], v[7], v[8]));
        let (q, p, inflation) = (quat(v[9], v[10], v[11], v[12]), v3(v[13], v[14], v[15]), v[16]);
        let n: usize = w[19].parse().unwrap_or(0);
        let verts: Vec<Vec3> = (0..n).map(|i| v3(word(w[20 + 3 * i]), word(w[21 + 3 * i]), word(w[22 + 3 * i]))).collect();
        let shape = if w[0] == "4" && w[1] == "1" {
            let hull = rsf_physics::mesh::TriMesh::new(verts, &[0, 0, 0]).map(std::sync::Arc::new);
            match hull {
                Some(hull) => PxShape::TightConvex { p, q, scale: s, hull },
                None => PxShape::Sphere { p, radius: f32::NAN },
            }
        } else {
            PxShape::Mesh { p, q, scale: s, local: Aabb { min: c - e, max: c + e } }
        };
        return (shape, inflation);
    }
    let v: Vec<f32> = w[1..].iter().map(|s| word(s)).collect();
    let (q, p, inflation) = (quat(v[3], v[4], v[5], v[6]), v3(v[7], v[8], v[9]), v[10]);
    let shape = match w[0] {
        "0" => PxShape::Sphere { p, radius: v[0] },
        "2" => PxShape::Capsule { p, half_axis: rsf_physics::math::physx::basis_vector0(q) * v[1], radius: v[0] },
        _ => PxShape::Box { p, q, half: v3(v[0], v[1], v[2]) },
    };
    (shape, inflation)
}

fn ours_cb(w: &[&str]) -> String {
    answer(shape_of("cb", w))
}

fn ours_cm(w: &[&str]) -> String {
    answer(shape_of("cm", w))
}

fn answer((shape, inflation): (PxShape, f32)) -> String {
    let b = shape.bounds(inflation);
    hex(&[b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z])
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let n: usize = flag(argv, "--n").and_then(|s| s.parse().ok()).unwrap_or(100_000);
    let mut rng = Rng(flag(argv, "--seed").and_then(|s| s.parse().ok()).unwrap_or(0x9e37_79b9_7f4a_7c15));
    let lines: Vec<String> = match flag(argv, "--lines") {
        Some(path) => std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?.lines().map(|l| format!("{l}\n")).collect(),
        None => (0..n).map(|_| case(&mut rng)).collect(),
    };
    let (cb, cm): (Vec<String>, Vec<String>) = lines.into_iter().partition(|l| l.starts_with("cb "));
    let mut rows = Vec::new();
    for (tag, set, ours) in [("cb", cb, ours_cb as fn(&[&str]) -> String), ("cm", cm, ours_cm)] {
        if set.is_empty() {
            continue;
        }
        let answers = compare(argv, &format!("bounds-check {tag}"), &set, 6, ours)?;
        rows.extend(set.iter().zip(&answers).map(|(l, a)| format!("{} | {}\n", l.trim_end(), a.trim())));
    }
    if let Some(path) = flag(argv, "--save") {
        std::fs::write(&path, rows.concat()).map_err(|e| format!("{path}: {e}"))?;
    }
    Ok(())
}
