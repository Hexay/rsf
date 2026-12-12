//! `pose-check --oracle <physx_oracle> [--n N] [--seed S] [--lines FILE]`: random collider and body transform
//! chains through `rigid::shape_pose::box_local_pose` and UnityPlayer.so's 0xd65520 (tools/unity-native `rp`
//! lines); counts answers whose position or rotation bits differ.

use rsf_physics::library::Trs;
use rsf_physics::{Quat, Vec3, quat, v3};

use super::box_check::{Rng, hex};
use super::flag;
use super::oracle_lines::compare;

/// Unit within float rounding a third of the time, a few ulps off (an unnormalized stored product) or identity
/// otherwise.
fn rotation(r: &mut Rng) -> Quat {
    if r.next() < 0.15 {
        return Quat::IDENTITY;
    }
    let q = quat(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0));
    let n = (q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w).sqrt().max(1e-3);
    let q = quat(q.x / n, q.y / n, q.z / n, q.w / n);
    if r.next() < 0.5 { q } else { quat(f32::from_bits(q.x.to_bits() ^ 1), q.y, q.z, f32::from_bits(q.w.to_bits() ^ 2)) }
}

fn level(r: &mut Rng, root: bool) -> String {
    let p = if r.next() < 0.2 { Vec3::ZERO } else if root { r.vec(-1500.0, 1500.0) } else { r.vec(-3.0, 3.0) };
    let q = rotation(r);
    let s = match r.next() {
        x if x < 0.6 => v3(1.0, 1.0, 1.0),
        x if x < 0.9 => r.vec(0.5, 2.0),
        _ => v3(if r.next() < 0.5 { -1.0 } else { 1.0 }, r.range(0.5, 2.0), if r.next() < 0.5 { -1.3 } else { 0.8 }),
    };
    hex(&[p.x, p.y, p.z, q.x, q.y, q.z, q.w, s.x, s.y, s.z])
}

fn chain(r: &mut Rng, max: usize) -> String {
    let n = 1 + (r.next() * max as f32) as usize % max;
    let levels: Vec<String> = (0..n).map(|k| level(r, k == 0)).collect();
    format!("{n} {}", levels.join(" "))
}

fn case(r: &mut Rng) -> String {
    let c = if r.next() < 0.3 { Vec3::ZERO } else { r.vec(-1.0, 1.0) };
    format!("rp {} {} {}\n", hex(&[c.x, c.y, c.z]), chain(r, 7), chain(r, 3))
}

fn parse_chain(w: &mut impl Iterator<Item = f32>, n: usize) -> Vec<Trs> {
    let mut next = || w.next().unwrap_or(f32::NAN);
    (0..n)
        .map(|_| {
            let position = v3(next(), next(), next());
            let rotation = quat(next(), next(), next(), next());
            Trs { position, rotation, scale: v3(next(), next(), next()) }
        })
        .collect()
}

fn ours(fields: &[&str]) -> String {
    let word = |s: &str| u32::from_str_radix(s, 16).map(f32::from_bits).unwrap_or(f32::NAN);
    let nc: usize = fields.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    let nb: usize = fields.get(4 + 10 * nc).and_then(|s| s.parse().ok()).unwrap_or(0);
    let c = v3(word(fields[0]), word(fields[1]), word(fields[2]));
    let collider = parse_chain(&mut fields[4..4 + 10 * nc].iter().map(|s| word(s)), nc);
    let body = parse_chain(&mut fields[5 + 10 * nc..].iter().map(|s| word(s)), nb);
    let (p, q) = rsf_physics::rigid::shape_pose::box_local_pose(&collider, c, &body);
    hex(&[p.x, p.y, p.z, q.x, q.y, q.z, q.w])
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let n: usize = flag(argv, "--n").and_then(|s| s.parse().ok()).unwrap_or(100_000);
    let mut rng = Rng(flag(argv, "--seed").and_then(|s| s.parse().ok()).unwrap_or(0x9e37_79b9_7f4a_7c15));
    let lines: Vec<String> = match flag(argv, "--lines") {
        Some(path) => std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?.lines().map(|l| format!("{l}\n")).collect(),
        None => (0..n).map(|_| case(&mut rng)).collect(),
    };
    compare(argv, "pose-check", &lines, 7, ours).map(|_| ())
}
