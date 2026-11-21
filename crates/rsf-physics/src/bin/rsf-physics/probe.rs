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

/// `--cast "ox oy oz dx dy dz radius max mask"` (f32 bits in hex, mask hex): one `Physics.SphereCast`.
fn cast(argv: &[String], spec: &str) -> Result<(), String> {
    let n: Vec<u32> = spec.split_whitespace().map(|w| u32::from_str_radix(w.trim_start_matches("0x"), 16)).collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    let [ox, oy, oz, dx, dy, dz, r, max, mask] = n[..] else { return Err("--cast takes 9 hex words".into()) };
    let f = f32::from_bits;
    let map = load_map(&required(argv, "--map")?)?;
    let library = load_library(&required(argv, "--library")?)?;
    let (mut world, _) = PhysicsWorld::from_map(&map, &library)?;
    crate::load_tree(argv, &mut world)?;
    let mut dir = v3(f(dx), f(dy), f(dz));
    if argv.iter().any(|a| a == "--ray") {
        dir = rsf_physics::math::unity::normalized_managed(dir);
    }
    let (hit, visits) = world.spherecast_traced(v3(f(ox), f(oy), f(oz)), dir, f(r), f(max), &QueryFilter::mask(mask as i32));
    for (c, reach, t) in visits {
        println!("visit {c:?} reach {reach} ({:08x}) hit {t} ({:08x})", reach.to_bits(), t.to_bits());
    }
    let b = |x: f32| format!("{:08x}", x.to_bits());
    match hit {
        Some(h) => println!(
            "{} ({}) point {} {} {} normal {} {} {} layer {} {:?}",
            b(h.distance), h.distance, b(h.point.x), b(h.point.y), b(h.point.z), b(h.normal.x), b(h.normal.y), b(h.normal.z), h.layer, h.collider
        ),
        None => println!("miss"),
    }
    Ok(())
}

/// `--batch <probes.bin>`: every probe (`sample`'s layout) as `PhysicsOracle` casts it,
/// `Physics.SphereCast(new Ray(…))` (the ray normalises once more); per hit on a library capsule
/// its PhysX segment (centre, half, radius), hex, to compare with the oracle's `.caps` lines.
fn batch(argv: &[String], path: &str) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let map = load_map(&required(argv, "--map")?)?;
    let library = load_library(&required(argv, "--library")?)?;
    let (world, _) = PhysicsWorld::from_map(&map, &library)?;
    let b = |x: f32| format!("{:08x}", x.to_bits());
    let h = |v: rsf_physics::Vec3| format!("{} {} {}", b(v.x), b(v.y), b(v.z));
    for (i, p) in bytes.as_chunks::<36>().0.iter().enumerate() {
        let f = |k: usize| f32::from_le_bytes(p[k * 4..k * 4 + 4].try_into().unwrap_or_default());
        let mask = i32::from_le_bytes(p[32..36].try_into().unwrap_or_default());
        let dir = rsf_physics::math::unity::normalized_managed(v3(f(3), f(4), f(5)));
        let Some(hit) = world.spherecast(v3(f(0), f(1), f(2)), dir, f(7), f(6), &QueryFilter::mask(mask)) else { continue };
        let seg = match hit.collider {
            rsf_physics::ColliderRef::Static(s) => match world.statics()[s as usize].geom {
                rsf_physics::Geom::Capsule { radius, physx: Some(seg), .. } => format!(" seg {} {} {}", h(seg.center), h(seg.half), b(radius)),
                _ => String::new(),
            },
            _ => String::new(),
        };
        println!("{i} {}{seg}", b(hit.distance));
    }
    Ok(())
}

pub(crate) fn run(argv: &[String]) -> Result<(), String> {
    if let Some(spec) = flag(argv, "--cast") {
        return cast(argv, &spec);
    }
    if let Some(path) = flag(argv, "--batch") {
        return batch(argv, &path);
    }
    let from = vec3(argv, "--from")?;
    let dir = vec3(argv, "--dir")?;
    let len: f32 = flag(argv, "--len").and_then(|s| s.parse().ok()).unwrap_or(10.0);
    let mask: i32 = flag(argv, "--mask").and_then(|s| s.parse().ok()).unwrap_or(-1);
    let map = load_map(&required(argv, "--map")?)?;
    let library = load_library(&required(argv, "--library")?)?;
    let (world, _) = PhysicsWorld::from_map(&map, &library)?;
    let to = from + dir * (len / dir.length());
    println!("terrain height at start {:.3}, at end {:.3}", world.terrain_height(from.x, from.z), world.terrain_height(to.x, to.z));
    if argv.iter().any(|a| a == "--inside") {
        // AntiHack.IsInsideMesh's legacy ray: World layer, back faces, 50 m up
        let up = v3(0.0, 1.0, 0.0);
        let hit = world.raycast_backfaces(from, up, 50.0, &QueryFilter::mask(65_536));
        println!("inside mesh {} (hit {:?})", hit.is_some_and(|h| up.dot(h.normal) > 0.0), hit.map(|h| (h.distance, h.normal)));
    }
    let ignored = |p| world.terrain_ignored(p, 0.01);
    println!("terrain ignored at start {}, at end {} ({} volumes)", ignored(from), ignored(to), world.terrain_ignore_count());
    let mut hits = Vec::new();
    world.raycast_all(from, dir, len, &QueryFilter::mask(mask), &mut hits);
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
fn placement_of(map: &rsf_map::Map, library: &rsf_physics::library::ColliderLibrary, i: usize) -> Option<(u32, usize)> {
    let mut end = 0;
    map.world.prefabs.iter().enumerate().find_map(|(k, p)| {
        end += library.prefab(p.id).map_or(0, <[_]>::len);
        (i < end).then_some((p.id, k))
    })
}

/// The map's placements within `r` m (horizontally) of `at`: prefab, position, baked parts and
/// terrain-ignore volumes; names with `--stringpool`.
fn near(argv: &[String], map: &rsf_map::Map, library: &rsf_physics::library::ColliderLibrary, at: rsf_physics::Vec3, r: f32) -> Result<(), String> {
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
