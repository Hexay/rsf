//! `mesh-sweep-check [--n N] [--seed S] [--parts P]`: sphere sweeps through PhysX 4.1.2 and
//! through rsf-physics, bit-compared (hit/miss, distance, point, normal; PhysX's face index is
//! after cooking's reorder, not comparable). P scaled mesh colliders of the world (World layer,
//! non-unit `lossyScale`; `UNIT=1`: unit-scale ones), N sweeps aimed at each, PhysX on a scene of
//! that collider alone vs `mesh::sweep_sphere_scene`. Meshes load with their `.bv4` sidecar
//! (`task physics:bv4`). See docs/physics/PHYSICS.md § Sphere sweeps.

use rsf_physics::library::PlacedPart;
use rsf_physics::math::unity::{euler, normalized_managed};
use rsf_physics::mesh::sweep_sphere_scene;
use rsf_physics::{Geom, Quat, Vec3, v3};
use rsf_physx::query::QueryHit;
use rsf_physx::statics::{self, LIBRARY, MAP, STRINGPOOL, WorldSrc};
use rsf_physx::{SceneCfg, World};

const WORLD_LAYER: u8 = 16;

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
    for p in &src.map.world.prefabs {
        let rot = euler(p.rotation.x, p.rotation.y, p.rotation.z);
        out.extend(src.lib.placed_parts(p.id, v3(p.position.x, p.position.y, p.position.z), rot, v3(p.scale.x, p.scale.y, p.scale.z)));
    }
    out.extend(src.world_parts().into_iter().map(|(pp, _)| pp));
    out
}

/// A scene of `a` alone whose stored pose is the game's: `createRigidStatic` normalises it, and
/// this build sums the magnitude sequentially where the game sums pairwise
/// (`math::physx::quat_normalized`). The raw pose first, then the game's normalised one as input;
/// `None` when neither lands on the game's bits.
fn oracle(a: &statics::StaticActor, rotation: Quat) -> Option<World> {
    let q = rsf_physics::math::physx::quat_normalized(rotation);
    let want = [q.x, q.y, q.z, q.w].map(f32::to_bits);
    let mut normalized = a.pose;
    normalized[3..7].copy_from_slice(&[q.x, q.y, q.z, q.w]);
    // One World at a time (PxFoundation is a singleton): find_map drops a rejected one first.
    [a.pose, normalized].into_iter().find_map(|pose| {
        let mut px = World::new(&SceneCfg::default()).expect("PhysX world");
        px.add_static(pose, &[a.shape()]).expect("add mesh");
        let info = px.static_info(0).expect("static info");
        info[3..7].iter().map(|f| f.to_bits()).eq(want).then_some(px)
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, d: &str| args.iter().position(|a| a == k).map_or(d.to_string(), |i| args[i + 1].clone());
    let src = WorldSrc::load(&opt("--map", MAP), &opt("--library", LIBRARY), &opt("--stringpool", STRINGPOOL)).expect("world");
    let mut rng = Rng(opt("--seed", "1").parse().expect("--seed"));
    let parts: usize = opt("--parts", "200").parse().expect("--parts");
    let n: u32 = opt("--n", "200").parse().expect("--n");

    let unit = std::env::var_os("UNIT").is_some_and(|v| !v.is_empty());
    let meshes: Vec<PlacedPart> = all_parts(&src)
        .into_iter()
        .filter(|pp| pp.part.layer == WORLD_LAYER && matches!(pp.geom, Geom::Mesh { convex: false, .. }) && is_unit(pp.lossy) == unit)
        .collect();
    let what = if unit { "unit-scale" } else { "scaled" };
    println!("{} {what} World-layer meshes", meshes.len());
    let (mut t, mut skipped) = (Tally::default(), 0);
    for _ in 0..parts.min(meshes.len()) {
        let pp = &meshes[(rng.next() % meshes.len() as u64) as usize];
        let Geom::Mesh { mesh, position, rotation, scale, .. } = &pp.geom else { continue };
        let px = oracle(&statics::actor(pp, String::new()), *rotation);
        skipped += u32::from(px.is_none());
        let b = pp.geom.aabb();
        let part_before = t.mismatches();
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
    t.print(&format!("sweep ({what} World meshes)"));
    if skipped != 0 {
        println!("{skipped} parts skipped: this PhysX normalises their pose to other bits than the game");
    }
    std::process::exit(i32::from(t.mismatches() != 0));
}
