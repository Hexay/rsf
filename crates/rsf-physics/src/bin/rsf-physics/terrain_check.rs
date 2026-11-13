//! `terrain-sweep-check --oracle <physx_oracle> --samples <answers.samples> --terrain
//! <answers.terrain> --map <f.map> [--probes <probes.bin>] [--n N] [--seed S]`: sphere sweeps
//! against the TerrainCollider through `sweep_sphere_narrow` and UnityPlayer.so's
//! `sweepCapsule_HeightFieldGeom` (tools/unity-native `hf` lines, the live heightfield from
//! tools/truth `PxTerrain`). Both get the scene layer's inputs (shifted pose, clipped distance).
//! `--probes`: the sweeps of an oracle probe set instead of random ones.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use rsf_physics::math::unity::normalized_managed;
use rsf_physics::{Terrain, Vec3, v3};

use super::box_check::{Rng, hex, unit};
use super::oracle::read_probes;
use super::{flag, load_map, required};

struct Query {
    origin: Vec3,
    dir: Vec3,
    radius: f32,
    max: f32,
}

/// Over the map, 1–120 m up; a quarter each straight down, oblique down, near-horizontal, any.
fn random(r: &mut Rng, terrain: &Terrain) -> Query {
    let half = terrain.size() * 0.5 * 0.98;
    let (x, z) = (r.range(-half, half), r.range(-half, half));
    let origin = v3(x, terrain.mesh_height(x, z) + r.range(-1.0, 120.0), z);
    let dir = match (r.next() * 4.0) as u32 {
        0 => v3(0.0, -1.0, 0.0),
        1 => unit(v3(r.range(-1.0, 1.0), r.range(-3.0, -0.4), r.range(-1.0, 1.0))),
        2 => unit(v3(r.range(-1.0, 1.0), r.range(-0.15, 0.05), r.range(-1.0, 1.0))),
        _ => unit(r.vec(-1.0, 1.0)),
    };
    Query { origin, dir, radius: 0.05 * 100f32.powf(r.next()), max: r.range(0.5, 200.0) }
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let oracle = required(argv, "--oracle")?;
    let terrain = Terrain::from_map(&load_map(&required(argv, "--map")?)?)?;
    let field = terrain.heightfield();
    let queries: Vec<Query> = match flag(argv, "--probes") {
        Some(p) => read_probes(&std::fs::read(&p).map_err(|e| format!("{p}: {e}"))?)
            .into_iter()
            .map(|p| Query { origin: p.origin, dir: p.dir, radius: p.radius, max: p.max })
            .collect(),
        None => {
            let n: usize = flag(argv, "--n").and_then(|s| s.parse().ok()).unwrap_or(20_000);
            let mut rng = Rng(flag(argv, "--seed").and_then(|s| s.parse().ok()).unwrap_or(0x9e37_79b9_7f4a_7c15));
            (0..n).map(|_| random(&mut rng, &terrain)).collect()
        }
    };
    // `--only K --max M`: probe K alone, its length replaced (a scene's shrunk distance)
    let only: Option<usize> = flag(argv, "--only").and_then(|s| s.parse().ok());
    let max: Option<f32> = flag(argv, "--max").and_then(|s| s.parse().ok());
    // (query, dir, pose, distance): the narrowphase inputs, `new Ray`'s normalisation applied
    let cases: Vec<(usize, Vec3, Vec3, f32)> = queries
        .iter()
        .enumerate()
        .filter(|&(k, q)| q.radius > 0.0 && only.is_none_or(|o| o == k))
        .filter_map(|(k, q)| {
            let dir = normalized_managed(q.dir);
            field.sweep_sphere_inputs(q.origin, q.radius, dir, max.unwrap_or(q.max)).map(|(pose, d)| (k, dir, pose, d))
        })
        .collect();
    let args = [required(argv, "--samples")?, required(argv, "--terrain")?];
    let so = "/srv/agents/work/rust-builds/26139947/UnityPlayer.so".to_string();
    let mut child = Command::new(&oracle)
        .args([&so, &args[0], &args[1]])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{oracle}: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let lines: Vec<String> = cases
        .iter()
        .map(|&(k, d, p, dist)| {
            let q = &queries[k];
            let o = q.origin;
            format!("hf 0 0 0 3f800000 {} 403\n", hex(&[p.x, p.y, p.z, o.x, o.y, o.z, q.radius, d.x, d.y, d.z, dist]))
        })
        .collect();
    let writer = std::thread::spawn(move || lines.iter().try_for_each(|l| stdin.write_all(l.as_bytes())));
    let answers: Vec<String> = BufReader::new(child.stdout.take().ok_or("no stdout")?).lines().map_while(Result::ok).collect();
    writer.join().map_err(|_| "writer panicked")?.map_err(|e| e.to_string())?;
    let (mut hits, mut hm, mut dist_d, mut point_d, mut normal_d, mut face_d, mut shown) = (0, 0, 0, 0, 0, 0, 0);
    for (&(k, d, p, dist), a) in cases.iter().zip(&answers) {
        let q = &queries[k];
        let w: Vec<&str> = a.split_whitespace().collect();
        let ours = field.sweep_sphere_narrow(p, q.origin, q.radius, d, dist);
        let theirs = (w[0] == "1").then(|| w[1..8].iter().map(|s| u32::from_str_radix(s, 16).unwrap_or(0)).collect::<Vec<u32>>());
        let bad = match (&ours, &theirs) {
            (None, None) => None,
            (Some(h), Some(v)) => {
                hits += 1;
                let (pt, nm) = (h.point, h.normal);
                let mine = [h.distance.to_bits(), pt.x.to_bits(), pt.y.to_bits(), pt.z.to_bits(), nm.x.to_bits(), nm.y.to_bits(), nm.z.to_bits()];
                let overlap = h.distance == 0.0;
                dist_d += usize::from(mine[0] != v[0]);
                point_d += usize::from(!overlap && mine[1..4] != v[1..4]);
                normal_d += usize::from(mine[4..7] != v[4..7]);
                face_d += usize::from(w[8] != h.triangle.to_string());
                (mine[0] != v[0] || (!overlap && mine[1..4] != v[1..4]) || mine[4..7] != v[4..7]).then_some("bits")
            }
            _ => {
                hm += 1;
                Some("hit/miss")
            }
        };
        if let Some(why) = bad.or(only.map(|_| "same")).filter(|_| shown < 8) {
            shown += 1;
            println!("query {k} {why}: o {:?} d {d:?} r {} pose {p:?} dist {dist}\n  ours {ours:?}\n  unity {a}", q.origin, q.radius);
        }
    }
    println!(
        "{} queries ({} past the clip), {hits} shared hits, {hm} hit/miss, distance {dist_d}, point {point_d}, normal {normal_d}, face {face_d} differ",
        queries.len(),
        answers.len()
    );
    Ok(())
}
