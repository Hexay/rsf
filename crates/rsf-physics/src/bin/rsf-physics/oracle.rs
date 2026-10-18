//! `compare`: score our answers against vanilla's (tools/physics-oracle.ps1 output).

use std::collections::BTreeMap;

use rsf_physics::{PhysicsWorld, QueryFilter, Vec3, v3};

use crate::bench::{PROBE_BYTES, Probe};
use crate::{load_library, load_map, required};

struct Answer {
    hit: Option<(f32, Vec3, i32)>,
    height: f32,
    normal: Vec3,
    name: String,
}

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn read_probes(b: &[u8]) -> Vec<Probe> {
    b.as_chunks::<PROBE_BYTES>()
        .0
        .iter()
        .map(|c| {
            let f = |k: usize| f32_at(c, k * 4);
            Probe {
                origin: v3(f(0), f(1), f(2)),
                dir: v3(f(3), f(4), f(5)),
                max: f(6),
                radius: f(7),
                mask: i32::from_le_bytes([c[32], c[33], c[34], c[35]]),
            }
        })
        .collect()
}

fn read_answers(b: &[u8]) -> Result<Vec<Answer>, String> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < b.len() {
        let need = 1 + 4 + 12 + 12 + 4 + 4 + 12 + 2;
        if at + need > b.len() {
            return Err("truncated answers".into());
        }
        let f = |k: usize| f32_at(b, at + 1 + k * 4);
        let hit = (b[at] == 1).then(|| {
            (
                f(0),
                v3(f(1), f(2), f(3)),
                i32::from_le_bytes([b[at + 29], b[at + 30], b[at + 31], b[at + 32]]),
            )
        });
        let (height, normal) = (f(8), v3(f(9), f(10), f(11)));
        let len = u16::from_le_bytes([b[at + 49], b[at + 50]]) as usize;
        let name = String::from_utf8_lossy(b.get(at + 51..at + 51 + len).ok_or("truncated name")?)
            .into_owned();
        out.push(Answer {
            hit,
            height,
            normal,
            name,
        });
        at += 51 + len;
    }
    Ok(out)
}

pub(crate) fn compare(argv: &[String]) -> Result<(), String> {
    let probes =
        read_probes(&std::fs::read(required(argv, "--probes")?).map_err(|e| e.to_string())?);
    let answers =
        read_answers(&std::fs::read(required(argv, "--answers")?).map_err(|e| e.to_string())?)?;
    if probes.len() != answers.len() {
        return Err(format!(
            "{} probes but {} answers",
            probes.len(),
            answers.len()
        ));
    }
    let map = load_map(&required(argv, "--map")?)?;
    let (world, _) = PhysicsWorld::from_map(&map, &load_library(&required(argv, "--library")?)?)?;
    let (mut agree, mut both, mut close, mut exact, mut layer_ok) = (0, 0, 0, 0, 0);
    let (mut h_exact, mut n_exact, mut h_close) = (0, 0, 0);
    let mut misses: BTreeMap<String, usize> = BTreeMap::new();
    for (p, a) in probes.iter().zip(&answers) {
        let filter = QueryFilter::mask(p.mask);
        let ours = if p.radius > 0.0 {
            world.spherecast(p.origin, p.dir, p.radius, p.max, &filter)
        } else {
            world.raycast(p.origin, p.dir, p.max, &filter)
        };
        match (ours, a.hit) {
            (Some(o), Some((d, _, layer))) => {
                agree += 1;
                both += 1;
                close += usize::from((o.distance - d).abs() < 0.01);
                exact += usize::from(o.distance.to_bits() == d.to_bits());
                layer_ok += usize::from(o.layer as i32 == layer);
                if (o.distance - d).abs() >= 0.01 {
                    *misses.entry(format!("distance  {}", a.name)).or_default() += 1;
                }
            }
            (None, None) => agree += 1,
            (Some(o), None) => {
                *misses
                    .entry(format!("extra hit layer {} {:?}", o.layer, o.collider))
                    .or_default() += 1
            }
            (None, Some(_)) => *misses.entry(format!("missed    {}", a.name)).or_default() += 1,
        }
        let t = world.terrain().ok_or("no terrain")?;
        let (h, n) = (
            t.height(p.origin.x, p.origin.z),
            t.normal(p.origin.x, p.origin.z),
        );
        h_exact += usize::from(h.to_bits() == a.height.to_bits());
        h_close += usize::from((h - a.height).abs() < 1e-3);
        n_exact += usize::from(
            [n.x, n.y, n.z].map(f32::to_bits)
                == [a.normal.x, a.normal.y, a.normal.z].map(f32::to_bits),
        );
    }
    let n = probes.len().max(1) as f64;
    let pct = |k: usize, of: f64| 100.0 * k as f64 / of.max(1.0);
    println!("probes        {}", probes.len());
    println!("hit/miss      {:.2}% agree", pct(agree, n));
    println!(
        "both hit      {both}: distance within 1 cm {:.2}%, bit-exact {:.2}%, layer {:.2}%",
        pct(close, both as f64),
        pct(exact, both as f64),
        pct(layer_ok, both as f64)
    );
    println!(
        "terrain       height bit-exact {:.2}% (within 1 mm {:.2}%), normal bit-exact {:.2}%",
        pct(h_exact, n),
        pct(h_close, n),
        pct(n_exact, n)
    );
    let mut worst: Vec<_> = misses.into_iter().collect();
    worst.sort_by_key(|w| std::cmp::Reverse(w.1));
    for (what, count) in worst.iter().take(15) {
        println!("  {count:>6}  {what}");
    }
    Ok(())
}
