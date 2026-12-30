//! `coast`: sea-floor spots (ground ≤ −1 m, 2 m grid) nearest `--at x,z` with dry ground (> 0.5 m)
//! `--dry` m away (default 6: the bot's `wet` rule) and no Prevent_Building volume within `--clear`
//! m of that dry spot (eye heights 0–3 m): where a wire or hose at the coast is not refused by a
//! monument. With none, a sample of the volumes the candidates hit.

use rsf_physics::{PhysicsWorld, Volume, v3};

use crate::{flag, load_library, load_map, required};

pub fn pair(s: &str) -> Result<(f32, f32), String> {
    let v: Vec<f32> = s.split(',').filter_map(|c| c.trim().parse().ok()).collect();
    match v.as_slice() {
        [x, z] => Ok((*x, *z)),
        _ => Err(format!("expected x,z, got {s}")),
    }
}

pub fn clear_of_monuments(world: &PhysicsWorld, x: f32, z: f32, clear: f32) -> bool {
    let n = (clear / 2.0) as i32;
    (-n..=n).flat_map(|i| (-n..=n).map(move |j| (x + i as f32 * 2.0, z + j as f32 * 2.0))).all(|(px, pz)| {
        let g = world.terrain_height(px, pz).max(0.0);
        (0..=3).all(|h| world.prevent_building(&Volume::Sphere { center: v3(px, g + h as f32, pz), radius: 1.5 }).is_empty())
    })
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let map = load_map(&required(argv, "--map")?)?;
    let library = load_library(&required(argv, "--library")?)?;
    let (world, _) = PhysicsWorld::from_map(&map, &library)?;
    let (x, z) = pair(&required(argv, "--at")?)?;
    let radius: f32 = flag(argv, "--radius").and_then(|s| s.parse().ok()).unwrap_or(600.0);
    let clear: f32 = flag(argv, "--clear").and_then(|s| s.parse().ok()).unwrap_or(16.0);
    let count: usize = flag(argv, "--count").and_then(|s| s.parse().ok()).unwrap_or(5);
    let n = (radius / 2.0) as i32;
    let mut spots: Vec<(f32, f32)> = (-n..=n).flat_map(|i| (-n..=n).map(move |j| (x + i as f32 * 2.0, z + j as f32 * 2.0))).collect();
    spots.sort_by(|a, b| (a.0 - x).hypot(a.1 - z).total_cmp(&(b.0 - x).hypot(b.1 - z)));
    let reach: f32 = flag(argv, "--dry").and_then(|s| s.parse().ok()).unwrap_or(6.0);
    let dry = |wx: f32, wz: f32| {
        (0..8).map(|k| (k as f32 * 45f32).to_radians()).map(|a| (wx + reach * a.sin(), wz + reach * a.cos())).find(|&(dx, dz)| world.terrain_height(dx, dz) > 0.5)
    };
    let coast: Vec<_> = spots.into_iter().filter(|&(wx, wz)| world.terrain_height(wx, wz) <= -1.0).filter_map(|(wx, wz)| Some(((wx, wz), dry(wx, wz)?))).collect();
    let found: Vec<_> = coast.iter().filter(|(_, (dx, dz))| clear_of_monuments(&world, *dx, *dz, clear)).take(count).collect();
    for ((wx, wz), (dx, dz)) in &found {
        println!("sea {wx} {wz} dry {dx} {dz} dist {:.0}", (wx - x).hypot(wz - z));
    }
    if found.is_empty() {
        println!("none of {} coast spots is clear", coast.len());
        for (_, (dx, dz)) in coast.iter().step_by(300) {
            let g = world.terrain_height(*dx, *dz).max(0.0);
            println!("  {dx} {dz}: {:?}", world.prevent_building(&Volume::Sphere { center: v3(*dx, g, *dz), radius: 1.5 }));
        }
    }
    Ok(())
}
