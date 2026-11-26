//! `bounds-check --oracle <physx_oracle> [--n N] [--seed S] [--lines FILE] [--save FILE]`: random sphere, capsule
//! and box geometries at random poses through `math::px_bounds` and UnityPlayer.so's `Gu::computeBounds`
//! (0x201ec50, tools/unity-native `cb` lines), at inflation 1 and 1.01; counts answers whose bits differ.
//! `--save` writes `<line> | <native answer>` rows (tests/data/px_bounds.txt, checked by tests/px_bounds.rs).

use rsf_physics::math::px_bounds;
use rsf_physics::{Aabb, Quat, quat, v3};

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

fn case(r: &mut Rng) -> String {
    let kind = [0, 2, 3][(r.next() * 3.0) as usize % 3];
    let (a, b, c) = (r.range(0.01, 3.0), r.range(0.0, 3.0), r.range(0.01, 3.0));
    let q = rotation(r);
    let p = if r.next() < 0.3 { r.vec(-3.0, 3.0) } else { r.vec(-4000.0, 4000.0) };
    let inflation = if r.next() < 0.5 { 1.0 } else { px_bounds::PRUNER_INFLATION };
    format!("cb {kind} {} {}\n", hex(&[a, b, c, q.x, q.y, q.z, q.w, p.x, p.y, p.z]), hex(&[inflation]))
}

fn ours(w: &[&str]) -> String {
    let word = |s: &str| u32::from_str_radix(s, 16).map(f32::from_bits).unwrap_or(f32::NAN);
    let v: Vec<f32> = w[1..].iter().map(|s| word(s)).collect();
    let (q, p, inflation) = (quat(v[3], v[4], v[5], v[6]), v3(v[7], v[8], v[9]), v[10]);
    let b: Aabb = match w[0] {
        "0" => px_bounds::sphere(p, v[0], inflation),
        "2" => px_bounds::capsule(q, p, v[0], v[1], inflation),
        _ => px_bounds::cuboid(q, p, v3(v[0], v[1], v[2]), inflation),
    };
    hex(&[b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z])
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let n: usize = flag(argv, "--n").and_then(|s| s.parse().ok()).unwrap_or(100_000);
    let mut rng = Rng(flag(argv, "--seed").and_then(|s| s.parse().ok()).unwrap_or(0x9e37_79b9_7f4a_7c15));
    let lines: Vec<String> = match flag(argv, "--lines") {
        Some(path) => std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?.lines().map(|l| format!("{l}\n")).collect(),
        None => (0..n).map(|_| case(&mut rng)).collect(),
    };
    let answers = compare(argv, "bounds-check", &lines, 6, ours)?;
    if let Some(path) = flag(argv, "--save") {
        let rows: String = lines.iter().zip(&answers).map(|(l, a)| format!("{} | {}\n", l.trim_end(), a.trim())).collect();
        std::fs::write(&path, rows).map_err(|e| format!("{path}: {e}"))?;
    }
    Ok(())
}
