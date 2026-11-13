//! `compare`: score our answers against vanilla's (tools/physics-oracle.sh output), overall and
//! per bucket (ray / sweep radius × vanilla's hit on the terrain or not); `--dump` writes one TSV
//! row per shared hit.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use rsf_physics::layers::layer;
use rsf_physics::{PhysicsWorld, QueryFilter};

use crate::oracle::{read_answers, read_probes};
use crate::{flag, load_library, load_map, required};

#[derive(Default)]
struct Tally {
    probes: usize,
    agree: usize,
    both: usize,
    close: usize,
    exact: usize,
    ulp4: usize,
}

fn ulps(a: f32, b: f32) -> u32 {
    (a.to_bits() as i32).wrapping_sub(b.to_bits() as i32).unsigned_abs()
}

pub(crate) fn compare(argv: &[String]) -> Result<(), String> {
    let read = |name: &str| -> Result<Vec<u8>, String> {
        let path = required(argv, name)?;
        std::fs::read(&path).map_err(|e| format!("{path}: {e}"))
    };
    let probes = read_probes(&read("--probes")?);
    let answers = read_answers(&read("--answers")?)?;
    if probes.len() != answers.len() {
        return Err(format!("{} probes but {} answers", probes.len(), answers.len()));
    }
    let map = load_map(&required(argv, "--map")?)?;
    let (mut world, _) = PhysicsWorld::from_map(&map, &load_library(&required(argv, "--library")?)?)?;
    crate::load_tree(argv, &mut world)?;
    let terrain = world.terrain().ok_or("no terrain")?;
    let (mut all, mut layer_ok) = (Tally::default(), 0);
    let (mut h_exact, mut n_exact, mut h_close) = (0, 0, 0);
    let mut buckets: BTreeMap<String, Tally> = BTreeMap::new();
    let mut misses: BTreeMap<String, usize> = BTreeMap::new();
    let mut dump = String::new();
    for (i, (p, a)) in probes.iter().zip(&answers).enumerate() {
        let filter = QueryFilter::mask(p.mask);
        // PhysicsOracle casts `new Ray(origin, dir)`: normalised once there, once more in the query
        let dir = rsf_physics::math::unity::normalized_managed(p.dir);
        let ours = if p.radius > 0.0 {
            world.spherecast(p.origin, dir, p.radius, p.max, &filter)
        } else {
            world.raycast(p.origin, dir, p.max, &filter)
        };
        let kind = if p.radius > 0.0 { format!("sweep r{}", p.radius) } else { "ray".into() };
        let on = match (a.hit, &ours) {
            (Some((_, _, l)), _) => if l == layer::TERRAIN as i32 { "terrain" } else { "other" },
            (None, Some(o)) => if o.layer == layer::TERRAIN { "terrain" } else { "other" },
            (None, None) => "none",
        };
        let bucket = buckets.entry(format!("{kind:<12} {on}")).or_default();
        for t in [&mut all, &mut *bucket] {
            t.probes += 1;
        }
        match (ours, a.hit) {
            (Some(o), Some((d, point, l))) => {
                let u = ulps(o.distance, d);
                for t in [&mut all, &mut *bucket] {
                    t.agree += 1;
                    t.both += 1;
                    t.close += usize::from((o.distance - d).abs() < 0.01);
                    t.exact += usize::from(u == 0);
                    t.ulp4 += usize::from(u <= 4);
                }
                layer_ok += usize::from(o.layer as i32 == l);
                if (o.distance - d).abs() >= 0.01 {
                    *misses.entry(format!("distance  {}", a.name)).or_default() += 1;
                }
                let _ = writeln!(
                    dump,
                    "{i}\t{}\t{}\t{}\t{u}\t{l}\t{}\t{:?}\t{:?}",
                    p.radius, o.distance, d, a.name, o.point, point
                );
            }
            (None, None) => {
                all.agree += 1;
                bucket.agree += 1;
            }
            (Some(o), None) => {
                *misses.entry(format!("extra hit layer {} {:?}", o.layer, o.collider)).or_default() += 1
            }
            (None, Some(_)) => *misses.entry(format!("missed    {}", a.name)).or_default() += 1,
        }
        let (h, n) = (terrain.height(p.origin.x, p.origin.z), terrain.normal(p.origin.x, p.origin.z));
        h_exact += usize::from(h.to_bits() == a.height.to_bits());
        h_close += usize::from((h - a.height).abs() < 1e-3);
        n_exact += usize::from([n.x, n.y, n.z].map(f32::to_bits) == [a.normal.x, a.normal.y, a.normal.z].map(f32::to_bits));
    }
    if let Some(path) = flag(argv, "--dump") {
        std::fs::write(&path, dump).map_err(|e| format!("{path}: {e}"))?;
    }
    let pct = |k: usize, of: usize| 100.0 * k as f64 / of.max(1) as f64;
    let n = probes.len();
    println!("probes        {n}");
    println!("hit/miss      {:.2}% agree", pct(all.agree, n));
    println!(
        "both hit      {}: distance within 1 cm {:.2}%, bit-exact {:.2}%, ≤4 ulp {:.2}%, layer {:.2}%",
        all.both,
        pct(all.close, all.both),
        pct(all.exact, all.both),
        pct(all.ulp4, all.both),
        pct(layer_ok, all.both)
    );
    println!(
        "terrain       height bit-exact {:.2}% (within 1 mm {:.2}%), normal bit-exact {:.2}%",
        pct(h_exact, n),
        pct(h_close, n),
        pct(n_exact, n)
    );
    println!("bucket                  probes  agree%   both  exact%  ≤4ulp%  1cm%");
    for (name, t) in &buckets {
        println!(
            "  {name:<20} {:>7} {:>7.2} {:>6} {:>7.2} {:>7.2} {:>6.2}",
            t.probes,
            pct(t.agree, t.probes),
            t.both,
            pct(t.exact, t.both),
            pct(t.ulp4, t.both),
            pct(t.close, t.both)
        );
    }
    let mut worst: Vec<_> = misses.into_iter().collect();
    worst.sort_by_key(|w| std::cmp::Reverse(w.1));
    for (what, count) in worst.iter().take(15) {
        println!("  {count:>6}  {what}");
    }
    Ok(())
}
