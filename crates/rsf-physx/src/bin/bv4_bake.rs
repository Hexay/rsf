//! `bv4-bake [--library L] [--out P]`: cook every library mesh through PhysX 4.1.2 as Unity does
//! and write their BV4 trees to the sidecar `ColliderLibrary::load` attaches (default: beside the
//! library, `<library>.bv4`). Mesh sweeps replay PhysX's traversal order from it (`mesh::bv4`).

use rsf_physics::library::ColliderLibrary;
use rsf_physics::mesh::bv4::{mesh_hash, write_sidecar};
use rsf_physx::statics::LIBRARY;
use rsf_physx::{SceneCfg, World};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, d: &str| args.iter().position(|a| a == k).map_or(d.to_string(), |i| args[i + 1].clone());
    let library = std::path::PathBuf::from(opt("--library", LIBRARY));
    let out = args.iter().position(|a| a == "--out").map_or_else(|| ColliderLibrary::bv4_path(&library), |i| args[i + 1].clone().into());
    let lib = ColliderLibrary::load(&library).expect("load the library");
    let mut world = World::new(&SceneCfg::default()).expect("PhysX world");
    let (mut cooked, mut tris, mut nodes) = (0usize, 0usize, 0usize);
    let entries: Vec<_> = lib
        .meshes()
        .iter()
        .map(|m| {
            let b = world.cook_bv4(m);
            if let Some(b) = &b {
                (cooked, tris, nodes) = (cooked + 1, tris + b.triangles.len(), nodes + b.nodes.len() / 16);
            }
            (mesh_hash(m), b)
        })
        .collect();
    let bytes = write_sidecar(&entries);
    // Replays map the sidecar: replace it by rename, never rewrite it (PHYSICS.md § Installing a bake).
    let tmp = out.with_extension(format!("bv4.tmp{}", std::process::id()));
    std::fs::write(&tmp, &bytes).expect("write the sidecar");
    std::fs::rename(&tmp, &out).expect("install the sidecar");
    println!("{}: {cooked}/{} meshes cooked, {tris} triangles, {nodes} nodes, {} MB", out.display(), entries.len(), bytes.len() >> 20);
}
