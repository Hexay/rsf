//! BasePlayer's ground, water and standing-on predicates (the vehicle push and pull checks).

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3 as PVec3, v3};

use super::Transform;
use super::player::{Player, model_flags};
use crate::physics::Physics;

/// `ModelState.Flag.OnLadder`.
const ON_LADDER: i32 = 0x20;

fn model_flags_of(world: &World, player: Entity) -> i32 {
    world.get::<Player>(player).map_or(0, |p| p.model_state.flags)
}

fn position(world: &World, e: Entity) -> PVec3 {
    world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into())
}

/// port: BasePlayer.IsOnGround
#[crate::probe::hit]
pub fn is_on_ground(world: &World, player: Entity) -> bool {
    model_flags_of(world, player) & model_flags::ON_GROUND != 0
}

/// port: BasePlayer.get_IsFlying — `modelState.flying`.
#[crate::probe::hit]
pub fn is_flying(world: &World, player: Entity) -> bool {
    model_flags_of(world, player) & model_flags::FLYING != 0
}

/// port: BasePlayer.IsSwimming() — `EvaluateSwimming(WaterFactor(), swimmingState)`. TODO
/// `swimmingState`'s hysteresis (0.9 m once swimming): ours always takes the 1.17 m entry bar.
#[crate::probe::hit]
pub fn is_swimming(world: &World, player: Entity) -> bool {
    let wf = crate::metabolism::environment::water_factor(world, player);
    let shape = super::colliders::PlayerShape::of(world, player);
    if world.get::<crate::vehicle::Mounted>(player).is_some() || shape != super::colliders::PlayerShape::Standing {
        return wf >= 0.65;
    }
    let ducked = model_flags_of(world, player) & model_flags::DUCKED != 0;
    wf * rsf_antihack::player_height(ducked) >= 1.17
}

/// port: BasePlayer.OnLadder — the model state's bit, not wounded, in a ladder trigger.
/// TODO(exact): monument ladders (`Prefabs.monument_triggers`) don't feed the count yet.
#[crate::probe::hit]
pub fn on_ladder(world: &World, player: Entity) -> bool {
    let wounded = world.get::<Player>(player).is_some_and(|p| p.flags & crate::combat::wounded::WOUNDED != 0);
    model_flags_of(world, player) & ON_LADDER != 0 && !wounded && super::player_triggers::in_ladder(world, player)
}

/// port: BasePlayer.GetStandingOnEntity — on the ground, a 0.475 m sphere cast 4 m down from
/// 0.75 m above the feet.
#[crate::probe::hit]
pub fn standing_on_entity(world: &World, player: Entity, mask: i32) -> Option<Entity> {
    if !is_on_ground(world, player) {
        return None;
    }
    let r = rsf_antihack::PLAYER_RADIUS;
    let origin = position(world, player) + v3(0.0, 0.25 + r, 0.0);
    let phys = world.get_resource::<Physics>()?;
    let hit = phys.world.spherecast(origin, v3(0.0, -1.0, 0.0), r * 0.95, 4.0, &QueryFilter::mask(mask))?;
    crate::building::vis::entity_of(world, hit.owner)
}

/// port: BasePlayer.IsStandingOnEntity — that entity, or one parented to it.
#[crate::probe::hit]
pub fn is_standing_on_entity(world: &World, player: Entity, on: Entity, mask: i32) -> bool {
    let Some(e) = standing_on_entity(world, player, mask) else { return false };
    e == on || crate::children::parent_of(world, e) == Some(on)
}
