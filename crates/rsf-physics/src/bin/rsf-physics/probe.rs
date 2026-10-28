//! `probe`: every static-world hit of one ray, nearest first, and the terrain heights at its
//! start and end — what a server cast at that spot can see before any entity is spawned.

use rsf_physics::{PhysicsWorld, QueryFilter, v3};

use crate::{flag, load_library, load_map, required};

fn vec3(argv: &[String], name: &str) -> Result<rsf_physics::Vec3, String> {
    let s = required(argv, name)?;
    let v: Vec<f32> = s.split(',').filter_map(|c| c.trim().parse().ok()).collect();
    match v.as_slice() {
        [x, y, z] => Ok(v3(*x, *y, *z)),
        _ => Err(format!("{name}: expected x,y,z, got {s}")),
    }
}

pub(crate) fn run(argv: &[String]) -> Result<(), String> {
    let from = vec3(argv, "--from")?;
    let dir = vec3(argv, "--dir")?;
    let len: f32 = flag(argv, "--len").and_then(|s| s.parse().ok()).unwrap_or(10.0);
    let mask: i32 = flag(argv, "--mask").and_then(|s| s.parse().ok()).unwrap_or(-1);
    let map = load_map(&required(argv, "--map")?)?;
    let library = load_library(&required(argv, "--library")?)?;
    let (world, _) = PhysicsWorld::from_map(&map, &library)?;
    let to = from + dir * (len / dir.length());
    println!("terrain height at start {:.3}, at end {:.3}", world.terrain_height(from.x, from.z), world.terrain_height(to.x, to.z));
    let mut hits = Vec::new();
    world.raycast_all(from, dir, len, &QueryFilter::mask(mask), &mut hits);
    hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    for h in hits {
        println!(
            "{:7.3} m  layer {:2}  owner {}  at ({:.3}, {:.3}, {:.3})  {:?}",
            h.distance, h.layer, h.owner, h.point.x, h.point.y, h.point.z, h.collider
        );
    }
    Ok(())
}
