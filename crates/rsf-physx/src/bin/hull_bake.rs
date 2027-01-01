//! `hull-bake --install <server> [--library L] [--out P]`: every convex mesh's hull as vanilla holds it, to the sidecar
//! `ColliderLibrary::load` takes them from (default: `<library>.hull`): the one the install ships cooked, else the mesh
//! cooked through PhysX 4.1.2 as Unity does. Prints how the shipped hulls differ from our cooking of their meshes, and
//! the meshes of one content whose hulls differ (the sidecar holds the first shipped one).

use std::collections::BTreeMap;
use std::path::PathBuf;

use rsf_physics::library::hulls::{CookedHull, CookedHulls, encode};
use rsf_physics::library::{ColliderLibrary, shipped_hulls};
use rsf_physics::mesh::bv4::mesh_hash;
use rsf_physics::mesh::hull::Plane;
use rsf_physics::{Vec3, v3};
use rsf_physx::convex::{ConvexCfg, Hull};
use rsf_physx::statics::LIBRARY;
use rsf_physx::{SceneCfg, World};

fn sidecar(h: &Hull) -> CookedHull {
    let f = f32::from_bits;
    CookedHull {
        planes: h.polygons.iter().map(|p| Plane { n: v3(f(p[0]), f(p[1]), f(p[2])), d: f(p[3]) }).collect(),
        polygons: h.polygons.iter().map(|p| p[4]).collect(),
        vertices: h.vertices.chunks(3).map(|v| v3(f(v[0]), f(v[1]), f(v[2]))).collect(),
        index: h.index.clone(),
        extents: Some(v3(f(h.internal[1]), f(h.internal[2]), f(h.internal[3]))),
        tables: h.tables.clone(),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str| args.iter().position(|a| a == k).map(|i| PathBuf::from(&args[i + 1]));
    let install = opt("--install").expect("--install <server>");
    let library = opt("--library").unwrap_or_else(|| LIBRARY.into());
    let out = opt("--out").unwrap_or_else(|| ColliderLibrary::hulls_path(&library));
    let lib = ColliderLibrary::load(&library).expect("load the library");
    let streams = shipped_hulls(&install).expect("read the bundles");
    let mut world = World::new(&SceneCfg::default()).expect("PhysX world");
    let (mut hulls, meshes) = (CookedHulls::new(), lib.convex_meshes());
    let (mut shipped, mut apart) = (0, BTreeMap::<&str, usize>::new());
    for m in &meshes {
        let hash = mesh_hash(m);
        if hulls.contains_key(&hash) {
            continue;
        }
        let points: Vec<[f32; 3]> = m.vertices().iter().map(|v| [v.x, v.y, v.z]).collect();
        let cooked = world.cook_convex(&points, &ConvexCfg::default());
        let given = streams.get(&hash).map_or(&[][..], Vec::as_slice);
        let first = given.iter().flatten().next().map(|s| world.load_convex(s).expect("PhysX refuses a shipped hull"));
        let held = |h: Option<&Hull>| h.map_or_else(|| CookedHull { extents: Some(Vec3::ZERO), ..CookedHull::default() }, sidecar);
        let used = held(first.as_ref().or(cooked.as_ref()));
        for other in given {
            let other = other.as_ref().map_or_else(|| cooked.clone(), |s| world.load_convex(s));
            if held(other.as_ref()) != used {
                println!("mesh {hash:016x}: one content, two hulls");
            }
        }
        if let Some(h) = &first {
            shipped += 1;
            for field in cooked.as_ref().map_or(vec!["not cooked by us"], |c| h.diff(c)) {
                *apart.entry(field).or_default() += 1;
            }
        }
        // empty for a mesh PhysX refuses to cook: no ray hits it
        hulls.insert(hash, used);
    }
    let refused = hulls.values().filter(|h| h.planes.is_empty()).count();
    let bytes = encode(&lib.build, &hulls);
    let tmp = out.with_extension(format!("hull.tmp{}", std::process::id()));
    std::fs::write(&tmp, &bytes).expect("write the sidecar");
    std::fs::rename(&tmp, &out).expect("install the sidecar");
    let big = hulls.values().filter(|h| h.tables.is_some()).count();
    println!("{}: {} convex meshes, {} distinct, {big} with hill-climbing tables, {refused} PhysX refuses, {} bytes", out.display(), meshes.len(), hulls.len(), bytes.len());
    println!("{shipped} shipped cooked; fields differing from our cooking, in how many: {apart:?}");
}
