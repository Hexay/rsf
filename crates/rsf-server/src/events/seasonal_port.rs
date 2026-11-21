//! Halloween dungeon / portal leaves. Breadth pass: unwired (ours spawns the dungeon through
//! `spawn_group::dungeon_*`).

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3 as PVec3, v3};

use crate::entity::{NetId, NetIndex};

/// port: HalloweenDungeon.CheckBlocked — killed under building privilege, or when the 0.5 m
/// capsule over `localEntryExitPos` hits mask 1537286401.
#[crate::probe::hit]
pub fn check_blocked(world: &mut World, e: Entity, entry_exit_pos: PVec3) {
    // TODO(exact): GetBuildingPrivilege(cached: true) — the privilege cache isn't kept per entity
    let blocked_by_priv = crate::entity::bounds::world_bounds(world, e).is_some_and(|obb| crate::privilege::lookup::privilege_at(world, &obb, None).is_some());
    if blocked_by_priv {
        crate::entity::kill::kill(world, e);
        return;
    }
    let (num, num2) = (0.5f32, 1.8f32);
    let start = entry_exit_pos + v3(0.0, num, 0.0);
    let end = entry_exit_pos + v3(0.0, num2 - num, 0.0);
    let hit = world.get_resource::<crate::physics::Physics>().is_some_and(|p| p.world.check_capsule(start, end, num, &QueryFilter::mask(1_537_286_401)));
    if hit {
        crate::entity::kill::kill(world, e);
    }
}

/// port: ProceduralDynamicDungeon.GetExitPortal — `exitPortal.Get(serverside: true)`.
#[crate::probe::hit]
pub fn get_exit_portal(world: &World, exit_portal: NetId) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&exit_portal).copied()
}

/// A `BasePortal`'s link: `targetPortal` and `targetID`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PortalLink {
    pub target_portal: Option<Entity>,
    pub target_id: Option<NetId>,
}

/// port: BasePortal.LinkPortal — `targetID` from a set target; else the target from a valid id.
#[crate::probe::hit]
pub fn link_portal(world: &World, link: &mut PortalLink) {
    if let Some(t) = link.target_portal {
        link.target_id = world.get::<crate::entity::Networkable>(t).map(|n| n.id);
    }
    if link.target_portal.is_none()
        && let Some(id) = link.target_id
    {
        // TODO(exact): GetComponent<BasePortal> on the found entity
        link.target_portal = world.resource::<NetIndex>().0.get(&id).copied();
    }
}
