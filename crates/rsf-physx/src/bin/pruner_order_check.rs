//! `pruner-order-check [--n N] [--steps S] [--seed X]`: random adds, moves, removals and
//! simulation steps through PhysX 4.1.2's own `Sq::AABBPruner(incremental)` (cpp/pruner_oracle.cpp)
//! and rsf-physics `pruner_aabb`; after each query compares the full overlap order, and checks
//! that every sphere overlap reports a subsequence of it (the order is one total order); then
//! `--casts` random raycasts / sphere sweeps (`AabbPruner::cast`) with a distance-shrinking callback:
//! visit order and final distance equal.

use std::ffi::c_void;

use rsf_physics::pruner_aabb::{AabbPruner, Box3, sphere_sweep_box};
// Links the crate's static shim and PhysX core, which hold the oracle's symbols.
use rsf_physx as _;

unsafe extern "C" {
    fn rsfpx_pruner_new(rate: u32) -> *mut c_void;
    fn rsfpx_pruner_free(p: *mut c_void);
    fn rsfpx_pruner_add(p: *mut c_void, b: *const f32, payload: u64) -> u32;
    fn rsfpx_pruner_mark(p: *mut c_void, h: u32, b: *const f32);
    fn rsfpx_pruner_remove(p: *mut c_void, h: u32);
    fn rsfpx_pruner_after_sync(p: *mut c_void);
    fn rsfpx_pruner_bucket_len(p: *mut c_void) -> u32;
    fn rsfpx_pruner_state(p: *mut c_void, out: *mut i32);
    fn rsfpx_pruner_overlap(p: *mut c_void, c: *const f32, r: f32, out: *mut u64, cap: u32) -> u32;
    fn rsfpx_pruner_cast(p: *mut c_void, io: *mut f32, radius: f32, seed: u64, out: *mut u64, cap: u32) -> u32;
}

/// The oracle's `Shrink` callback: splitmix64 of (seed, payload); a third shrink the distance.
fn shrink(seed: u64, id: u64, dist: &mut f32) {
    let mut x = (seed << 32 | (id & 0xffff_ffff)).wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    if x.is_multiple_of(3) {
        *dist *= ((x >> 8) % 1000) as f32 / 1000.0;
    }
}

/// One random raycast or sphere sweep through both pruners: visit order and final distance equal.
fn cast_check(px: *mut c_void, ours: &AabbPruner, r: &mut Rng, c: [f32; 3], seed: u64, buf: &mut [u64]) -> Result<usize, String> {
    let origin = c.map(|v| v + (r.unit() - 0.5) * 60.0);
    let unit = |v: [f32; 3]| {
        let m = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        v.map(|x| x / m)
    };
    // Mostly aimed through the cluster, where the objects are dense.
    let dir = match r.below(8) {
        0 => [0.0, -1.0, 0.0],
        1 => [1.0, 0.0, 0.0],
        2 => unit([r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5]),
        _ => unit(std::array::from_fn(|k| c[k] + (r.unit() - 0.5) * 6.0 - origin[k])),
    };
    let dist = if r.below(10) == 0 { f32::MAX } else { 1.0 + r.unit() * 150.0 };
    let radius = if r.below(2) == 0 { 0.0 } else { 0.05 + r.unit() * 4.0 };
    let mut io = [origin[0], origin[1], origin[2], dir[0], dir[1], dir[2], dist, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let n = unsafe { rsfpx_pruner_cast(px, io.as_mut_ptr(), radius, seed, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    let mut mine = Vec::new();
    let mut d = dist;
    let (from, extents) = if radius > 0.0 {
        let (c, e) = sphere_sweep_box(origin, radius);
        let theirs = [io[7], io[8], io[9], io[10], io[11], io[12]];
        if c.iter().chain(&e).zip(&theirs).any(|(a, b)| a.to_bits() != b.to_bits()) {
            return Err(format!("sweep box r {radius}: ours {c:?} {e:?}, ShapeData {theirs:?}"));
        }
        (c, Some(e))
    } else {
        (origin, None)
    };
    ours.cast(from, dir, &mut d, extents, |p, md| {
        mine.push(p);
        shrink(seed, p, md);
    });
    if mine != buf[..n] || d.to_bits() != io[6].to_bits() {
        let first = mine.iter().zip(&buf[..n]).position(|(a, b)| a != b).unwrap_or(mine.len().min(n));
        return Err(format!(
            "cast r {radius} dist {dist} differs: ours {} hits d {d}, physx {n} hits d {}; first at {first}\nours  {:?}\nphysx {:?}",
            mine.len(), io[6], &mine[first.saturating_sub(2)..(first + 5).min(mine.len())], &buf[first.saturating_sub(2)..(first + 5).min(n)]
        ));
    }
    Ok(n)
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// A box near `c` (clustered when `c` repeats: equal centres and ties are common in a server).
fn boxed(r: &mut Rng, c: [f32; 3]) -> Box3 {
    let h = [0.1 + r.unit() * 2.0, 0.1 + r.unit() * 2.0, 0.1 + r.unit() * 2.0];
    let c = c.map(|v| v + (r.unit() - 0.5) * 4.0);
    Box3 { min: std::array::from_fn(|k| c[k] - h[k]), max: std::array::from_fn(|k| c[k] + h[k]) }
}

static TRACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn trace(a: std::fmt::Arguments) {
    if TRACE.load(std::sync::atomic::Ordering::Relaxed) {
        eprintln!("{a}");
    }
}

fn flat(b: &Box3) -> [f32; 6] {
    [b.min[0], b.min[1], b.min[2], b.max[0], b.max[1], b.max[2]]
}

fn arg(args: &[String], name: &str, default: u64) -> u64 {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (n0, steps, seed) = (arg(&args, "--n", 2000) as usize, arg(&args, "--steps", 3000), arg(&args, "--seed", 1));
    let (every, nclusters, max_ops) = (arg(&args, "--every", 7), arg(&args, "--clusters", 40) as usize, arg(&args, "--ops", 30) as usize);
    if args.iter().any(|a| a == "--trace") {
        TRACE.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let mut r = Rng(seed);
    let px = unsafe { rsfpx_pruner_new(100) };
    let mut ours = AabbPruner::new(100);
    let clusters: Vec<[f32; 3]> = (0..nclusters).map(|_| [r.unit() * 2000.0 - 1000.0, r.unit() * 60.0, r.unit() * 2000.0 - 1000.0]).collect();
    let mut live: Vec<(u32, u32, [f32; 3])> = Vec::new();
    let (mut next_id, mut queries, mut sub_checks) = (0u64, 0u32, 0u32);
    let (casts, mut cast_count, mut cast_hits) = (arg(&args, "--casts", 4), 0u64, 0usize);
    let mut buf = vec![0u64; 1 << 16];
    let mut add = |r: &mut Rng, live: &mut Vec<(u32, u32, [f32; 3])>, ours: &mut AabbPruner| {
        let c = clusters[r.below(clusters.len())];
        let b = boxed(r, c);
        trace(format_args!("add payload {next_id} {b:?}"));
        let hp = unsafe { rsfpx_pruner_add(px, flat(&b).as_ptr(), next_id) };
        let ho = ours.add(b, next_id);
        assert_eq!(hp, ho, "handle");
        next_id += 1;
        live.push((hp, ho, c));
    };
    for _ in 0..n0 {
        add(&mut r, &mut live, &mut ours);
    }
    for step in 0..steps {
        let ops = 1 + r.below(max_ops);
        for _ in 0..ops {
            match r.below(10) {
                0 | 1 => add(&mut r, &mut live, &mut ours),
                2 if !live.is_empty() => {
                    let (hp, ho, _) = live.swap_remove(r.below(live.len()));
                    trace(format_args!("remove h{hp} payload {}", ours.payload(ho)));
                    unsafe { rsfpx_pruner_remove(px, hp) };
                    ours.remove(ho);
                }
                3..=6 if !live.is_empty() => {
                    let i = r.below(live.len());
                    let c = if r.below(20) == 0 { clusters[r.below(clusters.len())] } else { live[i].2 };
                    live[i].2 = c;
                    let b = boxed(&mut r, c);
                    trace(format_args!("move h{} payload {} {b:?}", live[i].0, ours.payload(live[i].1)));
                    unsafe { rsfpx_pruner_mark(px, live[i].0, flat(&b).as_ptr()) };
                    ours.mark_dirty(live[i].1, b);
                }
                _ => {}
            }
        }
        if r.below(3) != 0 {
            unsafe { rsfpx_pruner_after_sync(px) };
            ours.after_sync();
            let mut theirs = [0i32; 6];
            unsafe { rsfpx_pruner_state(px, theirs.as_mut_ptr()) };
            trace(format_args!("sync ours {:?} physx {theirs:?}", ours.state()));
        }
        if step % every == 0 {
            queries += 1;
            let n = unsafe { rsfpx_pruner_overlap(px, [0.0f32; 3].as_ptr(), -1.0, buf.as_mut_ptr(), buf.len() as u32) } as usize;
            let theirs = &buf[..n];
            ours.flush_updates();
            let mut mine = Vec::with_capacity(n);
            ours.visit(|p| mine.push(p));
            if mine != theirs {
                let first = mine.iter().zip(theirs).position(|(a, b)| a != b).unwrap_or(0);
                let bucket = unsafe { rsfpx_pruner_bucket_len(px) };
                eprintln!("step {step}: order differs (ours {}, physx {}), first at {first}; bucket ours {} physx {bucket}", mine.len(), n, ours.bucket_len());
                let w = first.saturating_sub(3)..(first + 6).min(n);
                eprintln!("ours  {:?}\nphysx {:?}", &mine[w.clone()], &theirs[w]);
                std::process::exit(1);
            }
            let rank: std::collections::HashMap<u64, usize> =mine.iter().enumerate().map(|(i, &p)| (p, i)).collect();
            let c = clusters[r.below(clusters.len())];
            let k = unsafe { rsfpx_pruner_overlap(px, c.as_ptr(), 1.0 + r.unit() * 6.0, buf.as_mut_ptr(), buf.len() as u32) } as usize;
            if !buf[..k].windows(2).all(|w| rank[&w[0]] < rank[&w[1]]) {
                eprintln!("step {step}: a sphere overlap is not a subsequence of the full order");
                std::process::exit(1);
            }
            sub_checks += k as u32;
            for _ in 0..casts {
                let c = clusters[r.below(clusters.len())];
                match cast_check(px, &ours, &mut r, c, step * 31 + cast_count, &mut buf) {
                    Ok(n) => cast_hits += n,
                    Err(e) => {
                        eprintln!("step {step}: {e}");
                        std::process::exit(1);
                    }
                }
                cast_count += 1;
            }
        }
    }
    unsafe { rsfpx_pruner_free(px) };
    println!("pruner-order-check: {queries} full-order queries equal, {sub_checks} sphere hits in order, {cast_count} casts ({cast_hits} visits) equal, {} live", live.len());
}
