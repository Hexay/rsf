//! `scene-diff <scene.txt> [--map M] [--library L] [--stringpool S]`: vanilla's static colliders
//! (SceneDump.cs, entity-owned ones left out) against the ones we build from the `.map` and
//! colliders.bin. Pairs by kind, layer and GameObject position (bit-equal first, then within
//! 1 cm), then counts bit-equal rotations, lossyScales and materials, and lists what is missing.

use std::collections::HashMap;

use rsf_physics::library::PartShape;
use rsf_physics::math::unity::euler;
use rsf_physics::v3;
use rsf_physx::oracle::scene_line;
use rsf_physx::statics::{self, WorldSrc, baked};

struct Ours {
    kind: &'static str,
    layer: u32,
    p: [f32; 3],
    q: [f32; 4],
    s: [f32; 3],
    mat: [f32; 5],
    /// Bounds centre: picks among colliders sharing one GameObject.
    centre: [f32; 3],
    label: String,
    used: bool,
}

const DEFAULT_MAT: [f32; 5] = [0.6, 0.6, 0.0, 0.0, 0.0];

fn bits<const N: usize>(v: [f32; N]) -> [u32; N] {
    v.map(f32::to_bits)
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

fn cell(p: [f32; 3]) -> [i32; 3] {
    p.map(|c| c.floor() as i32)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, d: &str| args.iter().position(|a| a == k).map_or(d.to_string(), |i| args[i + 1].clone());
    let scene = std::fs::read_to_string(args.first().expect("usage: scene-diff <scene.txt>")).expect("read the scene dump");
    let src = WorldSrc::load(&opt("--map", statics::MAP), &opt("--library", statics::LIBRARY), &opt("--stringpool", statics::STRINGPOOL))
        .expect("load the world");
    let names: HashMap<u32, &str> = src.ids.iter().map(|(p, id)| (*id, p.as_str())).collect();
    let mut ours = Vec::new();
    let mut add = |pp: rsf_physics::library::PlacedPart, label: String| {
        let kind = match pp.part.shape {
            PartShape::Box { .. } => "BoxCollider",
            PartShape::Sphere { .. } => "SphereCollider",
            PartShape::Capsule { .. } => "CapsuleCollider",
            PartShape::Mesh { .. } => "MeshCollider",
        };
        let (p, q, s) = (pp.position, pp.rotation, pp.lossy);
        let mat = pp.material.map_or(DEFAULT_MAT, baked);
        let b = pp.geom.aabb();
        let centre = [(b.min.x + b.max.x) * 0.5, (b.min.y + b.max.y) * 0.5, (b.min.z + b.max.z) * 0.5];
        ours.push(Ours { kind, layer: u32::from(pp.part.layer), p: [p.x, p.y, p.z], q: [q.x, q.y, q.z, q.w], s: [s.x, s.y, s.z], mat, centre, label, used: false });
    };
    for p in &src.map.world.prefabs {
        let rot = euler(p.rotation.x, p.rotation.y, p.rotation.z);
        let label = names.get(&p.id).map_or(p.id.to_string(), |n| n.to_string());
        for pp in src.lib.placed_parts(p.id, v3(p.position.x, p.position.y, p.position.z), rot, v3(p.scale.x, p.scale.y, p.scale.z)) {
            add(pp, label.clone());
        }
    }
    for (pp, w) in src.lib.placed_world().into_iter().zip(src.lib.world_parts()) {
        add(pp, w.name.clone());
    }
    let mut exact: HashMap<(&str, u32, [u32; 3]), Vec<usize>> = HashMap::new();
    let mut grid: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
    for (i, o) in ours.iter().enumerate() {
        exact.entry((o.kind, o.layer, bits(o.p))).or_default().push(i);
        grid.entry(cell(o.p)).or_default().push(i);
    }
    let (mut total, mut by_bits, mut by_cm, mut rot_eq, mut scale_eq, mut mat_eq) = (0, 0, 0, 0, 0, 0);
    let mut missing: HashMap<String, usize> = HashMap::new();
    let mut mat_diff: HashMap<String, usize> = HashMap::new();
    let solid = ["BoxCollider", "SphereCollider", "CapsuleCollider", "MeshCollider"];
    let lines: Vec<_> = scene
        .lines()
        .filter_map(|l| scene_line(l).expect("parse the scene dump"))
        .filter(|(_, _, c)| !c.trigger && c.enabled && solid.contains(&c.kind.as_str()))
        .collect();
    let mut entity_paired = 0;
    // Statics first; then entity-owned vanilla colliders, to explain our unpaired ones.
    for (owner, path, c) in lines.iter().filter(|l| l.0.is_none()).chain(lines.iter().filter(|l| l.0.is_some())) {
        let centre = [0, 1, 2].map(|a| (c.bounds[a] + c.bounds[a + 3]) * 0.5);
        let free = |i: &usize| !ours[*i].used && ours[*i].kind == c.kind && ours[*i].layer == c.layer;
        let closest = |cands: &mut dyn Iterator<Item = usize>| {
            cands.filter(free).min_by(|a, b| dist(ours[*a].centre, centre).total_cmp(&dist(ours[*b].centre, centre)))
        };
        let exact_hit = exact.get(&(c.kind.as_str(), c.layer, bits(c.rel_p))).and_then(|v| closest(&mut v.iter().copied()));
        let hit = exact_hit.or_else(|| {
            let k = cell(c.rel_p);
            let mut near = (-1..=1)
                .flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| [k[0] + x, k[1] + y, k[2] + z])))
                .filter_map(|k| grid.get(&k))
                .flatten()
                .copied()
                .filter(|i| dist(ours[*i].p, c.rel_p) < 1e-4);
            closest(&mut near)
        });
        if owner.is_some() {
            if let Some(i) = hit {
                ours[i].used = true;
                entity_paired += 1;
            }
            continue;
        }
        total += 1;
        by_bits += usize::from(exact_hit.is_some());
        by_cm += usize::from(exact_hit.is_none() && hit.is_some());
        let Some(i) = hit else {
            let root = path.split('/').next().unwrap_or_default();
            *missing.entry(format!("{} {} layer {}", root, c.kind, c.layer)).or_default() += 1;
            continue;
        };
        let o = &mut ours[i];
        o.used = true;
        rot_eq += usize::from(bits(o.q) == bits(c.rel_q));
        scale_eq += usize::from(bits(o.s) == bits(c.lossy));
        if bits(o.mat) == bits(c.material.unwrap_or(DEFAULT_MAT)) {
            mat_eq += 1;
        } else {
            *mat_diff.entry(format!("{} ours {:?} vanilla {:?}", o.label, o.mat, c.material)).or_default() += 1;
        }
    }
    let matched = by_bits + by_cm;
    println!("vanilla static colliders {total}; ours {}", ours.len());
    println!("paired {matched} ({by_bits} bit-equal position, {by_cm} within 1 cm); missing {}", total - matched);
    println!("of paired: rotation bit-equal {rot_eq}, lossyScale bit-equal {scale_eq}, material equal {mat_eq}");
    top("missing (root, kind, layer)", missing, 25);
    top("material differs", mat_diff, 15);
    println!("ours paired to entity-owned vanilla colliders (monument-nested entities): {entity_paired}");
    let mut extra: HashMap<String, usize> = HashMap::new();
    for o in ours.iter().filter(|o| !o.used) {
        *extra.entry(format!("{} {} layer {}", o.label, o.kind, o.layer)).or_default() += 1;
    }
    top("ours only", extra, 15);
}

fn top(title: &str, map: HashMap<String, usize>, n: usize) {
    let mut v: Vec<(String, usize)> = map.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    println!("{title}: {} groups, {} colliders", v.len(), v.iter().map(|e| e.1).sum::<usize>());
    for (k, c) in v.iter().take(n) {
        println!("  {c:6}  {k}");
    }
}
