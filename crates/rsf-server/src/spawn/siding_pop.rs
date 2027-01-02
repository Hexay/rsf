//! `ConvarControlledSpawnPopulationRail`: train cars on the overground sidings
//! (`TrainTrackSpline.SidingSplines`), an engine for every siding without one.

use super::population::{Population, SpawnDecision, TrySpawn};
use super::{Quat, SpawnContext};
use crate::math::Vec3;

const MIN_MARGIN: f32 = 75.0;
const MIN_LENGTH: f32 = 80.0;
const SPLINE_SAMPLE_ATTEMPTS: usize = 20;
const UP: Vec3 = Vec3 { x: 0.0, y: 1.0, z: 0.0 };

/// What the population reads off a prefab's `TrainCar`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Car {
    /// `CarType` is Engine (else Wagon).
    pub engine: bool,
    /// `bounds.extents.Max()`
    pub radius: f32,
}

/// One of `SidingSplines`, as it is now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Siding {
    pub length: f32,
    /// `HasAnyUsersOfType(Engine)`
    pub has_engine: bool,
}

/// port: ConvarControlledSpawnPopulationRail.GetSpawnPosOverride — an engine goes to the first siding
/// without one; anything else, and an engine when all have one, to a random siding at each try.
#[crate::probe::hit]
pub fn get_spawn_pos_override(ctx: &mut SpawnContext, car: Option<Car>) -> Option<(Vec3, Quat)> {
    let sidings = ctx.world.sidings();
    let car = car.filter(|_| !sidings.is_empty())?;
    let without = sidings.iter().position(|s| car.engine && !s.has_engine);
    (0..SPLINE_SAMPLE_ATTEMPTS).find_map(|_| {
        let i = without.unwrap_or_else(|| {
            ctx.rng.site("ConvarControlledSpawnPopulationRail.GetSpawnPosOverride");
            ctx.rng.range_i(0, sidings.len() as i32) as usize
        });
        random_point(ctx, i, sidings[i].length, car)
    })
}

impl Population {
    /// port: ConvarControlledSpawnPopulationRail.SubFill — the density fill, then an engine for each
    /// siding without one. Gotcha: vanilla draws an index among the engines and takes it from all prefabs.
    #[crate::probe::hit]
    pub fn rail_sub_fill(&mut self, ctx: &mut SpawnContext, num_to_fill: i32, initial: bool, try_spawn: &mut TrySpawn) -> Vec<SpawnDecision> {
        let mut out = self.sub_fill(ctx, num_to_fill, initial, try_spawn);
        let engines = self.cars.iter().flatten().filter(|c| c.engine).count() as i32;
        for i in 0..ctx.world.sidings().len() {
            // read again at each siding: the spawn before may stand on this one
            let siding = ctx.world.sidings()[i];
            if siding.has_engine {
                continue;
            }
            ctx.rng.site("ConvarControlledSpawnPopulationRail.SubFill");
            let prefab = ctx.rng.range_i(0, engines) as usize;
            let Some(car) = self.cars.get(prefab).copied().flatten() else { continue };
            let Some((position, rotation)) = (0..SPLINE_SAMPLE_ATTEMPTS).find_map(|_| random_point(ctx, i, siding.length, car)) else { continue };
            let decision = SpawnDecision { population: self.index, prefab_id: self.prefabs[prefab].id, position, rotation };
            if try_spawn(&decision) {
                self.distribution.add_instance(decision.prefab_id, position);
                out.push(decision);
            }
        }
        out
    }
}

/// port: ConvarControlledSpawnPopulationRail.TryGetRandomPointOnSpline — the colliders it finds are
/// never part of `trainCar`, which is the prefab.
#[crate::probe::hit]
pub fn random_point(ctx: &mut SpawnContext, siding: usize, length: f32, car: Car) -> Option<(Vec3, Quat)> {
    if length < MIN_LENGTH {
        return None;
    }
    ctx.rng.site("ConvarControlledSpawnPopulationRail.TryGetRandomPointOnSpline");
    let distance = ctx.rng.range_f(MIN_MARGIN, length - MIN_MARGIN);
    let (p, tangent) = ctx.world.siding_point(siding, distance);
    let pos = Vec3::new(p.x, p.y + 0.5, p.z);
    (!ctx.world.vehicle_in_sphere(pos, car.radius)).then(|| (pos, Quat::look_rotation(tangent, UP)))
}
