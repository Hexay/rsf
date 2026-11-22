//! `AutoTurret.ShouldApplyInterference` and NPCAutoTurret's override. Breadth pass: unwired.

use bevy_ecs::prelude::{Entity, World};

use crate::deployable::ctx;

/// port: NPCAutoTurret.ShouldApplyInterference — false; AutoTurret's true.
/// port: AutoTurret.ShouldApplyInterference
#[crate::probe::hit]
pub fn should_apply_interference(world: &World, e: Entity) -> bool {
    !ctx::is(world, e, "NPCAutoTurret")
}
