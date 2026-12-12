//! `closest-check --oracle <physx_oracle> [--n N] [--seed S]`: random bodies of sphere/capsule/box/convex shapes
//! through `rigid::closest::closest_point_on_bounds` and UnityPlayer.so's dispatch slot 0x28 (tools/unity-native,
//! `cp` lines); counts answers whose point or squared-distance bits differ. `--bounds`: the same bodies through
//! `rigid::bounds::actor_world_bounds` and NpRigidDynamic::getWorldBounds (`wb` lines).

use rsf_physics::{Quat, Vec3, quat};

use super::box_check::{Rng, hex, unit};
use super::oracle_lines::compare;
use super::flag;

fn rotation(r: &mut Rng) -> Quat {
    if r.next() < 0.3 {
        return Quat::IDENTITY;
    }
    let a = unit(r.vec(-1.0, 1.0));
    let (s, c) = (r.range(-1.0, 1.0), r.range(-1.0, 1.0));
    let n = (s * s + c * c).sqrt().max(1e-3);
    quat(a.x * s / n, a.y * s / n, a.z * s / n, c / n)
}

/// How a case draws sizes: `scale` multiplies every length, `sub` is the chance an input is replaced by a subnormal.
#[derive(Clone, Copy)]
struct Mix {
    scale: f32,
    sub: f32,
}

fn tiny(r: &mut Rng, mix: Mix, x: f32) -> f32 {
    if r.next() < mix.sub { f32::from_bits((r.next() * 8_388_607.0) as u32) } else { x }
}

fn pose_hex(r: &mut Rng, mix: Mix, q: Quat, p: Vec3) -> String {
    let w = [q.x, q.y, q.z, q.w, p.x, p.y, p.z].map(|x| tiny(r, mix, x));
    hex(&w)
}

fn shape(r: &mut Rng, mix: Mix) -> String {
    let q = rotation(r);
    let p = if r.next() < 0.3 { Vec3::ZERO } else { r.vec(-2.0, 2.0) * mix.scale };
    let local = pose_hex(r, mix, q, p);
    let kind = (r.next() * 5.0) as usize % 5;
    let mut size = |lo: f32, hi: f32| {
        let x = r.range(lo, hi) * mix.scale;
        tiny(r, mix, x)
    };
    let params = match kind {
        0 => hex(&[size(0.01, 1.5)]),
        1 => hex(&[size(0.01, 0.5), size(0.0, 2.0)]),
        2 => hex(&[size(0.01, 2.0), size(0.01, 2.0), size(0.01, 2.0)]),
        _ => {
            let n = 4 + (r.next() * 24.0) as usize % 24;
            let verts: Vec<f32> = (0..n * 3).map(|_| if r.next() < 0.05 { 0.0 } else { r.range(-1.5, 1.5) * mix.scale }).collect();
            let tight = u8::from(r.next() < 0.5);
            // kind 4: a PxMeshScale, an ulp off 1 (the car fuel tank's) or 0.5–2, its rotation identity a third of the time
            let mesh_scale = if kind == 4 {
                let s = if r.next() < 0.5 {
                    let ulp = |r: &mut Rng| f32::from_bits((1.0f32.to_bits() as i64 + (r.next() * 5.0) as i64 - 2) as u32);
                    [ulp(r), ulp(r), ulp(r)]
                } else {
                    [r.range(0.5, 2.0), r.range(0.5, 2.0), r.range(0.5, 2.0)]
                };
                let q = if r.next() < 0.33 { Quat::IDENTITY } else { rotation(r) };
                format!(" {}", hex(&[s[0], s[1], s[2], q.x, q.y, q.z, q.w]))
            } else {
                String::new()
            };
            let bounds = [r.vec(-0.5, 0.5), r.vec(0.1, 1.5)].map(|v| v * mix.scale);
            format!("{tight}{mesh_scale} {} {n} {}", hex(&[bounds[0].x, bounds[0].y, bounds[0].z, bounds[1].x, bounds[1].y, bounds[1].z]), hex(&verts))
        }
    };
    format!("{} {local} {params}", [0, 2, 3, 4, 5][kind])
}

/// An actor at ±500 m with 0–11 shapes (past the handler's 8-shape batch), queried near it (a fifth on its origin);
/// one case in 20 is a body at the world origin with sizes near f32's smallest normal, half the inputs subnormal.
fn case(r: &mut Rng) -> String {
    let origin = r.next() < 0.05;
    let mix = if origin { Mix { scale: 1e-37, sub: 0.5 } } else { Mix { scale: 1.0, sub: 0.01 } };
    let (q, p) = if origin { (Quat::IDENTITY, Vec3::ZERO) } else { (rotation(r), r.vec(-500.0, 500.0)) };
    // tiny bodies are queried from metres away: a tiny squared distance underflows to 0 and answers the query point
    let at = if r.next() < 0.2 { p } else { p + r.vec(-6.0, 6.0) };
    let n = (r.next() * 12.0) as usize % 12;
    let shapes: Vec<String> = (0..n).map(|_| shape(r, mix)).collect();
    let cmass = r.vec(-1.0, 1.0) * mix.scale;
    format!("cp {} {} {} {n} {}\n", hex(&[at.x, at.y, at.z]), pose_hex(r, mix, q, p), hex(&[cmass.x, cmass.y, cmass.z]), shapes.join(" "))
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let n: usize = flag(argv, "--n").and_then(|s| s.parse().ok()).unwrap_or(100_000);
    let mut rng = Rng(flag(argv, "--seed").and_then(|s| s.parse().ok()).unwrap_or(0x2545_f491_4f6c_dd1d));
    // --lines <file>: `cp` lines to compare instead of random cases (a recorded body: research/vehicles/car-sim.md)
    let lines: Vec<String> = match flag(argv, "--lines") {
        Some(path) => std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?.lines().map(|l| format!("{l}\n")).collect(),
        None => (0..n).map(|_| case(&mut rng)).collect(),
    };
    if let Some(path) = flag(argv, "--dump") {
        std::fs::write(&path, lines.concat()).map_err(|e| format!("{path}: {e}"))?;
    }
    // --bounds: the same bodies as `wb` lines, NpRigidDynamic::getWorldBounds(1.01) against `bounds::actor_world_bounds`
    if argv.iter().any(|a| a == "--bounds") {
        let lines: Vec<String> = lines.iter().map(|l| format!("wb{}", l.strip_prefix("cp").unwrap_or(l))).collect();
        let answers = compare(argv, "bounds-check", &lines, 6, rsf_physics::rigid::closest::oracle_wb_line)?;
        let none = answers.iter().filter(|a| a.starts_with("7fc0dead")).count();
        println!("bounds-check: {none} without bounds");
        return Ok(());
    }
    let answers = compare(argv, "closest-check", &lines, 4, rsf_physics::rigid::closest::oracle_cp_line)?;
    let count = |p: fn(&str) -> bool| answers.iter().filter(|a| p(a)).count();
    let (none, inside) = (count(|a| a.starts_with("7fc0dead")), count(|a| a.ends_with(" 00000000")));
    println!("closest-check: {none} without an answer, {inside} inside a box, {} outside", answers.len() - none - inside);
    Ok(())
}
