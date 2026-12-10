//! Where a new player appears.

use super::HeightMap;
use crate::math::Vec3;

/// Minimum terrain height for a spawn: above `env.oceanlevel` (0) with a margin.
const MIN_LAND: f32 = 1.0;
const SEARCH_STEP: f32 = 8.0;

/// port: ServerMgr.FindSpawnPoint — M1 subset: no SpawnHandler, spawn-point tags or game modes
/// yet (TODO), so it walks square rings out from `hint` to the first dry land and stands on the
/// terrain, as vanilla's final down-raycast does. Falls back to the hint on the terrain.
#[crate::probe::hit]
pub fn find_spawn_point(height: &HeightMap, hint: (f32, f32)) -> Vec3 {
    let half = height.size() * 0.5;
    let at = |x: f32, z: f32| Vec3::new(x, height.height(x, z), z);
    let rings = crate::math::cast::f32_i32(height.size() / SEARCH_STEP);
    for r in 0..=rings {
        for (dx, dz) in ring(r) {
            let x = hint.0 + dx as f32 * SEARCH_STEP;
            let z = hint.1 + dz as f32 * SEARCH_STEP;
            if x.abs() > half || z.abs() > half {
                continue;
            }
            let p = at(x, z);
            if p.y > MIN_LAND {
                return p;
            }
        }
    }
    at(hint.0, hint.1)
}

/// The cells at Chebyshev distance `r`, in a fixed order.
fn ring(r: i32) -> impl Iterator<Item = (i32, i32)> {
    (-r..=r)
        .flat_map(move |dz| (-r..=r).map(move |dx| (dx, dz)))
        .filter(move |&(dx, dz)| dx.abs().max(dz.abs()) == r)
}
