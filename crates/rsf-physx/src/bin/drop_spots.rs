//! `drop-spots [--map M] [--library L]`: candidate `world@x,z` grounds for DropOracle on dry land:
//! bare terrain (flat and sloped, no placement within 6 m) and the top of a lone mesh placement.

use rsf_physics::{ColliderRef, Geom, QueryFilter, Volume, v3};
use rsf_physx::statics::WorldSrc;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, d: &str| args.iter().position(|a| a == k).map_or(d.to_string(), |i| args[i + 1].clone());
    let src = WorldSrc::load(
        &opt("--map", "out/m2-26139947/proceduralmap.1000.12345.289.map"),
        &opt("--library", "out/physics/26139947/colliders.bin"),
    )
    .expect("load the world");
    let all = QueryFilter::mask(!0);
    let (mut flat, mut slope, mut mesh) = (Vec::new(), Vec::new(), Vec::new());
    for zi in -45..45 {
        for xi in -45..45 {
            let (x, z) = (xi as f32 * 10.0 + 3.0, zi as f32 * 10.0 + 7.0);
            let Some(h) = src.physics.raycast(v3(x, 1000.0, z), v3(0.0, -1.0, 0.0), 2000.0, &all) else { continue };
            if h.point.y < 5.0 {
                continue;
            }
            let mut near = Vec::new();
            src.physics.overlap(&Volume::Sphere { center: h.point, radius: 6.0 }, &all, &mut near);
            let statics: Vec<u32> = near.iter().filter_map(|r| if let ColliderRef::Static(i) = r { Some(*i) } else { None }).collect();
            let deg = h.normal.y.clamp(-1.0, 1.0).acos().to_degrees();
            match h.collider {
                ColliderRef::Terrain if statics.is_empty() && deg < 3.0 => flat.push((x, z, deg)),
                ColliderRef::Terrain if statics.is_empty() && (15.0..25.0).contains(&deg) => slope.push((x, z, deg)),
                ColliderRef::Static(i) if statics == [i] && deg < 20.0 => {
                    if let Some(Geom::Mesh { mesh: m, convex: false, .. }) = src.physics.static_collider(i).map(|c| &c.geom) {
                        mesh.push((x, z, deg, i, m.vertices().len()));
                    }
                }
                _ => {}
            }
        }
    }
    println!("flat terrain {}: {:?}", flat.len(), &flat[..flat.len().min(5)]);
    println!("sloped terrain {}: {:?}", slope.len(), &slope[..slope.len().min(5)]);
    println!("lone mesh tops {}: {:?}", mesh.len(), &mesh[..mesh.len().min(8)]);
}
