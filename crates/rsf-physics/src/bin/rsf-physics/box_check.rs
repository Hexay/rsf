//! `box-sweep-check --oracle <physx_oracle> [--n N] [--seed S]`: random sphere sweeps against boxes
//! through `sweep_sphere_box` and UnityPlayer.so's `sweepCapsule_BoxGeom` (tools/unity-native, `bx`
//! lines); counts hit/miss, distance, point and normal bit differences.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use rsf_physics::{Quat, Vec3, quat, v3};

use super::{flag, required};

/// xorshift64*: the cases need only be reproducible.
pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn next(&mut self) -> f32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        ((self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40) as f32) / (1u64 << 24) as f32
    }
    pub(crate) fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
    pub(crate) fn vec(&mut self, lo: f32, hi: f32) -> Vec3 {
        v3(self.range(lo, hi), self.range(lo, hi), self.range(lo, hi))
    }
}

fn unit_quat(r: &mut Rng) -> Quat {
    let q = quat(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0));
    rsf_physics::math::physx::quat_normalized_seq(q)
}

pub(crate) fn unit(v: Vec3) -> Vec3 {
    let m = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
    v3(v.x / m, v.y / m, v.z / m)
}

/// One case: box half extents, pose, sphere origin, radius, direction, length. A quarter of the
/// boxes are axis-aligned and a quarter of the sweeps straight down (the heli's ground casts).
fn case(r: &mut Rng) -> (Vec3, Quat, Vec3, Vec3, f32, Vec3, f32) {
    let half = r.vec(0.05, 4.0);
    let q = if r.next() < 0.25 { Quat::IDENTITY } else { unit_quat(r) };
    let p = r.vec(-500.0, 500.0);
    let radius = r.range(0.01, 5.0);
    let dist = r.range(0.5, 60.0);
    let target = p + r.vec(-3.0, 3.0);
    let dir = if r.next() < 0.25 { v3(0.0, -1.0, 0.0) } else { unit(r.vec(-1.0, 1.0)) };
    let origin = target - dir * r.range(0.0, dist * 1.2);
    (half, q, p, origin, radius, dir, dist)
}

pub(crate) fn hex(v: &[f32]) -> String {
    v.iter().map(|f| format!("{:08x}", f.to_bits())).collect::<Vec<_>>().join(" ")
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let oracle = required(argv, "--oracle")?;
    let n: usize = flag(argv, "--n").and_then(|s| s.parse().ok()).unwrap_or(20_000);
    let mut rng = Rng(flag(argv, "--seed").and_then(|s| s.parse().ok()).unwrap_or(0x9e37_79b9_7f4a_7c15));
    let mut child = Command::new(&oracle).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| format!("{oracle}: {e}"))?;
    let cases: Vec<_> = (0..n).map(|_| case(&mut rng)).collect();
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let lines: Vec<String> = cases
        .iter()
        .map(|&(h, q, p, o, rad, d, dist)| format!("bx {} {} 3\n", hex(&[h.x, h.y, h.z, q.x, q.y, q.z, q.w, p.x, p.y, p.z, o.x, o.y, o.z, rad]), hex(&[d.x, d.y, d.z, dist])))
        .collect();
    let writer = std::thread::spawn(move || lines.iter().try_for_each(|l| stdin.write_all(l.as_bytes())));
    let answers: Vec<String> = BufReader::new(child.stdout.take().ok_or("no stdout")?).lines().map_while(Result::ok).collect();
    writer.join().map_err(|_| "writer panicked")?.map_err(|e| e.to_string())?;
    let (mut hits, mut hm, mut dist_d, mut point_d, mut normal_d, mut shown) = (0, 0, 0, 0, 0, 0);
    for (k, (&(h, q, p, o, rad, d, len), a)) in cases.iter().zip(&answers).enumerate() {
        let w: Vec<&str> = a.split_whitespace().collect();
        let ours = rsf_physics::sweep_sphere_box(o, rad, d, len, p, q, h);
        let theirs = (w[0] == "1").then(|| w[1..8].iter().map(|s| u32::from_str_radix(s, 16).unwrap_or(0)).collect::<Vec<u32>>());
        // vanilla's distance-0 answers are initial overlaps, which ours reports as no hit
        let theirs = theirs.filter(|t| f32::from_bits(t[0]) > 0.0);
        let bad = match (&ours, &theirs) {
            (None, None) => None,
            (Some((t, pt, nm)), Some(v)) => {
                hits += 1;
                let mine = [t.to_bits(), pt.x.to_bits(), pt.y.to_bits(), pt.z.to_bits(), nm.x.to_bits(), nm.y.to_bits(), nm.z.to_bits()];
                dist_d += usize::from(mine[0] != v[0]);
                point_d += usize::from(mine[1..4] != v[1..4]);
                normal_d += usize::from(mine[4..7] != v[4..7]);
                (mine != v[..]).then_some("bits")
            }
            _ => {
                hm += 1;
                Some("hit/miss")
            }
        };
        if let Some(why) = bad.filter(|_| shown < 8) {
            shown += 1;
            println!("case {k} {why}: ours {ours:?} oracle {a}");
        }
    }
    println!("{} cases, {hits} shared hits, {hm} hit/miss, distance {dist_d}, point {point_d}, normal {normal_d} differ", answers.len());
    Ok(())
}
