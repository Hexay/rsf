//! `bench`: build a full map's world and time it; `sample`: write the oracle's probe set.

use std::time::Instant;

use rayon::prelude::*;
use rsf_physics::layers::mask;
use rsf_physics::{Geom, PhysicsWorld, QueryFilter, Vec3, v3};

use crate::{flag, load_library, load_map, required};

/// A probe: a ray (or sphere sweep when `radius > 0`) under a layer mask.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Probe {
    pub origin: Vec3,
    pub dir: Vec3,
    pub max: f32,
    pub radius: f32,
    pub mask: i32,
}

pub(crate) const PROBE_BYTES: usize = 36;

/// xorshift64*: deterministic, dependency-free.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        ((self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40) as f32) / (1u64 << 24) as f32
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
}

/// Player-like probes: eye height above the ground anywhere on the island, mostly level or
/// downward, the masks validation traces with.
pub(crate) fn probes(world: &PhysicsWorld, n: usize, seed: u64, max: f32) -> Vec<Probe> {
    let half = world.terrain().map_or(500.0, |t| t.size() * 0.45);
    let mut rng = Rng(seed.max(1));
    let masks = [
        mask::STATIC_SOLID,
        mask::MELEE_LINE_OF_SIGHT_CHECK,
        mask::SERVER_PLAYER_MOVEMENT,
        mask::WORLD | mask::TERRAIN,
    ];
    (0..n)
        .map(|i| {
            let (x, z) = (rng.range(-half, half), rng.range(-half, half));
            let y = world.terrain_height(x, z) + rng.range(0.2, 3.0);
            let (yaw, pitch) = (rng.range(0.0, std::f32::consts::TAU), rng.range(-1.2, 0.3));
            let dir = v3(
                yaw.cos() * pitch.cos(),
                pitch.sin(),
                yaw.sin() * pitch.cos(),
            );
            let radius = if i % 4 == 3 { 0.2 } else { 0.0 };
            Probe {
                origin: v3(x, y, z),
                dir,
                max,
                radius,
                mask: masks[i % masks.len()],
            }
        })
        .collect()
}

/// Sphere sweeps aimed at the static capsules (PHYSICS.md § Sphere sweeps): from 0.5–2 m off a
/// random point of one, towards another point of it, r 0.05–0.3, its layer only.
pub(crate) fn capsule_probes(world: &PhysicsWorld, n: usize, seed: u64) -> Vec<Probe> {
    let caps: Vec<_> = world
        .statics()
        .iter()
        .filter_map(|c| match c.geom {
            Geom::Capsule { a, b, radius, .. } => Some((a, b, radius, c.layer)),
            _ => None,
        })
        .collect();
    let mut rng = Rng(seed.max(1));
    (0..n)
        .map(|_| {
            let (a, b, r, layer) = caps[(rng.next() * caps.len() as f32) as usize % caps.len()];
            let on = |rng: &mut Rng| a + (b - a) * rng.next();
            let off = v3(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0)).normalize_or_zero();
            let origin = on(&mut rng) + off * (r + rng.range(0.5, 2.0));
            let target = on(&mut rng) + v3(rng.range(-r, r), rng.range(-r, r), rng.range(-r, r));
            Probe {
                origin,
                dir: (target - origin).normalize_or_zero(),
                max: 4.0,
                radius: rng.range(0.05, 0.3),
                mask: 1 << layer,
            }
        })
        .collect()
}

/// `--capsules-far`: sweeps at the static capsules from 0.5–60 m back (the scene layer's far-start
/// shift past 10 m), r 0.05–5, its layer only, as `CAPS=1 mesh-sweep-check` samples them.
pub(crate) fn capsule_far_probes(world: &PhysicsWorld, n: usize, seed: u64) -> Vec<Probe> {
    let caps: Vec<_> = world.statics().iter().filter(|c| matches!(c.geom, Geom::Capsule { .. })).collect();
    let mut rng = Rng(seed.max(1));
    (0..n)
        .map(|_| {
            let c = caps[(rng.next() * caps.len() as f32) as usize % caps.len()];
            let b = c.geom.aabb();
            let target = v3(rng.range(b.min.x, b.max.x), rng.range(b.min.y, b.max.y), rng.range(b.min.z, b.max.z));
            let dir = v3(rng.range(-1.0, 1.0), rng.range(-1.0, 0.6), rng.range(-1.0, 1.0)).normalize_or_zero();
            let back = rng.range(0.5, 60.0);
            Probe {
                origin: target - dir * back,
                dir,
                max: back + rng.range(-10.0, 40.0).max(0.5 - back),
                radius: 0.05 * 100f32.powf(rng.next()),
                mask: 1 << c.layer,
            }
        })
        .collect()
}

/// Siege-gun sweeps (rsf-server `vehicle/ballista/checks.rs`, its mask): `MoveMountAnchor`'s
/// r 0.05 drop from 0.8 m, `HasGround`'s r 0.5 from 0.6 m, a side check's r 0.05 level 0.2 m.
pub(crate) fn siege_probes(world: &PhysicsWorld, n: usize, seed: u64) -> Vec<Probe> {
    let half = world.terrain().map_or(500.0, |t| t.size() * 0.45);
    let mut rng = Rng(seed.max(1));
    (0..n)
        .map(|i| {
            let (x, z) = (rng.range(-half, half), rng.range(-half, half));
            let ground = world.terrain_height(x, z);
            let yaw = rng.range(0.0, std::f32::consts::TAU);
            let down = v3(0.0, -1.0, 0.0);
            let (lift, dir, max, radius) = match i % 3 {
                0 => (0.8, down, 2.0, 0.05),
                1 => (0.6, down, 1.0, 0.5),
                _ => (rng.range(0.05, 0.4), v3(yaw.cos(), 0.0, yaw.sin()), 0.2, 0.05),
            };
            Probe {
                origin: v3(x, ground + lift + rng.range(-0.2, 0.2), z),
                dir,
                max,
                radius,
                mask: 1_503_731_969,
            }
        })
        .collect()
}

fn cast(world: &PhysicsWorld, p: &Probe) -> bool {
    let filter = QueryFilter::mask(p.mask);
    if p.radius > 0.0 {
        world
            .spherecast(p.origin, p.dir, p.radius, p.max, &filter)
            .is_some()
    } else {
        world.raycast(p.origin, p.dir, p.max, &filter).is_some()
    }
}

pub(crate) fn run(argv: &[String]) -> Result<(), String> {
    let n: usize = flag(argv, "--rays")
        .and_then(|s| s.parse().ok())
        .unwrap_or(200_000);
    let seed: u64 = flag(argv, "--seed")
        .and_then(|s| s.parse().ok())
        .unwrap_or(12345);
    let t = Instant::now();
    let map = load_map(&required(argv, "--map")?)?;
    let t_map = t.elapsed();
    let t = Instant::now();
    let library = load_library(&required(argv, "--library")?)?;
    let t_lib = t.elapsed();
    let t = Instant::now();
    let (world, report) = PhysicsWorld::from_map(&map, &library)?;
    let t_world = t.elapsed();
    drop(map);
    let stats = world.stats();
    println!("map parse     {:>8.1} ms", t_map.as_secs_f64() * 1e3);
    println!(
        "library load  {:>8.1} ms ({} prefabs, {} meshes, build {})",
        t_lib.as_secs_f64() * 1e3,
        library.prefab_count(),
        library.meshes().len(),
        library.build
    );
    println!("world build   {:>8.1} ms", t_world.as_secs_f64() * 1e3);
    println!(
        "placements    {} ({} with colliders) -> {} static colliders ({} world-generation), {} distinct meshes",
        report.placements, report.with_colliders, stats.statics, report.generated, stats.static_meshes
    );
    println!(
        "world memory  {:>8.1} MB (estimate: colliders, BVHs, meshes, terrain)",
        stats.bytes as f64 / 1048576.0
    );
    for max in [50.0f32, 500.0] {
        let set = probes(&world, n, seed, max);
        let rays: Vec<&Probe> = set.iter().filter(|p| p.radius == 0.0).collect();
        let sweeps: Vec<&Probe> = set.iter().filter(|p| p.radius > 0.0).collect();
        for (name, list) in [("raycast", &rays), ("spherecast r0.2", &sweeps)] {
            let t = Instant::now();
            let hits = list.iter().filter(|p| cast(&world, p)).count();
            let single = list.len() as f64 / t.elapsed().as_secs_f64();
            let t = Instant::now();
            let par_hits = list.par_iter().filter(|p| cast(&world, p)).count();
            let multi = list.len() as f64 / t.elapsed().as_secs_f64();
            assert_eq!(hits, par_hits);
            println!(
                "{name:<16} max {max:>4} m  {:>7} probes  {:>5.1}% hit  {:>10.0}/s 1 thread  {:>10.0}/s {} threads",
                list.len(),
                100.0 * hits as f64 / list.len().max(1) as f64,
                single,
                multi,
                rayon::current_num_threads()
            );
        }
    }
    let t = Instant::now();
    let checks = 100_000;
    let set = probes(&world, checks, seed ^ 7, 1.0);
    let touching = set
        .iter()
        .filter(|p| world.check_sphere(p.origin, 0.5, &QueryFilter::mask(p.mask)))
        .count();
    println!(
        "check_sphere r0.5 {checks} probes  {:>5.1}% touch  {:>10.0}/s 1 thread",
        100.0 * touching as f64 / checks as f64,
        checks as f64 / t.elapsed().as_secs_f64()
    );
    Ok(())
}

/// Writes the oracle's input: `PROBE_BYTES` per probe, little-endian.
pub(crate) fn sample(argv: &[String]) -> Result<(), String> {
    let n: usize = flag(argv, "--rays")
        .and_then(|s| s.parse().ok())
        .unwrap_or(20_000);
    let out = required(argv, "--out")?;
    let map = load_map(&required(argv, "--map")?)?;
    let library = load_library(&required(argv, "--library")?)?;
    let (world, _) = PhysicsWorld::from_map(&map, &library)?;
    let mut bytes = Vec::with_capacity(n * PROBE_BYTES);
    let set = if argv.iter().any(|a| a == "--siege") {
        siege_probes(&world, n, 4243)
    } else if argv.iter().any(|a| a == "--capsules-far") {
        capsule_far_probes(&world, n, 4245)
    } else if argv.iter().any(|a| a == "--capsules") {
        capsule_probes(&world, n, 4244)
    } else {
        probes(&world, n, 4242, 100.0)
    };
    for p in set {
        for f in [
            p.origin.x, p.origin.y, p.origin.z, p.dir.x, p.dir.y, p.dir.z, p.max, p.radius,
        ] {
            bytes.extend_from_slice(&f.to_le_bytes());
        }
        bytes.extend_from_slice(&p.mask.to_le_bytes());
    }
    std::fs::write(&out, bytes).map_err(|e| format!("{out}: {e}"))?;
    println!("wrote {n} probes to {out}");
    Ok(())
}
