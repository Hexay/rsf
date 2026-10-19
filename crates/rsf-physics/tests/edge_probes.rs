//! Writes `edge-probes.bin`: short rays ending `GAPS` before scaled static meshes, for
//! `tools/physics-oracle.ps1` then `rsf-physics compare` (the `maxDistance` rule, docs/physics/PHYSICS.md).
//! `cargo test -p rsf-physics --test edge_probes -- --ignored --nocapture`
#![allow(clippy::unwrap_used)]

use rsf_physics::shape::Geom;
use rsf_physics::{ColliderRef, PhysicsWorld, QueryFilter, Vec3, v3};

const OUT: &str = "../../out/physics/25675327/edge-probes.bin";
const GAPS: [f32; 6] = [0.0001, 0.0003, 0.0006, 0.0009, 0.0012, 0.002];
const LEN: f32 = 4e-5;

#[test]
#[ignore]
fn write_edge_probes() {
    let lib = rsf_physics::library::ColliderLibrary::load(std::path::Path::new(
        "../../out/physics/25675327/colliders.bin",
    ))
    .unwrap();
    let map = rustmap_format::parse(
        &std::fs::read("../../out/maps/proceduralmap.1000.12345.289.map").unwrap(),
    )
    .unwrap();
    let (world, _) = PhysicsWorld::from_map(&map, &lib).unwrap();
    let probes = std::fs::read("../../out/physics/25675327/probes.bin").unwrap();
    let f = |c: &[u8], k: usize| f32::from_le_bytes(c[k * 4..k * 4 + 4].try_into().unwrap());
    let mut out = Vec::new();
    let mut picked = 0;
    let mut ours = [0usize; GAPS.len()];
    for c in probes.as_chunks::<36>().0 {
        let (o, d, max, radius) = (v3(f(c, 0), f(c, 1), f(c, 2)), v3(f(c, 3), f(c, 4), f(c, 5)), f(c, 6), f(c, 7));
        let mask = i32::from_le_bytes(c[32..36].try_into().unwrap());
        if radius > 0.0 {
            continue;
        }
        let filter = QueryFilter::mask(mask);
        let Some(h) = world.raycast(o, d, max, &filter) else { continue };
        let ColliderRef::Static(i) = h.collider else { continue };
        let Some(col) = world.static_collider(i) else { continue };
        let Geom::Mesh { scale, convex: false, .. } = col.geom else { continue };
        if scale == Vec3::ONE || picked >= 200 {
            continue;
        }
        picked += 1;
        for (k, g) in GAPS.iter().enumerate() {
            let origin = h.point - d * (g + LEN);
            ours[k] += usize::from(world.raycast(origin, d, LEN, &filter).is_some());
            for x in [origin.x, origin.y, origin.z, d.x, d.y, d.z, LEN, 0.0] {
                out.extend_from_slice(&x.to_le_bytes());
            }
            out.extend_from_slice(&mask.to_le_bytes());
        }
    }
    std::fs::write(OUT, out).unwrap();
    println!("{picked} surfaces x gaps {GAPS:?}; our hits per gap {ours:?}");
}
