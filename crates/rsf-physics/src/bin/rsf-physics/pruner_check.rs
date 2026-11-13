//! `pruner-check --oracle <physx_oracle> --pruner <dump> [--so UnityPlayer.so] [--n N] [--seed S]`:
//! random rays and sweeps over a dumped static pruner tree through `StaticTree::walk_*` and
//! UnityPlayer.so's own `BVHPruner::raycast`/`sweep` (tools/unity-native `tr`/`ts` lines, a fake
//! pruner over the same nodes). Both run the oracle's callback, which shrinks the distance on a
//! third of the leaves; compares the leaf visit order and the final distance.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use rsf_physics::{StaticTree, Vec3, v3};

use super::box_check::{Rng, hex, unit};
use super::{flag, required};

/// The oracle's `pruner_hit`: splitmix64 of (seed, node); a third of the leaves shrink the distance.
fn hit(seed: u32, node: u32, dist: f32) -> Option<f32> {
    let mut x = ((seed as u64) << 32 | node as u64).wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    let h = x ^ (x >> 31);
    h.is_multiple_of(3).then(|| dist * (((h >> 8) % 1000) as f32 / 1000.0))
}

struct Case {
    origin: Vec3,
    dir: Vec3,
    radius: f32,
    dist: f32,
    seed: u32,
}

fn case(r: &mut Rng, k: u32) -> Case {
    let origin = v3(r.range(-600.0, 600.0), r.range(-60.0, 300.0), r.range(-600.0, 600.0));
    let dir = match k % 4 {
        0 => v3(0.0, -1.0, 0.0),
        1 => unit(v3(r.range(-1.0, 1.0), r.range(-0.1, 0.1), r.range(-1.0, 1.0))),
        _ => unit(r.vec(-1.0, 1.0)),
    };
    let radius = if k.is_multiple_of(3) { 0.0 } else { r.range(0.05, 10.0) };
    let dist = if k.is_multiple_of(17) { f32::MAX } else { r.range(1.0, 600.0) };
    Case { origin, dir, radius, dist, seed: k }
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let oracle = required(argv, "--oracle")?;
    let dump_path = required(argv, "--pruner")?;
    let so = flag(argv, "--so").unwrap_or_else(|| "/srv/agents/work/rust-builds/26139947/UnityPlayer.so".into());
    let n: u32 = flag(argv, "--n").and_then(|s| s.parse().ok()).unwrap_or(20_000);
    let mut rng = Rng(flag(argv, "--seed").and_then(|s| s.parse().ok()).unwrap_or(0x9e37_79b9_7f4a_7c15));
    let dump = std::fs::read_to_string(&dump_path).map_err(|e| format!("{dump_path}: {e}"))?;
    let (tree, _) = StaticTree::parse(&dump, &[])?;
    let cases: Vec<Case> = (0..n).map(|k| case(&mut rng, k)).collect();
    let o = |c: &Case| [c.origin.x, c.origin.y, c.origin.z];
    let bounds = |c: &Case| {
        let r = c.radius * 1.01;
        (o(c).map(|x| x - r), o(c).map(|x| x + r))
    };
    let lines: Vec<String> = cases
        .iter()
        .map(|c| {
            let d = [c.dir.x, c.dir.y, c.dir.z, c.dist];
            if c.radius == 0.0 {
                format!("tr {} {} {}\n", hex(&o(c)), hex(&d), c.seed)
            } else {
                let (lo, hi) = bounds(c);
                format!("ts {} {} {} {}\n", hex(&lo), hex(&hi), hex(&d), c.seed)
            }
        })
        .collect();
    let mut child = Command::new(&oracle).args([so.as_str(), "--tree", dump_path.as_str()]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| format!("{oracle}: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let writer = std::thread::spawn(move || lines.iter().try_for_each(|l| stdin.write_all(l.as_bytes())));
    let answers: Vec<String> = BufReader::new(child.stdout.take().ok_or("no stdout")?).lines().map_while(Result::ok).collect();
    writer.join().map_err(|_| "writer panicked")?.map_err(|e| e.to_string())?;
    if answers.len() != cases.len() {
        return Err(format!("{} cases, {} answers", cases.len(), answers.len()));
    }
    let (mut order_d, mut dist_d, mut visits, mut shown) = (0, 0, 0usize, 0);
    for (c, a) in cases.iter().zip(&answers) {
        let mut ours = Vec::new();
        let mut d = c.dist;
        let mut visit = |node: u32, _| {
            ours.push(node);
            let h = hit(c.seed, node, d);
            if let Some(x) = h.filter(|x| *x < d) {
                d = x;
            }
            h
        };
        let dir = [c.dir.x, c.dir.y, c.dir.z];
        if c.radius == 0.0 {
            tree.walk_ray(o(c), dir, c.dist, &mut visit);
        } else {
            let (lo, hi) = bounds(c);
            tree.walk_box(lo, hi, dir, c.dist, &mut visit);
        }
        let (seq, dist) = a.split_once('|').ok_or("bad answer")?;
        let theirs: Vec<u32> = seq.split_whitespace().filter_map(|s| s.parse().ok()).collect();
        visits += theirs.len();
        let their_d = u32::from_str_radix(dist.trim(), 16).map_err(|e| e.to_string())?;
        let (bad_order, bad_dist) = (ours != theirs, d.to_bits() != their_d);
        order_d += bad_order as usize;
        dist_d += bad_dist as usize;
        if (bad_order || bad_dist) && shown < 5 {
            shown += 1;
            println!("seed {} r {} dist {}: ours {:?} {:08x}\n  theirs {:?} {:08x}", c.seed, c.radius, c.dist, ours, d.to_bits(), theirs, their_d);
        }
    }
    println!("{} queries, {visits} leaf visits: order differs {order_d}, final distance differs {dist_d}", cases.len());
    Ok(())
}
