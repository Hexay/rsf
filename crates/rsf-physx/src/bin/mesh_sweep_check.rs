//! `mesh-sweep-check [--n N] [--seed S] [--parts P]`: sphere sweeps through PhysX 4.1.2 and
//! through rsf-physics, bit-compared (hit/miss, distance, point, normal; PhysX's face index is
//! after cooking's reorder, not comparable). P scaled mesh colliders of the world (World layer,
//! non-unit `lossyScale`; `UNIT=1`: unit-scale ones), N sweeps aimed at each, PhysX on a scene of
//! that collider alone vs `mesh::sweep_sphere_scene`. Meshes load with their `.bv4` sidecar
//! (`task physics:bv4`). `OVERLAP=1`: sphere overlaps at the point of touching instead, against the whole world's
//! `PhysicsWorld::overlap` over its `--pruner` dump. See docs/physics/ORACLE.md § Sphere sweeps.

use rsf_physics::library::PlacedPart;
use rsf_physics::math::unity::normalized_managed;
use rsf_unity::unity::builtins::euler3 as euler;
use rsf_physics::mesh::sweep_sphere_scene;
use rsf_physics::math::physx::quat_normalized_seq;
use rsf_physics::{ColliderRef, Geom, PhysicsWorld, QueryFilter, Quat, Vec3, Volume, v3};
use rsf_physx::query::QueryHit;
use rsf_physx::statics::{self, LIBRARY, MAP, STRINGPOOL, WorldSrc};
use rsf_physx::{SceneCfg, World};

const WORLD_LAYER: u8 = 16;
const TERRAIN_LAYER: u8 = 23;
/// `statics::MAP`'s dumped static pruner.
const PRUNER: &str = "out/physics/26139947/pruner.1000.12345.txt";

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
}

impl Tally {
    fn mismatches(&self) -> u32 {
        self.miss_vs_hit + self.distance + self.point + self.normal
    }

    fn print(&self, what: &str) {
        println!(
            "{what}: {} queries, {} hits; mismatches: hit/miss {}, distance {}, point {}, normal {}",
            self.total, self.hits, self.miss_vs_hit, self.distance, self.point, self.normal
        );
    }

    /// `q` = (origin, dir, radius, max), printed on a difference.
    fn compare(&mut self, q: (Vec3, Vec3, f32, f32), px: Option<QueryHit>, ours: Option<(f32, Vec3, Vec3)>) {
        self.total += 1;
        let before = self.mismatches();
        match (px, ours) {
            (None, None) => {}
            (Some(p), Some((d, point, normal))) => {
                self.hits += 1;
                self.distance += (p.distance.to_bits() != d.to_bits()) as u32;
                self.point += (bits(p.point) != bits(arr(point))) as u32;
                self.normal += (bits(p.normal) != bits(arr(normal))) as u32;
            }
            _ => self.miss_vs_hit += 1,
        }
        if self.mismatches() > before && self.mismatches() <= 12 {
            println!("  diff {q:?}\n    physx {px:?}\n    ours  {ours:?}");
        }
    }
}

fn is_unit(s: Vec3) -> bool {
    s.x.to_bits() == 1f32.to_bits() && s.y.to_bits() == 1f32.to_bits() && s.z.to_bits() == 1f32.to_bits()
}

/// Every map placement and world-generation collider, placed.
fn all_parts(src: &WorldSrc) -> Vec<PlacedPart<'_>> {
    let mut out = Vec::new();
    out.extend(src.map_parts().into_iter().map(|(_, _, pp)| pp));
    out.extend(src.world_parts().into_iter().map(|(pp, _)| pp));
    out
}

/// A scene of `a` alone; `None` when its stored rotation isn't ours (`createRigidStatic` normalises it). The global
/// pose it reports went through a product with the identity, which turns -0 into 0: compared as numbers.
fn oracle(a: &statics::StaticActor) -> Option<World> {
    let q = quat_normalized_seq(Quat { x: a.pose[3], y: a.pose[4], z: a.pose[5], w: a.pose[6] });
    let mut px = World::new(&SceneCfg::default()).expect("PhysX world");
    px.add_static(a.pose, &[a.shape()]).expect("add mesh");
    let info = px.static_info(0).expect("static info");
    (info[3..7] == [q.x, q.y, q.z, q.w]).then_some(px)
}

/// The static of `src.physics` that is `geom`.
fn static_index(world: &PhysicsWorld, geom: &Geom) -> Option<u32> {
    let Geom::Mesh { mesh, position, rotation, scale, .. } = geom else { return None };
    let same = |g: &Geom| matches!(g, Geom::Mesh { mesh: m, position: p, rotation: r, scale: s, .. } if std::ptr::eq(&**m, &**mesh) && p == position && r == rotation && s == scale);
    world.statics().iter().position(|c| c.layer == WORLD_LAYER && same(&c.geom)).and_then(|i| u32::try_from(i).ok())
}

/// `--cast "ox oy oz dx dy dz radius max mask"` (f32 bits in hex, mask in hex; radius 0: a ray): one sweep through a
/// PhysX scene of the terrain plus every map collider on the mask near it vs the static query world.
fn cast(src: &WorldSrc, spec: &str) {
    let n: Vec<u32> = spec.split_whitespace().map(|w| u32::from_str_radix(w.trim_start_matches("0x"), 16).expect("hex")).collect();
    let f = |i: usize| f32::from_bits(n[i]);
    let (origin, dir, radius, max, mask) = (v3(f(0), f(1), f(2)), v3(f(3), f(4), f(5)), f(6), f(7), n[8]);
    let end = origin + dir * max;
    let pad = v3(radius + 0.1, radius + 0.1, radius + 0.1);
    let (lo, hi) = (v3(origin.x.min(end.x), origin.y.min(end.y), origin.z.min(end.z)) - pad, v3(origin.x.max(end.x), origin.y.max(end.y), origin.z.max(end.z)) + pad);
    let mut px = World::new(&SceneCfg::default()).expect("PhysX world");
    let terrain = statics::terrain(&src.map, statics::TerrainOpts::default()).expect("terrain");
    px.add_static(terrain.pose, &[terrain.shape()]).expect("add terrain");
    let mut near = Vec::new();
    for pp in all_parts(src) {
        let (layer, b) = (pp.part.layer, pp.geom.aabb());
        let overlaps = b.min.x <= hi.x && b.min.y <= hi.y && b.min.z <= hi.z && b.max.x >= lo.x && b.max.y >= lo.y && b.max.z >= lo.z;
        if layer != TERRAIN_LAYER && mask & (1 << layer) != 0 && overlaps {
            let a = statics::actor(&pp, String::new());
            px.add_static(a.pose, &[a.shape()]).expect("add part");
            let kind = format!("{:?}", pp.geom).split([' ', '(', '{']).next().unwrap_or("?").to_string();
            near.push((layer, kind, pp.position));
        }
    }
    println!("{} colliders near the cast: {near:?}", near.len());
    let names: std::collections::HashMap<u32, &String> = src.ids.iter().map(|(k, v)| (*v, k)).collect();
    for p in &src.map.world.prefabs {
        let q = v3(p.position.x, p.position.y, p.position.z);
        let t = (q - origin).dot(dir).clamp(0.0, max);
        let d = (origin + dir * t - q).length();
        if d < 60.0 {
            let n = src.lib.placed_parts(p.id, q, euler(p.rotation.x, p.rotation.y, p.rotation.z), v3(p.scale.x, p.scale.y, p.scale.z)).len();
            println!("  prefab {} at {q:?} (off {d:.1} at t {t:.1}): {n} parts", names.get(&p.id).map_or("?", |s| s.as_str()));
        }
    }
    let filter = rsf_physics::QueryFilter::mask(mask as i32);
    let (p, ours) = if radius == 0.0 {
        (px.raycast(arr(origin), arr(dir), max), src.physics.raycast(origin, dir, max, &filter))
    } else {
        (px.sweep_sphere(arr(origin), radius, arr(dir), max).filter(|h| h.distance != 0.0), src.physics.spherecast(origin, dir, radius, max, &filter))
    };
    println!("physx {p:?}\nours  {ours:?}");
}

/// `CAPS=1`: sweeps aimed at static capsules (any layer), PhysX 4.1.2's scene of that capsule
/// alone vs `Geom::sweep_sphere_hit`. Origins 0.5–60 m back, so the scene layer's far-start
/// shift is exercised.
fn capsules(src: &WorldSrc, rng: &mut Rng, parts: usize, n: u32) {
    let caps: Vec<PlacedPart> = all_parts(src).into_iter().filter(|pp| matches!(pp.geom, Geom::Capsule { physx: Some(_), .. })).collect();
    println!("{} static capsules", caps.len());
    let (mut t, mut skipped) = (Tally::default(), 0);
    for _ in 0..parts.min(caps.len()) {
        let pp = &caps[(rng.next() % caps.len() as u64) as usize];
        let a = statics::actor(pp, String::new());
        let px = oracle(&a);
        skipped += u32::from(px.is_none());
        let Some(px) = &px else { continue };
        let b = pp.geom.aabb();
        let before = t.mismatches();
        for _ in 0..n {
            let target = v3(rng.range(b.min.x, b.max.x), rng.range(b.min.y, b.max.y), rng.range(b.min.z, b.max.z));
            let dir = normalized_managed(v3(rng.range(-1.0, 1.0), rng.range(-1.0, 0.6), rng.range(-1.0, 1.0)));
            let back = rng.range(0.5, 60.0);
            let origin = target - dir * back;
            let radius = 0.05 * 100f32.powf(rng.unit());
            let max = back + rng.range(-10.0, 40.0).max(0.5 - back);
            let p = px.sweep_sphere(arr(origin), radius, arr(dir), max).filter(|h| h.distance != 0.0);
            t.compare((origin, dir, radius, max), p, pp.geom.sweep_sphere_hit(radius, origin, dir, max));
        }
        if t.mismatches() > before && std::env::var_os("VERBOSE").is_some() {
            let a = statics::actor(pp, String::new());
            println!("  part {:?} lossy {:?} shape {:?}: {} mismatches\n    ours {:?}\n    actor {:?} r {} hh {}", pp.part.shape, pp.lossy, pp.part.layer, t.mismatches() - before, pp.geom, a.pose, a.shape.a, a.shape.b);
        }
    }
    t.print("sweep (static capsules)");
    println!("{skipped} parts skipped (pose normalises to other bits)");
}

/// `OVERLAP=1`: `Physics.CheckSphere` of spheres within a few ulps of touching a random triangle's face, edge or corner;
/// ours is whether `Physics.OverlapSphere` in the whole world lists static `index`, which is `geom`.
fn touching(t: &mut Tally, rng: &mut Rng, px: &World, world: &PhysicsWorld, (index, geom): (u32, &Geom), n: u32) {
    let Geom::Mesh { mesh, position, rotation, scale, .. } = geom else { return };
    let filter = QueryFilter::mask(1 << WORLD_LAYER);
    let mut listed = Vec::new();
    for _ in 0..n {
        let [a, b, c] = mesh.triangle((rng.next() % mesh.triangle_count() as u64) as u32).map(|v| rotation.rotate(v.mul_elem(*scale)) + *position);
        let (mut u, mut v) = (rng.unit(), rng.unit());
        match rng.next() % 3 {
            0 => (u, v) = (0.0, 0.0),
            1 => v = 0.0,
            _ if u + v > 1.0 => (u, v) = (1.0 - u, 1.0 - v),
            _ => {}
        }
        let radius = if rng.next() & 1 == 0 { 0.5 } else { 0.05 * 40f32.powf(rng.unit()) };
        let side = if rng.next() & 1 == 0 { 1.0 } else { -1.0 };
        let center = a + (b - a) * u + (c - a) * v + normalized_managed((b - a).cross(c - a)) * (radius * side);
        listed.clear();
        world.overlap(&Volume::Sphere { center, radius }, &filter, &mut listed);
        let ours = listed.contains(&ColliderRef::Static(index));
        let p = px.check_sphere(arr(center), radius);
        t.total += 1;
        t.hits += u32::from(p);
        t.miss_vs_hit += u32::from(p != ours);
        if p != ours && t.miss_vs_hit <= 12 {
            println!("  diff {center:?} r {radius}: physx {p} ours {ours}, mesh at {position:?} {rotation:?} scale {scale:?}");
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, d: &str| args.iter().position(|a| a == k).map_or(d.to_string(), |i| args[i + 1].clone());
    let mut src = WorldSrc::load(&opt("--map", MAP), &opt("--library", LIBRARY), &opt("--stringpool", STRINGPOOL)).expect("world");
    let stats = src.physics.set_static_tree(&std::fs::read_to_string(opt("--pruner", PRUNER)).expect("--pruner")).expect("pruner tree");
    println!("pruner tree: {} leaves, {} matched, {} statics outside", stats.leaves, stats.matched, stats.statics_outside);
    let src = src;
    if let Some(spec) = args.iter().position(|a| a == "--cast").map(|i| args[i + 1].clone()) {
        return cast(&src, &spec);
    }
    let mut rng = Rng(opt("--seed", "1").parse().expect("--seed"));
    let parts: usize = opt("--parts", "200").parse().expect("--parts");
    let n: u32 = opt("--n", "200").parse().expect("--n");

    if std::env::var_os("CAPS").is_some_and(|v| !v.is_empty()) {
        return capsules(&src, &mut rng, parts, n);
    }
    let overlap = std::env::var_os("OVERLAP").is_some_and(|v| !v.is_empty());
    let unit = std::env::var_os("UNIT").is_some_and(|v| !v.is_empty());
    let meshes: Vec<PlacedPart> = all_parts(&src)
        .into_iter()
        .filter(|pp| pp.part.layer == WORLD_LAYER && matches!(pp.geom, Geom::Mesh { convex: false, .. }) && is_unit(pp.lossy) == unit)
        .collect();
    let what = if unit { "unit-scale" } else { "scaled" };
    println!("{} {what} World-layer meshes", meshes.len());
    let (mut t, mut skipped, mut missing) = (Tally::default(), 0, 0);
    for _ in 0..parts.min(meshes.len()) {
        let pp = &meshes[(rng.next() % meshes.len() as u64) as usize];
        let Geom::Mesh { mesh, position, rotation, scale, .. } = &pp.geom else { continue };
        let px = oracle(&statics::actor(pp, String::new()));
        skipped += u32::from(px.is_none());
        let b = pp.geom.aabb();
        let part_before = t.mismatches();
        if overlap {
            let index = static_index(&src.physics, &pp.geom);
            missing += u32::from(index.is_none());
            if let (Some(px), Some(index)) = (&px, index) {
                touching(&mut t, &mut rng, px, &src.physics, (index, &pp.geom), n);
            }
            continue;
        }
        for _ in 0..n {
            let target = v3(rng.range(b.min.x, b.max.x), rng.range(b.min.y, b.max.y), rng.range(b.min.z, b.max.z));
            let dir = normalized_managed(v3(rng.range(-1.0, 1.0), rng.range(-1.0, 0.6), rng.range(-1.0, 1.0)));
            let back = rng.range(0.5, 60.0);
            let origin = target - dir * back;
            let radius = 0.05 * 100f32.powf(rng.unit());
            let max = back + rng.range(-10.0, 40.0).max(0.5 - back);
            let Some(px) = &px else { continue };
            let p = px.sweep_sphere(arr(origin), radius, arr(dir), max).filter(|h| h.distance != 0.0);
            let ours = sweep_sphere_scene(mesh, *position, *rotation, *scale, origin, radius, dir, max);
            t.compare((origin, dir, radius, max), p, ours.map(|h| (h.distance, h.point, h.normal)));
        }
        if t.mismatches() > part_before {
            println!("    part at {:?} scale {scale:?} rot {rotation:?}: {} mismatches", pp.position, t.mismatches() - part_before);
        }
    }
    t.print(&format!("{} ({what} World meshes)", if overlap { "overlap" } else { "sweep" }));
    println!("{skipped} parts skipped: another rotation in PhysX; {missing} not a static of the world");
    std::process::exit(i32::from(t.mismatches() != 0));
}
