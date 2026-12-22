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

/// port: BasePlayer.IsSwimming() — `EvaluateSwimming(WaterFactor(), swimmingState)`.
/// TODO(exact): `WaterFactor()` here is the sea at rest, not `world::player_water`'s.
#[crate::probe::hit]
pub fn is_swimming(world: &World, player: Entity) -> bool {
    let wf = crate::metabolism::environment::water_factor(world, player);
    super::player_move::evaluate_swimming(world, player, wf, super::antihack_speed::swimming_state(world, player))
}

/// port: BasePlayer.OnLadder — the model state's bit, not wounded, in a ladder trigger.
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
    let r = crate::emit::live::getters::player_radius(world);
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
