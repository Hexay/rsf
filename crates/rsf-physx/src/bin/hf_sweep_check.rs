//! `hf-sweep-check [--map M] [--n N] [--seed S] [--rays]`: random sphere sweeps (and with
//! `--rays`, raycasts) over the `.map` terrain, through PhysX 4.1.2's `PxScene` and through
//! rsf-physics; counts bit-level disagreements in hit/miss, distance, point, normal and face.
//! `--one "ox oy oz dx dy dz r max"` prints that one sweep from both.

use rsf_physics::math::unity::normalized_managed;
use rsf_physics::terrain::PxSweep;
use rsf_physics::{PhysicsWorld, QueryFilter, Terrain, Vec3, v3};
use rsf_physx::query::QueryHit;
use rsf_physx::statics::{self, TerrainOpts};
use rsf_physx::{SceneCfg, World};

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

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

#[derive(Clone, Copy)]
struct Query {
    origin: Vec3,
    dir: Vec3,
    radius: f32,
    max: f32,
}

fn arr(v: Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

fn bits(v: [f32; 3]) -> [u32; 3] {
    v.map(f32::to_bits)
}

/// `PxVec3::getNormalized`.
fn normalized(v: Vec3) -> Vec3 {
    v * (1.0 / v.length())
}

fn query(rng: &mut Rng, half: f32, terrain: &Terrain) -> Query {
    let edge = rng.unit() < 0.05;
    let span = if edge { half * 1.02 } else { half * 0.98 };
    let (x, z) = (rng.range(-span, span), rng.range(-span, span));
    let ground = terrain.mesh_height(x.clamp(-half, half), z.clamp(-half, half));
    let origin = v3(x, ground + rng.range(-1.0, 120.0), z);
    let kind = rng.next() % 4;
    let dir = match kind {
        0 => v3(0.0, -1.0, 0.0),
        1 => normalized(v3(rng.range(-1.0, 1.0), rng.range(-3.0, -0.4), rng.range(-1.0, 1.0))),
        2 => normalized(v3(rng.range(-1.0, 1.0), rng.range(-0.15, 0.05), rng.range(-1.0, 1.0))),
        _ => normalized(v3(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0))),
    };
    let radius = 0.05 * 100f32.powf(rng.unit());
    Query { origin, dir, radius, max: rng.range(0.5, 200.0) }
}

#[derive(Default)]
struct Tally {
    total: u32,
    hits: u32,
    overlaps: u32,
    miss_vs_hit: u32,
    distance: u32,
    point: u32,
    normal: u32,
    face: u32,
}

impl Tally {
    fn mismatches(&self) -> u32 {
        self.miss_vs_hit + self.distance + self.point + self.normal + self.face
    }

    fn print(&self, what: &str) {
        println!(
            "{what}: {} queries, {} hits ({} initial overlaps); mismatches: hit/miss {}, distance {}, point {}, normal {}, face {}",
            self.total, self.hits, self.overlaps, self.miss_vs_hit, self.distance, self.point, self.normal, self.face
        );
    }
}

/// `ours` as (distance, point, normal, face); a PhysX initial overlap has no position.
fn compare(t: &mut Tally, q: &Query, px: Option<QueryHit>, ours: Option<(f32, Vec3, Vec3, Option<u32>)>) {
    t.total += 1;
    let before = t.mismatches();
    match (px, ours) {
        (None, None) => {}
        (Some(p), Some((d, point, normal, face))) => {
            t.hits += 1;
            let overlap = p.distance == 0.0;
            t.overlaps += overlap as u32;
            t.distance += (p.distance.to_bits() != d.to_bits()) as u32;
            t.point += (!overlap && bits(p.point) != bits(arr(point))) as u32;
            t.normal += (bits(p.normal) != bits(arr(normal))) as u32;
            t.face += face.is_some_and(|f| f != p.face) as u32;
        }
        _ => t.miss_vs_hit += 1,
    }
    if t.mismatches() > before && t.mismatches() <= 5 {
        println!("  diff: {:?} r {} max {}\n    physx {px:?}\n    ours  {ours:?}", (q.origin, q.dir), q.radius, q.max);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, d: &str| args.iter().position(|a| a == k).map_or(d.to_string(), |i| args[i + 1].clone());
    let n: u32 = opt("--n", "20000").parse().expect("--n");
    let mut rng = Rng(opt("--seed", "1").parse().expect("--seed"));
    let bytes = std::fs::read(opt("--map", statics::MAP)).expect("read the map");
    let map = rsf_map::parse(&bytes).expect("parse the map");
    let actor = statics::terrain(&map, TerrainOpts::default()).expect("terrain actor");
    let mut px = World::new(&SceneCfg::default()).expect("PhysX world");
    px.add_static(actor.pose, &[actor.shape()]).expect("add terrain");
    let terrain = Terrain::from_map(&map).expect("terrain");
    let half = terrain.size() * 0.5;
    let world = PhysicsWorld::new(Some(Terrain::from_map(&map).expect("terrain")), Vec::new());
    let all = QueryFilter::mask(!0);

    let (mut raw, mut via_world, mut rays) = (Tally::default(), Tally::default(), Tally::default());
    // `--one "ox oy oz dx dy dz r max"`: that query only, printed raw.
    let one: Option<Query> = args.iter().position(|a| a == "--one").map(|i| {
        let w: Vec<f32> = args[i + 1].split_whitespace().map(|s| s.parse().expect("--one")).collect();
        Query { origin: v3(w[0], w[1], w[2]), dir: v3(w[3], w[4], w[5]), radius: w[6], max: w[7] }
    });
    if let Some(q) = one {
        println!("physx {:?}", px.sweep_sphere(arr(q.origin), q.radius, arr(normalized_managed(q.dir)), q.max));
        println!("ours  {:?}", world.spherecast(q.origin, q.dir, q.radius, q.max, &all).map(|h| (h.distance, h.point, h.point.y.to_bits())));
        return;
    }
    for _ in 0..n {
        let q = query(&mut rng, half, &terrain);
        let p = px.sweep_sphere(arr(q.origin), q.radius, arr(q.dir), q.max);
        let ours = terrain.heightfield().sweep_sphere_physx(q.origin, q.radius, q.dir, q.max);
        compare(&mut raw, &q, p, ours.map(|h: PxSweep| (h.distance, h.point, h.normal, Some(h.triangle))));
        // World::cast normalises as `new Ray` does before PhysX sees the direction.
        let ray_dir = arr(normalized_managed(q.dir));
        let unity = px.sweep_sphere(arr(q.origin), q.radius, ray_dir, q.max).filter(|h| h.distance != 0.0);
        let w = world.spherecast(q.origin, q.dir, q.radius, q.max, &all);
        compare(&mut via_world, &q, unity, w.map(|h| (h.distance, h.point, h.normal, None)));
        if args.iter().any(|a| a == "--rays") {
            let p = px.raycast(arr(q.origin), ray_dir, q.max);
            let w = world.raycast(q.origin, q.dir, q.max, &all);
            compare(&mut rays, &q, p, w.map(|h| (h.distance, h.point, h.normal, None)));
        }
    }
    raw.print("sweep (heightfield)");
    via_world.print("sweep (World::spherecast, overlaps dropped)");
    if rays.total > 0 {
        rays.print("raycast (World::raycast)");
    }
    let bad = raw.mismatches() + via_world.mismatches();
    std::process::exit(i32::from(bad != 0));
}
