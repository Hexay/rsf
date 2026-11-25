//! `mass-check --oracle <physx_oracle> [--n N] [--seed S] [--lines FILE]`: random bodies of sphere/capsule/box/convex
//! shapes through `rigid::mass::set_mass_and_update_inertia` and UnityPlayer.so's setMassAndUpdateInertia
//! (tools/unity-native `ma` lines); counts answers whose mass, tensor or frame bits differ. `--lines` replays
//! recorded bodies instead (research/vehicles/car-sim.md § Push 6).

use rsf_physics::{Quat, quat};

use super::box_check::{Rng, hex, unit};
use super::flag;
use super::oracle_lines::compare;

fn rotation(r: &mut Rng) -> Quat {
    if r.next() < 0.3 {
        return Quat::IDENTITY;
    }
    let a = unit(r.vec(-1.0, 1.0));
    let (s, c) = (r.range(-1.0, 1.0), r.range(-1.0, 1.0));
    let n = (s * s + c * c).sqrt().max(1e-3);
    quat(a.x * s / n, a.y * s / n, a.z * s / n, c / n)
}

/// A symmetric positive-definite tensor about the mesh's centre of mass, `R · diag · Rᵀ` in f64 rounded once, sized
/// to `mass`.
fn tensor(r: &mut Rng, mass: f32) -> [f32; 9] {
    let q = rotation(r);
    let (x, y, z, w) = (q.x as f64, q.y as f64, q.z as f64, q.w as f64);
    let m = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w)],
        [2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w)],
        [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let mut k = || (mass * r.range(0.1, 0.5)) as f64;
    let d = [k(), k(), k()];
    let mut out = [0.0f32; 9];
    for c in 0..3 {
        for row in 0..3 {
            out[3 * c + row] = (0..3).map(|k| m[k][row] * d[k] * m[k][c]).sum::<f64>() as f32;
        }
    }
    out
}

fn shape(r: &mut Rng) -> String {
    let kind = [0, 2, 3, 3, 3, 4][(r.next() * 6.0) as usize % 6];
    let flags = [1, 3, 3, 3, 2, 4, 6][(r.next() * 7.0) as usize % 7];
    let (q, p) = (rotation(r), if r.next() < 0.2 { rsf_physics::Vec3::ZERO } else { r.vec(-3.0, 3.0) });
    let mut size = |lo: f32, hi: f32| r.range(lo, hi);
    let params = match kind {
        0 => hex(&[size(0.02, 1.5)]),
        2 => hex(&[size(0.02, 0.5), size(0.0, 1.5)]),
        3 => hex(&[size(0.01, 1.5), size(0.01, 1.5), size(0.01, 1.5)]),
        _ => {
            let s = if r.next() < 0.4 {
                [1.0; 3]
            } else if r.next() < 0.5 {
                let ulp = |r: &mut Rng| f32::from_bits((1.0f32.to_bits() as i64 + (r.next() * 5.0) as i64 - 2) as u32);
                [ulp(r), ulp(r), ulp(r)]
            } else {
                [r.range(0.5, 2.0), r.range(0.5, 2.0), r.range(0.5, 2.0)]
            };
            let sq = rotation(r);
            let m = r.range(0.01, 3.0);
            let mut w = vec![s[0], s[1], s[2], sq.x, sq.y, sq.z, sq.w, m];
            w.extend(tensor(r, m));
            // the tensor counts as taken about the actor origin, so a far centre makes it negative once centred
            w.extend([r.range(-0.1, 0.1), r.range(-0.1, 0.1), r.range(-0.1, 0.1)]);
            hex(&w)
        }
    };
    format!("{kind} {flags} {} {params}", hex(&[q.x, q.y, q.z, q.w, p.x, p.y, p.z]))
}

/// One to three simulation rods (boxes with two zero half extents) on one line through the origin, in a body-wide
/// rotation; the computed centre of mass stays on it. Its zero, or rounding-negative, principal moment sends both
/// sides into the AABB fallback.
fn flat(r: &mut Rng) -> Vec<String> {
    let (axis, q) = ((r.next() * 3.0) as usize % 3, rotation(r));
    let n = 1 + (r.next() * 3.0) as usize % 3;
    (0..n)
        .map(|_| {
            let mut h = [0.0; 3];
            h[axis] = r.range(0.01, 1.5);
            let mut p = [0.0; 3];
            if r.next() < 0.5 {
                p[axis] = r.range(-1.0, 1.0);
            }
            let p = rsf_physics::math::physx::rotate(q, rsf_physics::v3(p[0], p[1], p[2]));
            format!("3 1 {} {}", hex(&[q.x, q.y, q.z, q.w, p.x, p.y, p.z]), hex(&h))
        })
        .collect()
}

/// A car-sized body: mass 1–3000, 0–40 shapes (past the 16-shape inline array), an explicit ±1 m centre of mass
/// nine times in ten; one in four is `flat` (computed centre). Every line carries a random getWorldBounds answer and
/// global pose.
fn case(r: &mut Rng) -> String {
    let mass = 10f32.powf(r.range(0.0, 3.5));
    let mut com = u8::from(r.next() < 0.9);
    let c = r.vec(-1.0, 1.0);
    let shapes: Vec<String> = if r.next() < 0.25 {
        com = 0;
        flat(r)
    } else {
        (0..(r.next() * 41.0) as usize % 41).map(|_| shape(r)).collect()
    };
    let (lo, d, q, p) = (r.vec(-500.0, 500.0), r.vec(0.0, 8.0), rotation(r), r.vec(-500.0, 500.0));
    let actor = hex(&[lo.x, lo.y, lo.z, lo.x + d.x, lo.y + d.y, lo.z + d.z, q.x, q.y, q.z, q.w, p.x, p.y, p.z]);
    format!("ma {} {com} {} {} {} {actor}\n", hex(&[mass]), hex(&[c.x, c.y, c.z]), shapes.len(), shapes.join(" "))
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let n: usize = flag(argv, "--n").and_then(|s| s.parse().ok()).unwrap_or(100_000);
    let mut rng = Rng(flag(argv, "--seed").and_then(|s| s.parse().ok()).unwrap_or(0x2545_f491_4f6c_dd1d));
    let lines: Vec<String> = match flag(argv, "--lines") {
        Some(path) => std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?.lines().map(|l| format!("{l}\n")).collect(),
        None => (0..n).map(|_| case(&mut rng)).collect(),
    };
    if let Some(path) = flag(argv, "--dump") {
        std::fs::write(&path, lines.concat()).map_err(|e| format!("{path}: {e}"))?;
    }
    compare(argv, "mass-check", &lines, 13, ours).map(|_| ())
}

/// One `ma` line (fields after the tag) through `set_mass_and_update_inertia`, as the oracle answers it: ok, mass,
/// tensor, frame, the getWorldBounds inflation if the fallback asked (f32 hex).
fn ours(fields: &[&str]) -> String {
    use rsf_physics::rigid::{bounds::Geom, closest::Pose, closest::Shape, mass::ConvexMass};
    use rsf_physics::{Vec3, v3};
    let it = std::cell::RefCell::new(fields.iter());
    let next = || it.borrow_mut().next().copied().unwrap_or("0");
    let f = || f32::from_bits(u32::from_str_radix(next(), 16).unwrap_or(0));
    let int = || next().parse::<u32>().unwrap_or(0);
    let mass = f();
    let has_com = int() == 1;
    let com = v3(f(), f(), f());
    let n = int();
    let mut shapes = Vec::new();
    for _ in 0..n {
        let (kind, flags) = (int(), int() as u8);
        let local = Pose { q: quat(f(), f(), f(), f()), p: v3(f(), f(), f()) };
        let geom = match kind {
            0 => Geom::Sphere { radius: f() },
            2 => Geom::Capsule { radius: f(), half_height: f() },
            3 => Geom::Box { half: v3(f(), f(), f()) },
            _ => {
                let (scale, scale_rot) = (v3(f(), f(), f()), quat(f(), f(), f(), f()));
                let mass = ConvexMass { mass: f(), inertia: [v3(f(), f(), f()), v3(f(), f(), f()), v3(f(), f(), f())], com: v3(f(), f(), f()) };
                Geom::Convex { center: Vec3::ZERO, extents: Vec3::ZERO, vertices: Vec::new(), tight: false, scale, scale_rot, mass }
            }
        };
        shapes.push(Shape { flags, local, geom });
    }
    let bounds = (v3(f(), f(), f()), v3(f(), f(), f()));
    let actor = rsf_physics::rigid::mass_aabb::Actor { bounds, q: quat(f(), f(), f(), f()), p: v3(f(), f(), f()) };
    let inflation = std::cell::Cell::new(0.0f32);
    let world = || {
        inflation.set(1.01);
        Ok(actor)
    };
    match rsf_physics::rigid::mass::set_mass_and_update_inertia(&shapes, mass, has_com.then_some(com), world) {
        Ok((m, d, q, p)) => format!("1 {}", hex(&[m, d.x, d.y, d.z, q.x, q.y, q.z, q.w, p.x, p.y, p.z, inflation.get()])),
        Err(e) => format!("0 {e}"),
    }
}
