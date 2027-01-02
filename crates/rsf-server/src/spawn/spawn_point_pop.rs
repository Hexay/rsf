//! `ConvarControlledSpawnPointPopulation` (ConvarControlledSpawnPointPopulation.cs): density
//! samples moved onto the population's typed spawn points.

use super::population::Population;
use super::prefabs::PrefabEntry;
use super::{SpawnContext, siding_pop};
use super::quat::Quat;
use crate::math::Vec3;
use crate::truth::spawn_points::SpawnPoint;

const SITE: &str = "ConvarControlledSpawnPointPopulation.GetSpawnPosOverride";

/// port: DensitySpawnPopulation.GetSpawnPosOverride — `SubFill`'s call for `pop`'s prefab `i`: the spawn's pose,
/// the sample's own but for the two subclasses; `None` = `InvalidSpawnPosOverride`.
#[crate::probe::hit]
pub fn spawn_pos_override(ctx: &mut SpawnContext, pop: &Population, i: usize, sampled: (Vec3, Quat)) -> Option<(Vec3, Quat)> {
    if pop.def.is_spawn_point() {
        get_spawn_pos_override(ctx, &pop.spawn_points, &pop.prefabs)
    } else if pop.def.is_rail() {
        siding_pop::get_spawn_pos_override(ctx, pop.cars.get(i).copied().flatten())
    } else {
        Some(sampled)
    }
}

/// port: ConvarControlledSpawnPointPopulation.GetSpawnPosOverride — from a random start, the first
/// point available to a freshly drawn prefab (that draw only feeds the check; the caller spawns its own).
#[crate::probe::hit]
fn get_spawn_pos_override(ctx: &mut SpawnContext, points: &[Option<SpawnPoint>], prefabs: &[PrefabEntry]) -> Option<(Vec3, Quat)> {
    if points.is_empty() {
        return None;
    }
    let n = points.len() as i32;
    ctx.rng.site(SITE);
    let mut num = ctx.rng.range_i(0, n);
    for _ in 0..n {
        num = if num + 1 >= n { 0 } else { num + 1 };
        ctx.rng.site(SITE);
        let prefab = prefabs.get(ctx.rng.range_i(0, prefabs.len() as i32) as usize).map(|p| p.id);
        if let (Some(p), Some(prefab)) = (&points[num as usize], prefab)
            && ctx.world.spawn_point_available(p, prefab, ctx.handler.bounds_check_mask)
        {
            return Some(location(ctx, p));
        }
    }
    None
}

/// port: GenericSpawnPoint.GetLocation — TODO(exact): a `RadialSpawnPoint`'s own (no population lists one on 26139947).
#[crate::probe::hit]
fn location(ctx: &mut SpawnContext, p: &SpawnPoint) -> (Vec3, Quat) {
    let mut pos: Vec3 = p.position.into();
    let mut rot = Quat { x: p.rotation.x, y: p.rotation.y, z: p.rotation.z, w: p.rotation.w };
    if p.random_rot {
        ctx.rng.site("GenericSpawnPoint.GetRandomRotation");
        let steps = crate::math::mathf::floor_to_int(360.0 / p.random_rot_snap_degrees);
        let k = ctx.rng.range_i(0, steps);
        rot = rot * Quat::euler(Vec3::new(0.0, k as f32 * p.random_rot_snap_degrees, 0.0));
    }
    if p.drop_to_ground {
        ctx.world.drop_to_ground(&mut pos, &mut rot);
    }
    (pos, rot)
}
