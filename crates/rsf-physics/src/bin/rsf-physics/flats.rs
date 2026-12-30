//! `flats`: the dry squares of `--side` m (default 60) within `--radius` m of `--at x,z` with the least height
//! spread (4 m samples, 10 m grid) and no Prevent_Building volume: room for a scene with vehicles.

use rsf_physics::PhysicsWorld;

use crate::coast::{clear_of_monuments, pair};
use crate::{flag, load_library, load_map, required};

pub fn run(argv: &[String]) -> Result<(), String> {
    let map = load_map(&required(argv, "--map")?)?;
    let library = load_library(&required(argv, "--library")?)?;
    let (world, _) = PhysicsWorld::from_map(&map, &library)?;
    let (x, z) = pair(&required(argv, "--at")?)?;
    let number = |name: &str, or: f32| flag(argv, name).and_then(|s| s.parse().ok()).unwrap_or(or);
    let (n, half) = ((number("--radius", 600.0) / 10.0) as i32, (number("--side", 60.0) / 8.0) as i32);
    let spread = |cx: f32, cz: f32| {
        let heights = (-half..=half).flat_map(|i| (-half..=half).map(move |j| (cx + i as f32 * 4.0, cz + j as f32 * 4.0))).map(|(px, pz)| world.terrain_height(px, pz));
        heights.fold((f32::MAX, f32::MIN), |(lo, hi), h| (lo.min(h), hi.max(h)))
    };
    let mut spots: Vec<_> = (-n..=n)
        .flat_map(|i| (-n..=n).map(move |j| (x + i as f32 * 10.0, z + j as f32 * 10.0)))
        .map(|(cx, cz)| (spread(cx, cz), cx, cz))
        .filter(|((lo, _), ..)| *lo > 1.0)
        .collect();
    spots.sort_by(|((a, b), ..), ((c, d), ..)| (b - a).total_cmp(&(d - c)));
    let clear = number("--side", 60.0) / 2.0;
    for ((lo, hi), cx, cz) in spots.iter().filter(|&&(_, cx, cz)| clear_of_monuments(&world, cx, cz, clear)).take(number("--count", 10.0) as usize) {
        println!("{cx} {cz}: height {lo:.1} to {hi:.1}");
    }
    Ok(())
}
