//! `mesh-sweep-check [--n N] [--seed S] [--parts P] [--casts LOG [--from F] [--to T]]`: sphere
//! sweeps through PhysX 4.1.2 and through rsf-physics, bit-compared (hit/miss, distance, point,
//! normal, face).
//! - Random: P scaled mesh colliders of the world (World layer, non-unit `lossyScale`), N sweeps
//!   aimed at each, PhysX on a scene of that collider alone vs `mesh::sweep_sphere_scene`.
//! - `--casts`: the `cast f<frame> …` debug lines of `events::heli::flight` (frames F..T), through
//!   a PhysX scene of the terrain plus every map collider on the cast's mask near them vs the
//!   server's query world.

use rsf_physics::library::PlacedPart;
use rsf_physics::math::unity::{euler, normalized_managed};
use rsf_physics::mesh::{TriMesh, sweep_sphere_scene};
use rsf_physics::{Geom, Quat, QueryFilter, Vec3, v3};
use rsf_physx::query::QueryHit;
use rsf_physx::statics::{self, LIBRARY, MAP, STRINGPOOL, TerrainOpts, WorldSrc};
use rsf_physx::{SceneCfg, World};

const WORLD_LAYER: u8 = 16;
const TERRAIN_LAYER: u8 = 23;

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

#[derive(Clone, Copy, Debug)]
struct Query {
    frame: u64,
    origin: Vec3,
    dir: Vec3,
    radius: f32,
    max: f32,
    mask: u32,
}

impl Query {
    fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let end = self.origin + self.dir * self.max;
        let r = self.radius + 0.1;
        let lo = [self.origin.x.min(end.x) - r, self.origin.y.min(end.y) - r, self.origin.z.min(end.z) - r];
        let hi = [self.origin.x.max(end.x) + r, self.origin.y.max(end.y) + r, self.origin.z.max(end.z) + r];
        (lo, hi)
    }
}

fn arr(v: Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

fn bits(v: [f32; 3]) -> [u32; 3] {
    v.map(f32::to_bits)
}

#[derive(Default)]
struct Tally {
    total: u32,
    hits: u32,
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
            "{what}: {} queries, {} hits; mismatches: hit/miss {}, distance {}, point {}, normal {}, face {}",
            self.total, self.hits, self.miss_vs_hit, self.distance, self.point, self.normal, self.face
        );
    }
}

type Ours = Option<(f32, Vec3, Vec3, Option<u32>)>;

fn compare(t: &mut Tally, q: &Query, what: &str, px: Option<QueryHit>, ours: Ours) {
    t.total += 1;
    let before = t.mismatches();
    match (px, ours) {
        (None, None) => {}
        (Some(p), Some((d, point, normal, face))) => {
            t.hits += 1;
            t.distance += (p.distance.to_bits() != d.to_bits()) as u32;
            t.point += (bits(p.point) != bits(arr(point))) as u32;
            t.normal += (bits(p.normal) != bits(arr(normal))) as u32;
            t.face += face.is_some_and(|f| f != p.face) as u32;
        }
        _ => t.miss_vs_hit += 1,
    }
    let only_miss = std::env::var_os("MISS").is_some();
    if t.mismatches() > before && (if only_miss { px.is_some() != ours.is_some() && t.miss_vs_hit <= 8 } else { t.mismatches() <= 12 }) {
        println!("  diff {what} {q:?}\n    physx {px:?}\n    ours  {ours:?}");
    }
}

fn is_unit(s: Vec3) -> bool {
    s.x.to_bits() == 1f32.to_bits() && s.y.to_bits() == 1f32.to_bits() && s.z.to_bits() == 1f32.to_bits()
}

/// Every map placement and world-generation collider, placed.
fn all_parts(src: &WorldSrc) -> Vec<PlacedPart<'_>> {
    let mut out = Vec::new();
    for p in &src.map.world.prefabs {
        let rot = euler(p.rotation.x, p.rotation.y, p.rotation.z);
        out.extend(src.lib.placed_parts(p.id, v3(p.position.x, p.position.y, p.position.z), rot, v3(p.scale.x, p.scale.y, p.scale.z)));
    }
    out.extend(src.world_parts().into_iter().map(|(pp, _)| pp));
    out
}

fn overlaps(g: &Geom, (lo, hi): ([f32; 3], [f32; 3])) -> bool {
    let b = g.aabb();
    b.min.x <= hi[0] && b.max.x >= lo[0] && b.min.y <= hi[1] && b.max.y >= lo[1] && b.min.z <= hi[2] && b.max.z >= lo[2]
}

fn random(src: &WorldSrc, rng: &mut Rng, parts: usize, n: u32) {
    let scaled: Vec<PlacedPart> = all_parts(src)
        .into_iter()
        .filter(|pp| pp.part.layer == WORLD_LAYER && matches!(pp.geom, Geom::Mesh { convex: false, .. }) && is_unit(pp.lossy) == std::env::var_os("UNIT").is_some_and(|v| !v.is_empty()))
        .collect();
    println!("{} scaled World-layer meshes", scaled.len());
    let mut t = Tally::default();
    for _ in 0..parts.min(scaled.len()) {
        let pp = &scaled[(rng.next() % scaled.len() as u64) as usize];
        let Geom::Mesh { mesh, position, rotation, scale, .. } = &pp.geom else { continue };
        let a = statics::actor(pp, String::new());
        let mut px = World::new(&SceneCfg::default()).expect("PhysX world");
        px.add_static(a.pose, &[a.shape()]).expect("add mesh");
        let b = pp.geom.aabb();
        for _ in 0..n {
            let target = v3(rng.range(b.min.x, b.max.x), rng.range(b.min.y, b.max.y), rng.range(b.min.z, b.max.z));
            let dir = normalized_managed(v3(rng.range(-1.0, 1.0), rng.range(-1.0, 0.6), rng.range(-1.0, 1.0)));
            let back = rng.range(0.5, 60.0);
            let origin = target - dir * back;
            let radius = 0.05 * 100f32.powf(rng.unit());
            let q = Query { frame: 0, origin, dir, radius, max: back + rng.range(-10.0, 40.0).max(0.5 - back), mask: 0 };
            let p = px.sweep_sphere(arr(origin), radius, arr(dir), q.max).filter(|h| h.distance != 0.0);
            let ours = if std::env::var_os("RAW").is_some() {
                rsf_physics::mesh::sweep_sphere_physx(mesh, *position, *rotation, *scale, origin, radius, dir, q.max)
            } else {
                sweep_sphere_scene(mesh, *position, *rotation, *scale, origin, radius, dir, q.max)
            };
            let before = t.mismatches();
            // PhysX's face index is after cooking's reorder: not comparable.
            compare(&mut t, &q, "mesh", p, ours.map(|h| (h.distance, h.point, h.normal, None)));
            if p.is_some() != ours.is_some() && t.miss_vs_hit <= 3 {
                println!("    part lossy {:?} geom {:?} {:?} / {:?} {:?}", pp.lossy, scale, position, pp.position, (rotation, pp.rotation));
            }
            if let Some(p) = p.filter(|_| t.mismatches() > before && t.mismatches() <= 12) {
                per_triangle(mesh, *position, *rotation, *scale, &q, p.distance);
            }
        }
    }
    t.print("sweep (scaled World meshes)");
    std::process::exit(i32::from(t.mismatches() != 0));
}

/// Diagnostic: each triangle swept alone; which give PhysX's distance bit for bit.
fn per_triangle(mesh: &TriMesh, position: Vec3, rotation: Quat, scale: Vec3, q: &Query, want: f32) {
    let mut found = Vec::new();
    for i in 0..mesh.triangle_count() as u32 {
        let tri = TriMesh::new(mesh.triangle(i).to_vec(), &[0, 1, 2]);
        let h = tri.and_then(|m| sweep_sphere_scene(&m, position, rotation, scale, q.origin, q.radius, q.dir, q.max));
        if let Some(h) = h.filter(|h| (h.distance - want).abs() < 2e-3) {
            found.push((i, h.distance, h.distance.to_bits() == want.to_bits()));
        }
    }
    println!("    per triangle near physx {want}: {found:?}");
}

/// The numbers of one `cast f<frame> [o] [d] r max mask -> hit` line: decimal or 0x hex.
fn numbers(s: &str) -> Vec<u64> {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter_map(|w| match w.strip_prefix("0x") {
            Some(h) => u64::from_str_radix(h, 16).ok(),
            None => w.parse().ok(),
        })
        .collect()
}

fn parse_cast(line: &str) -> Option<(Query, Option<u32>)> {
    let rest = &line[line.find("cast f")? + 6..];
    let (args, hit) = rest.split_once("->")?;
    let n = numbers(args);
    let f = |i: usize| f32::from_bits(n[i] as u32);
    if n.len() < 10 {
        return None;
    }
    let q = Query { frame: n[0], origin: v3(f(1), f(2), f(3)), dir: v3(f(4), f(5), f(6)), radius: f(7), max: f(8), mask: n[9] as u32 };
    let hit = hit.trim_start().starts_with("Some").then(|| numbers(hit)[0] as u32);
    Some((q, hit))
}

fn casts(src: &WorldSrc, log: &str, from: u64, to: u64) {
    let text = std::fs::read_to_string(log).expect("read the cast log");
    let casts: Vec<(Query, Option<u32>)> = text.lines().filter_map(parse_cast).filter(|(q, _)| (from..=to).contains(&q.frame)).collect();
    let mask = casts.iter().fold(0, |m, (q, _)| m | q.mask);
    let boxes: Vec<_> = casts.iter().map(|(q, _)| q.bounds()).collect();
    let mut px = World::new(&SceneCfg::default()).expect("PhysX world");
    let terrain = statics::terrain(&src.map, TerrainOpts::default()).expect("terrain");
    px.add_static(terrain.pose, &[terrain.shape()]).expect("add terrain");
    let mut actors = Vec::new();
    for pp in all_parts(src) {
        let layer = pp.part.layer;
        if layer != TERRAIN_LAYER && mask & (1 << layer) != 0 && boxes.iter().any(|b| overlaps(&pp.geom, *b)) {
            let a = statics::actor(&pp, format!("layer {layer}"));
            px.add_static(a.pose, &[a.shape()]).expect("add part");
            actors.push(a);
        }
    }
    println!("{} casts (frames {from}..{to}), {} colliders near them", casts.len(), actors.len());
    let (mut t, mut logged) = (Tally::default(), 0u32);
    for (q, logged_hit) in &casts {
        let p = px.sweep_sphere(arr(q.origin), q.radius, arr(q.dir), q.max).filter(|h| h.distance != 0.0);
        let w = src.physics.spherecast(q.origin, q.dir, q.radius, q.max, &QueryFilter::mask(q.mask as i32));
        logged += u32::from(logged_hit.map(f32::from_bits).map(f32::to_bits) != w.as_ref().map(|h| h.distance.to_bits()));
        if let Some(h) = w.as_ref().filter(|h| p.is_none_or(|p| p.distance.to_bits() != h.distance.to_bits())) {
            println!("  ours hit f{} layer {:?} {:?} tri {:?}", q.frame, h.layer, h.collider, h.triangle);
        }
        compare(&mut t, q, "cast", p, w.map(|h| (h.distance, h.point, h.normal, None)));
    }
    t.print("heli casts");
    if logged != 0 {
        println!("{logged} casts where this world's result differs from the logged one (the server adds entities)");
    }
    std::process::exit(i32::from(t.mismatches() != 0));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, d: &str| args.iter().position(|a| a == k).map_or(d.to_string(), |i| args[i + 1].clone());
    let src = WorldSrc::load(&opt("--map", MAP), &opt("--library", LIBRARY), &opt("--stringpool", STRINGPOOL)).expect("world");
    if let Some(log) = args.iter().position(|a| a == "--casts").map(|i| args[i + 1].clone()) {
        casts(&src, &log, opt("--from", "0").parse().expect("--from"), opt("--to", "999999999").parse().expect("--to"));
    }
    let mut rng = Rng(opt("--seed", "1").parse().expect("--seed"));
    random(&src, &mut rng, opt("--parts", "200").parse().expect("--parts"), opt("--n", "200").parse().expect("--n"));
}
