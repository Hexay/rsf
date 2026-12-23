//! `TimedExplosive.Explode`'s effects: under water its own, else the explosion's; over deep enough
//! water also one on the surface.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::explosion_normal;
use crate::entity::bounds::rotation_of;
use crate::item_physics::live_water::water_info;
use crate::truth::weapon::ExplosiveFields;
use crate::weapons::effects::run_broadcast;
use crate::world::water_level_port::WaterInfo;

/// `Explode`'s effect part, at the explosive's `pos`.
/// TODO(exact): `explodeOnContact`'s `predictedThrower` as the source connection.
pub fn run(world: &mut World, e: Entity, f: &ExplosiveFields, pos: Vec3) {
    let normal = explosion_normal(world, e, f);
    let water = water_info(world, v3(pos.x, pos.y - 0.25, pos.z), true, true);
    match (f.underwater_effect.as_deref(), f.explosion_effect.as_deref()) {
        (Some(fx), _) if explodes_underwater(f, &water) => run_broadcast(world, fx, pos, normal),
        (_, Some(fx)) => {
            let [x, y, z] = f.explosion_effect_offset;
            let off = v3(x, y, z);
            let at = pos + if f.offset_local { rotation_of(world, e).rotate(off) } else { off };
            run_broadcast(world, fx, at, normal);
        }
        _ => {}
    }
    let [min_overall, max_depth] = f.watersurface_depth;
    if let Some(fx) = f.watersurface_effect.as_deref()
        && water.is_valid
        && water.overall_depth >= min_overall
        && water.current_depth <= max_depth
    {
        run_broadcast(world, fx, v3(pos.x, water.surface_level, pos.z), normal);
    }
}

/// port: TimedExplosive.ExplodesUnderwater — for an explosive with an underwater effect.
#[crate::probe::hit]
fn explodes_underwater(f: &ExplosiveFields, water: &WaterInfo) -> bool {
    water.is_valid && water.current_depth >= f.consts.underwater_explosion_depth
}
