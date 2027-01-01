//! The Halloween dungeon portal's block check (`spawn_group::dungeon_fresh::check_blocked` runs it).

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3 as PVec3, Volume, v3};

/// port: HalloweenDungeon.CheckBlocked — killed under building privilege, or when the 0.5 m
/// capsule over `localEntryExitPos` hits mask 1537286401.
#[crate::probe::hit]
pub fn check_blocked(world: &mut World, e: Entity, entry_exit_pos: PVec3) {
    // TODO(exact): GetBuildingPrivilege(cached: true) — the privilege cache isn't kept per entity
    let blocked_by_priv = crate::entity::bounds::world_bounds(world, e).is_some_and(|obb| crate::privilege::lookup::privilege_at(world, &obb, None).is_some());
    if blocked_by_priv {
        tracing::debug!(target: "rsf_server::spawn_group", "dungeon portal at {entry_exit_pos:?} killed: building privilege");
        crate::entity::kill::kill(world, e);
        return;
    }
    let (num, num2) = (0.5f32, 1.8f32);
    let start = entry_exit_pos + v3(0.0, num, 0.0);
    let end = entry_exit_pos + v3(0.0, num2 - num, 0.0);
    let mut hits = Vec::new();
    if let Some(p) = world.get_resource::<crate::physics::Physics>() {
        p.world.overlap(&Volume::Capsule { a: start, b: end, radius: num }, &QueryFilter::mask(1_537_286_401), &mut hits);
    }
    if let Some(&first) = hits.first() {
        let what = world.resource::<crate::physics::Physics>().world.describe(first);
        tracing::debug!(target: "rsf_server::spawn_group", "dungeon portal at {entry_exit_pos:?} killed: blocked by {first:?}, layer and owner {what:?}");
        crate::entity::kill::kill(world, e);
    }
}
