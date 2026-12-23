//! `terrain-ray-check --oracle <physx_oracle> --map <f.map> --field <stem> [--rays FILE] [--n N] [--seed S]`: rays
//! against the TerrainCollider through `raycast_physx` and UnityPlayer.so's `raycast_heightField` (tools/unity-native
//! `hr` lines). The oracle's field is written from the map to `<stem>.samples` / `<stem>.terrain`.
//! `--rays`: lines "ox oy oz dx dy dz length" (decimal) instead of random ones; every answer is printed.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use rsf_physics::math::unity::normalized_managed;
use rsf_physics::{Terrain, Vec3, v3};

use super::box_check::{Rng, hex, unit};
use super::{flag, load_map, required};

type Ray = (Vec3, Vec3, f32);

/// A third each: a wheel's (steep, 1.3 m, from up to 1.2 m above ground), an eye's or a drop's, any.
fn random(r: &mut Rng, terrain: &Terrain) -> Ray {
    let half = terrain.size() * 0.5 * 0.98;
    let (x, z) = (r.range(-half, half), r.range(-half, half));
    let ground = terrain.mesh_height(x, z);
    let kind = r.next() * 3.0;
    let (up, dir, len) = if kind < 1.0 {
        (r.range(0.0, 1.2), v3(r.range(-0.4, 0.4), -1.0, r.range(-0.4, 0.4)), 1.3)
    } else if kind < 2.0 {
        (r.range(0.1, 200.0), v3(r.range(-1.0, 1.0), r.range(-3.0, 0.0), r.range(-1.0, 1.0)), 300.0)
    } else {
        (r.range(-5.0, 900.0), r.vec(-1.0, 1.0), 2000.0)
    };
    (v3(x, ground + up, z), normalized_managed(unit(dir)), len)
}

fn read_rays(path: &str) -> Result<Vec<Ray>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    text.lines()
        .map(|l| {
            let f: Vec<f32> = l.split_whitespace().map_while(|w| w.parse().ok()).collect();
            match f[..] {
                [ox, oy, oz, dx, dy, dz, len] => Ok((v3(ox, oy, oz), v3(dx, dy, dz), len)),
                _ => Err(format!("bad ray {l:?}")),
            }
        })
        .collect()
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let oracle = required(argv, "--oracle")?;
    let terrain = Terrain::from_map(&load_map(&required(argv, "--map")?)?)?;
    let field = terrain.heightfield();
    let stem = required(argv, "--field")?;
    let files = [format!("{stem}.samples"), format!("{stem}.terrain")];
    let (samples, words) = field.native_files();
    std::fs::write(&files[0], samples).map_err(|e| format!("{}: {e}", files[0]))?;
    std::fs::write(&files[1], words).map_err(|e| format!("{}: {e}", files[1]))?;

    let given = flag(argv, "--rays");
    let rays: Vec<Ray> = match &given {
        Some(p) => read_rays(p)?,
        None => {
            let n: usize = flag(argv, "--n").and_then(|s| s.parse().ok()).unwrap_or(100_000);
            let mut rng = Rng(flag(argv, "--seed").and_then(|s| s.parse().ok()).unwrap_or(0x9e37_79b9_7f4a_7c15));
            (0..n).map(|_| random(&mut rng, &terrain)).collect()
        }
    };
    let p = field.origin();
    let lines: Vec<String> = rays
        .iter()
        .map(|&(o, d, len)| format!("hr {} 403\n", hex(&[p.x, p.y, p.z, o.x, o.y, o.z, d.x, d.y, d.z, len])))
        .collect();
    let so = "/srv/agents/work/rust-builds/26139947/UnityPlayer.so";
    let mut child = Command::new(&oracle)
        .args([so, &files[0], &files[1]])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{oracle}: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let writer = std::thread::spawn(move || lines.iter().try_for_each(|l| stdin.write_all(l.as_bytes())));
    let answers: Vec<String> = BufReader::new(child.stdout.take().ok_or("no stdout")?).lines().map_while(Result::ok).collect();
    writer.join().map_err(|_| "writer panicked")?.map_err(|e| e.to_string())?;

    let (mut hits, mut bad) = (0, 0);
    for (&(o, d, len), theirs) in rays.iter().zip(&answers) {
        let ours = match field.raycast_physx(o, d, len) {
            Some(h) => format!("1 {} {}", hex(&[h.distance, h.point.x, h.point.y, h.point.z, h.normal.x, h.normal.y, h.normal.z]), h.triangle),
            None => "0".to_string(),
        };
        hits += usize::from(ours != "0");
        let same = ours == *theirs || (ours == "0" && theirs.starts_with("0 "));
        bad += usize::from(!same);
        if given.is_some() || (!same && bad <= 5) {
            println!("ray {o:?} {d:?} {len}\n  ours   {ours}\n  native {theirs}");
        }
    }
    println!("terrain-ray-check: {} rays, {hits} hits, {bad} differ", answers.len());
    if answers.len() != rays.len() || bad > 0 { Err(format!("{bad} differ, {} of {} answered", answers.len(), rays.len())) } else { Ok(()) }
}
