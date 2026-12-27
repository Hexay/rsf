//! Where a line may land.

use bevy_ecs::prelude::*;
use rsf_physics::{ColliderRef, QueryFilter, Vec3, v3};

use super::{FISH_CATCH_DISTANCE, FailReason, UP};
use crate::entity::bounds::{eyes_position, position};
use crate::item_physics::live_water::water_info;
use crate::math::unity::{add_v, distance_v, lerp_v, move_towards_v, normalized_v, scale_v, sub_v};
use crate::physics::Physics;
use crate::truth::fishable::tag;

const WATER_MASK: i32 = 16;
const SIGHT_MASK: i32 = 1_218_652_417;
const BLOCK_MASK: i32 = 153_092_352;

/// The `WaterBody` a cast hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    Ocean,
    /// A water collider. TODO(exact): its `FishingType` (river, swamp, moon pool) is in no truth file.
    Collider,
}

impl Body {
    pub fn fishing_type(self) -> i32 {
        match self {
            Body::Ocean => tag::OCEAN,
            Body::Collider => 0,
        }
    }
}

pub fn line_of_sight(world: &World, a: Vec3, b: Vec3, mask: i32) -> bool {
    world.get_resource::<Physics>().is_some_and(|p| p.game().line_of_sight(a, b, mask, 0.0, 0.0, None))
}

/// `GamePhysics.Trace(new Ray(pos + up, down), 0, …, 1.5, 16)`: the sea or a water collider, triggers too.
fn water_below(world: &World, pos: Vec3) -> Option<(Body, f32)> {
    let phys = world.get_resource::<Physics>()?;
    let (origin, down) = (add_v(pos, UP), v3(0.0, -1.0, 0.0));
    let sea = phys.world.water_trace(origin, down, 1.5).map(|p| (Body::Ocean, p.y));
    let hit = phys.world.raycast(origin, down, 1.5, &QueryFilter::mask(WATER_MASK).with_triggers());
    let collider = hit.filter(|h| h.collider != ColliderRef::Water).map(|h| (Body::Collider, h.point.y));
    match (collider, sea) {
        (Some(c), Some(s)) => Some(if s.1 > c.1 { s } else { c }),
        (c, s) => c.or(s),
    }
}

/// port: BaseFishingRod.EvaluateFishingPosition — `pos` on the water's surface, and its body.
#[crate::probe::hit]
pub fn evaluate(world: &mut World, pos: Vec3, player: Entity) -> Result<(Vec3, Body), FailReason> {
    let Some((body, y)) = water_below(world, pos) else { return Err(FailReason::NoWaterFound) };
    let pos = v3(pos.x, y, pos.z);
    let feet = position(world, player).unwrap_or_default();
    let eyes = eyes_position(world, player);
    let level = v3(feet.x, pos.y, feet.z);
    if distance_v(level, pos) < 5.0 {
        return Err(FailReason::TooClose);
    }
    let near = add_v(pos, scale_v(normalized_v(sub_v(level, pos)), distance_v(pos, level) - FISH_CATCH_DISTANCE));
    if !line_of_sight(world, eyes, pos, SIGHT_MASK)
        || !line_of_sight(world, eyes, add_v(pos, scale_v(UP, 2.0)), SIGHT_MASK)
        || !line_of_sight(world, pos, near, SIGHT_MASK)
    {
        return Err(FailReason::Obstructed);
    }
    if water_info(world, lerp_v(pos, level, 0.95), true, true).overall_depth < 0.1 && eyes.y > 0.0 {
        return Err(FailReason::TooShallow);
    }
    if water_info(world, pos, true, true).overall_depth < 0.3 && eyes.y > 0.0 {
        return Err(FailReason::TooShallow);
    }
    if !line_of_sight(world, eyes, move_towards_v(level, pos, 1.0), SIGHT_MASK) {
        return Err(FailReason::Obstructed);
    }
    if world.get_resource::<Physics>().is_some_and(|p| p.game().check_sphere_global(pos, 0.25, BLOCK_MASK)) {
        return Err(FailReason::Obstructed);
    }
    Ok((pos, body))
}
