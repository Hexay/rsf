//! `convex-cook --hulls <convexhulls.json> [--library L --stringpool S --prefab P] [--search]`: cooks each vanilla
//! hull's source mesh (its `source`, else the convex library meshes of prefab P) through PhysX 4.1.2 and compares the
//! hull word for word (`--search`: every candidate cooking setup, not just Unity's); then, per car, the vanilla actor's
//! shapes with the cooked hull in place of the recorded one through `rigid::body::update_mass_distribution`, against
//! the actor's raw mass state and Rigidbody's mass / centerOfMass / inertiaTensor / inertiaTensorRotation.

use rsf_physics::library::{ColliderLibrary, PartShape, read_stringpool};
use rsf_physics::rigid::body::Body;
use rsf_physics::rigid::closest::Pose;
use rsf_physics::{quat, v3};
use rsf_physx::convex::{ConvexCfg, Hull};
use rsf_physx::{SceneCfg, World};
use serde_json::Value;

/// Unity's convex MeshCollider cooking: PhysX's defaults. `--search` over Module_FuelTank_COL rules out only
/// eQUANTIZE_INPUT, eFAST_INERTIA_COMPUTATION and eSHIFT_VERTICES; the other flags and buildGPUData cook it alike.
fn unity_cfg() -> ConvexCfg {
    ConvexCfg::default()
}

fn hex(v: &Value) -> u32 {
    u32::from_str_radix(v.as_str().expect("hex word"), 16).expect("hex word")
}

fn words(v: &Value) -> Vec<u32> {
    v.as_array().map(|a| a.iter().map(hex).collect()).unwrap_or_default()
}

/// Vanilla's hull from its convexhulls.json entry.
fn vanilla(h: &Value) -> Hull {
    Hull {
        aabb: words(&h["aabb"]),
        com: words(&h["com"]),
        nb_edges: h["nbEdges"].as_u64().unwrap_or(0) as u32,
        internal: words(&h["internal"]),
        vertices: words(&h["vertices"]),
        polygons: h["polygons"].as_array().map(|a| a.iter().map(words).collect()).unwrap_or_default(),
        index: h["index"].as_array().map(|a| a.iter().map(|b| b.as_u64().unwrap_or(0) as u8).collect()).unwrap_or_default(),
        mass_info: words(&h["massInfo"]),
    }
}

/// The fields of `a` and `b` that differ.
fn diff(a: &Hull, b: &Hull) -> Vec<&'static str> {
    let mut d = Vec::new();
    for (name, same) in [
        ("aabb", a.aabb == b.aabb),
        ("com", a.com == b.com),
        ("nbEdges", a.nb_edges == b.nb_edges),
        ("internal", a.internal == b.internal),
        ("vertices", a.vertices == b.vertices),
        ("polygons", a.polygons == b.polygons),
        ("index", a.index == b.index),
        ("massInfo", a.mass_info == b.mass_info),
    ] {
        if !same {
            d.push(name);
        }
    }
    d
}

fn points(flat: &[u32]) -> Vec<[f32; 3]> {
    flat.chunks(3).map(|c| [f32::from_bits(c[0]), f32::from_bits(c[1]), f32::from_bits(c[2])]).collect()
}

/// Candidate source meshes: the hull's own `source`, else every convex library mesh of `--prefab`.
fn sources(h: &Value, lib: Option<&(ColliderLibrary, u32)>) -> Vec<Vec<[f32; 3]>> {
    if h.get("source").is_some() {
        return vec![points(&words(&h["source"]))];
    }
    let Some((lib, id)) = lib else { return Vec::new() };
    let mut out: Vec<Vec<[f32; 3]>> = Vec::new();
    for part in lib.prefab(*id).unwrap_or_default() {
        if let PartShape::Mesh { mesh, convex: true } = part.shape {
            let p: Vec<[f32; 3]> = lib.meshes()[mesh as usize].vertices().iter().map(|v| [v.x, v.y, v.z]).collect();
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

fn search_cfgs() -> Vec<ConvexCfg> {
    let mut out = Vec::new();
    for bits in 0u32..128 {
        let flags = (0..7).filter(|i| bits & (1 << i) != 0).fold(0, |f, i| f | 1 << (i + 2));
        for gpu in [0, 1] {
            out.push(ConvexCfg { convex_flags: flags, build_gpu_data: gpu, ..ConvexCfg::default() });
        }
    }
    out
}

/// `w` (PxShapes.Record words) with its convex hull fields (centre/extents, mass information, vertices) from `h`.
fn with_hull(w: &[u32], h: &Hull) -> Vec<u32> {
    let mut out = w[..17].to_vec();
    out.extend(&h.aabb);
    out.extend(&h.mass_info);
    out.push((h.vertices.len() / 3) as u32);
    out.extend(&h.vertices);
    out
}

fn pose(w: &[u32]) -> Pose {
    let f = |i: usize| f32::from_bits(w[i]);
    Pose { q: quat(f(0), f(1), f(2), f(3)), p: v3(f(4), f(5), f(6)) }
}

/// One car's mass port check: "equal" or the differing fields.
fn check_car(car: &Value, cooked: &[(Vec<u32>, Hull)]) -> Result<Vec<&'static str>, String> {
    let shapes: Vec<Vec<u32>> = car["shapes"].as_array().ok_or("no shapes")?.iter().map(words).collect();
    let mut convex = 0;
    let shapes = shapes
        .into_iter()
        .map(|w| {
            if w[0] != 4 {
                return Ok(w);
            }
            convex += 1;
            let (_, h) = cooked.iter().find(|(aabb, _)| aabb[..] == w[17..23]).ok_or("a convex shape with no cooked hull")?;
            Ok(with_hull(&w, h))
        })
        .collect::<Result<Vec<_>, String>>()?;
    if convex == 0 {
        return Err("no convex shape".into());
    }
    let inv = words(&car["inv"]);
    let rec = Body {
        shapes: shapes.into(),
        mass: f32::from_bits(hex(&car["mass"])),
        inv_mass: f32::from_bits(inv[3]),
        inv_inertia: v3(f32::from_bits(inv[0]), f32::from_bits(inv[1]), f32::from_bits(inv[2])),
        cmass: pose(&words(&car["cm"])),
        body2world: pose(&words(&car["b2w"])),
        ..Body::default()
    };
    let mut b = rec.clone();
    b.update_mass_distribution()?;
    let bits3 = |v: rsf_physics::Vec3| vec![v.x.to_bits(), v.y.to_bits(), v.z.to_bits()];
    let q = |p: &Pose| vec![p.q.x.to_bits(), p.q.y.to_bits(), p.q.z.to_bits(), p.q.w.to_bits()];
    let mut d = Vec::new();
    for (name, same) in [
        ("invMass", b.inv_mass.to_bits() == rec.inv_mass.to_bits()),
        ("invInertia", bits3(b.inv_inertia) == bits3(rec.inv_inertia)),
        ("cmass", q(&b.cmass) == q(&rec.cmass) && bits3(b.cmass.p) == bits3(rec.cmass.p)),
        ("mass", b.mass.to_bits() == hex(&car["mass"])),
        ("centerOfMass", bits3(b.cmass.p) == words(&car["centerOfMass"])),
        ("inertiaTensor", bits3(b.inertia()) == words(&car["inertiaTensor"])),
        ("inertiaTensorRotation", q(&b.cmass) == words(&car["inertiaTensorRotation"])),
    ] {
        if !same {
            d.push(name);
        }
    }
    Ok(d)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str| args.iter().position(|a| a == k).map(|i| args[i + 1].clone());
    let path = opt("--hulls").expect("--hulls <convexhulls.json>");
    let dump: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("read --hulls")).expect("parse --hulls");
    let lib = opt("--library").map(|l| {
        let lib = ColliderLibrary::load(std::path::Path::new(&l)).expect("load the library");
        let pool = read_stringpool(&std::fs::read_to_string(opt("--stringpool").expect("--stringpool")).expect("read --stringpool")).expect("stringpool");
        let want = opt("--prefab").expect("--prefab").to_lowercase();
        let id = *pool.iter().find(|(_, p)| p.to_lowercase() == want).expect("--prefab not in the stringpool").0;
        (lib, id)
    });
    let cfgs = if args.iter().any(|a| a == "--search") { search_cfgs() } else { vec![unity_cfg()] };
    let mut world = World::new(&SceneCfg::default()).expect("PhysX world");
    let mut cooked = Vec::new();
    let mut failed = false;
    for (name, h) in dump["hulls"].as_object().expect("hulls") {
        let want = vanilla(h);
        let srcs = sources(h, lib.as_ref());
        let mut best: Option<(Vec<&str>, ConvexCfg, Hull)> = None;
        let mut equal = Vec::new();
        for src in &srcs {
            for cfg in &cfgs {
                let Some(got) = world.cook_convex(src, cfg) else { continue };
                let d = diff(&got, &want);
                if d.is_empty() {
                    equal.push(format!("{:#x}/{}", cfg.convex_flags, cfg.build_gpu_data));
                }
                if best.as_ref().is_none_or(|b| d.len() < b.0.len()) {
                    best = Some((d, *cfg, got));
                }
            }
        }
        match best {
            Some((d, cfg, got)) => {
                let verdict = if d.is_empty() { "equal".to_string() } else { format!("differ {d:?}") };
                println!("hull {name}: {} sources, {verdict} (flags {:#x} gpu {}; {} verts {} polys)", srcs.len(), cfg.convex_flags, cfg.build_gpu_data, got.vertices.len() / 3, got.polygons.len());
                if cfgs.len() > 1 {
                    println!("  equal under {} of {} setups (flags/gpu): {}", equal.len(), cfgs.len() * srcs.len(), equal.join(" "));
                }
                failed |= !d.is_empty();
                cooked.push((want.aabb.clone(), got));
            }
            None => {
                println!("hull {name}: {} sources, none cooked", srcs.len());
                failed = true;
            }
        }
    }
    for car in dump["cars"].as_array().expect("cars") {
        let mods: Vec<String> = car["modules"].as_array().map(|m| m.iter().map(|x| x.to_string()).collect()).unwrap_or_default();
        match check_car(car, &cooked) {
            Ok(d) if d.is_empty() => println!("car {} {}: equal", car["prefab"], mods.join(" ")),
            Ok(d) => {
                println!("car {} {}: differ {d:?}", car["prefab"], mods.join(" "));
                failed = true;
            }
            Err(e) => {
                println!("car {}: {e}", car["prefab"]);
                failed = true;
            }
        }
    }
    std::process::exit(i32::from(failed));
}
