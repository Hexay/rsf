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
    // `--entity id@x,y,z@ex,ey,ez`: an entity's colliders as dynamics, owner = 1 + part index.
    if let Some(spec) = flag(argv, "--entity") {
        let f: Vec<&str> = spec.split('@').collect();
        let [id, pos, euler] = f.as_slice() else { return Err("--entity id@x,y,z@ex,ey,ez".into()) };
        let id: u32 = id.parse().map_err(|_| "--entity id")?;
        let p: Vec<f32> = pos.split(',').filter_map(|c| c.parse().ok()).collect();
        let e: Vec<f32> = euler.split(',').filter_map(|c| c.parse().ok()).collect();
        let [ex, ey, ez] = e[..] else { return Err("--entity euler: ex,ey,ez".into()) };
        let rot = rsf_physics::math::unity::euler(ex, ey, ez);
        let mut placed = Vec::new();
        library.instantiate(id, v3(p[0], p[1], p[2]), rot, v3(1.0, 1.0, 1.0), 0, &mut placed);
        for (i, mut c) in placed.into_iter().enumerate() {
            c.owner = i as u64 + 1;
            world.add_dynamic(c);
        }
    }
    let to = from + dir * (len / dir.length());
    println!("terrain height at start {:.3}, at end {:.3}", world.terrain_height(from.x, from.z), world.terrain_height(to.x, to.z));
    let ignored = |p| world.terrain_ignored(p, 0.01);
    println!("terrain ignored at start {}, at end {} ({} volumes)", ignored(from), ignored(to), world.terrain_ignore_count());
    let mut hits = Vec::new();
    match flag(argv, "--sphere").and_then(|s| s.parse::<f32>().ok()) {
        Some(r) => world.spherecast_all(from, dir, r, len, &QueryFilter::mask(mask), &mut hits),
        None => world.raycast_all(from, dir, len, &QueryFilter::mask(mask), &mut hits),
    }
    hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    let names = stringpool(argv)?;
    for h in hits {
        let placed = match h.collider {
            rsf_physics::ColliderRef::Static(i) => placement_of(&map, &library, i as usize)
                .map(|(id, k)| format!("  placement #{k} {}", names.get(&id).map_or("?", String::as_str))),
            _ => None,
        };
        println!(
            "{:7.3} m  layer {:2}  owner {}  at ({:.3}, {:.3}, {:.3})  {:?}{}",
            h.distance, h.layer, h.owner, h.point.x, h.point.y, h.point.z, h.collider,
            placed.unwrap_or_default()
        );
    }
    if let Some(r) = flag(argv, "--near").and_then(|s| s.parse::<f32>().ok()) {
        near(argv, &map, &library, from, r)?;
    }
    Ok(())
}

fn stringpool(argv: &[String]) -> Result<std::collections::HashMap<u32, String>, String> {
    Ok(match flag(argv, "--stringpool") {
        Some(p) => rsf_physics::library::read_stringpool(&std::fs::read_to_string(&p).map_err(|e| format!("{p}: {e}"))?)
            .map_err(|e| e.to_string())?,
        None => Default::default(),
    })
}

/// The placement (prefab id, map index) whose colliders hold static `i`: `from_map` appends each
/// placement's parts in map order.
fn placement_of(map: &rustmap_format::Map, library: &rsf_physics::library::ColliderLibrary, i: usize) -> Option<(u32, usize)> {
    let mut end = 0;
    map.world.prefabs.iter().enumerate().find_map(|(k, p)| {
        end += library.prefab(p.id).map_or(0, <[_]>::len);
        (i < end).then_some((p.id, k))
    })
}

/// The map's placements within `r` m (horizontally) of `at`: prefab, position, baked parts and
/// terrain-ignore volumes; names with `--stringpool`.
fn near(argv: &[String], map: &rustmap_format::Map, library: &rsf_physics::library::ColliderLibrary, at: rsf_physics::Vec3, r: f32) -> Result<(), String> {
    let names = stringpool(argv)?;
    for p in &map.world.prefabs {
        let (dx, dz) = (p.position.x - at.x, p.position.z - at.z);
        if dx * dx + dz * dz > r * r {
            continue;
        }
        let parts = library.prefab(p.id).map_or(0, <[_]>::len);
        let name = names.get(&p.id).map_or("?", String::as_str);
        println!(
            "  {:>10} ({:.2}, {:.2}, {:.2})  parts {parts}  ignores {}  {name}",
            p.id, p.position.x, p.position.y, p.position.z, library.ignores(p.id).len()
        );
    }
    Ok(())
}
