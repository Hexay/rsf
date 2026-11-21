//! CH47HelicopterAIController's small entry points. Breadth pass: unwired.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::Ch47;

/// port: CH47HelicopterAIController.SetLandingTarget
#[crate::probe::hit]
pub fn set_landing_target(h: &mut Ch47, target: PVec3) {
    h.should_land = true;
    h.landing_target = target;
    h.num_crates = 0;
}

/// port: CH47HelicopterAIController.AttemptMount — only NPCs and admins reach the base; `true`
/// when it would.
#[crate::probe::hit]
pub fn attempt_mount(world: &World, player: Entity, _do_mount_checks: bool) -> bool {
    let allowed = crate::entity::hierarchy_port::is_npc(world, player) || crate::entity::player_flags::is_admin(world, player);
    // TODO(exact): call BaseVehicle.AttemptMount (rsf_vehicle::mount_points::attempt_mount) through a SeatEnv
    allowed
}
