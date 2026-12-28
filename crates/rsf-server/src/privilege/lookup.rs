//! Finding the building privilege over a volume (`BaseEntity.GetBuildingPrivilege(OBB)`) and the
//! player's checks built on it: `CanBuild`, `IsBuildingBlocked`, `IsBuildingAuthed`,
//! `CanPlaceBuildingPrivilege`. Server calls are uncached (`PrivilegeCacheDefaultValue` is
//! `isClient`).

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::Obb;
use rsf_physics::{Quat, Vec3};

use super::cache_port::{get_entity_building_privilege, simple_privilege_is_authed};
use super::cupboard::Privilege;
use crate::building::defs::Bounds;
use crate::building::{Block, BuildingManager, Decay, Placed};
use crate::entity::Networkable;
use crate::entity::bounds::world_bounds;
use crate::entity::player::Player;

/// `BuildingPrivlidge.Flag_BlockAllFromBuilding` (`Reserved6`).
pub const BLOCK_ALL_FROM_BUILDING: i32 = 0x1000;
/// `BuildingPrivlidge.Radius`.
pub const RADIUS: f32 = 16.0;
/// `IsBuildingBlockedByEntity`'s reach.
const ENTITY_RADIUS: f32 = 3.0;

fn net_id(world: &World, e: Entity) -> u64 {
    world.get::<Networkable>(e).map_or(u64::MAX, |n| n.id.0)
}

/// port: BuildingManager.Building.GetDominatingBuildingPrivilege — the oldest cupboard.
#[crate::probe::hit]
pub fn dominating(world: &World, building: u32) -> Option<Entity> {
    if building == 0 {
        return None;
    }
    world
        .get_resource::<BuildingManager>()?
        .members(building)
        .iter()
        .copied()
        .filter(|&e| world.get::<Privilege>(e).is_some())
        .min_by_key(|&e| net_id(world, e))
}

/// `buildingID` of a decay entity (0: none).
pub fn building_id(world: &World, e: Entity) -> u32 {
    world.get::<Decay>(e).map_or(0, |d| d.building_id)
}

/// port: BaseEntity.GetBuildingPrivilege(OBB,bool,float,BuildingPrivlidge,bool) (OBB, cached, cacheDuration, exclude) — the dominating
/// cupboard of the oldest building block within 16 m of the box (blocks of `exclude`'s building
/// skipped). Softcore's invisible cupboards do not exist.
#[crate::probe::hit]
pub fn privilege_at(world: &World, obb: &Obb, exclude: Option<Entity>) -> Option<Entity> {
    let phys = world.get_resource::<crate::physics::Physics>()?;
    let radius = RADIUS + crate::building::geom::magnitude(obb.extents);
    let skip = exclude.map_or(0, |x| building_id(world, x));
    let mut oldest = None;
    let mut found = None;
    let blocks = crate::building::vis::entities(
        world,
        phys,
        obb.position,
        radius,
        rsf_physics::layers::mask::CONSTRUCTION,
    );
    for b in blocks {
        if world.get::<Block>(b).is_none() {
            continue;
        }
        let id = net_id(world, b);
        if oldest.is_some_and(|o| id >= o) {
            continue;
        }
        let Some(bb) = world_bounds(world, b) else {
            continue;
        };
        if obb.sqr_distance(&bb).sqrt() > RADIUS {
            continue;
        }
        let building = building_id(world, b);
        if building == 0 || (skip != 0 && skip == building) {
            continue;
        }
        if let Some(p) = dominating(world, building) {
            oldest = Some(id);
            found = Some(p);
        }
    }
    found
}

/// port: BuildingPrivlidge.CanBuild(BasePlayer) — not `BlockAllFromBuilding`, and authed.
#[crate::probe::hit]
pub fn privilege_can_build(world: &World, privilege: Entity, player: Entity) -> bool {
    let blocked_all = world
        .get::<Placed>(privilege)
        .is_some_and(|p| p.flags & BLOCK_ALL_FROM_BUILDING != 0);
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    !blocked_all
        && world
            .get::<Privilege>(privilege)
            .is_some_and(|p| p.is_authed(userid))
}

/// The player's own `WorldSpaceBounds`.
fn player_obb(world: &World, player: Entity) -> Option<Obb> {
    world_bounds(world, player)
}

/// `new OBB(position, rotation, bounds)`.
pub fn obb_of(position: Vec3, rotation: Quat, bounds: Bounds) -> Obb {
    crate::building::geom::obb(position, rotation, bounds)
}

/// port: BasePlayer.IsBuildingBlockedByEntity(OBB,Boolean,Single,Boolean) — a shelter within 3 m
/// of the box whose privilege does not list the player. Uncached, as every server caller's default.
#[crate::probe::hit]
fn is_building_blocked_by_entity(world: &World, player: Entity, obb: &Obb) -> bool {
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return false };
    let radius = ENTITY_RADIUS + crate::building::geom::magnitude(obb.extents);
    crate::building::vis::entities(world, phys, obb.position, radius, rsf_physics::layers::mask::CONSTRUCTION)
        .into_iter()
        .filter(|&e| world_bounds(world, e).is_some_and(|b| obb.sqr_distance(&b).sqrt() <= ENTITY_RADIUS))
        .filter_map(|e| get_entity_building_privilege(world, e))
        .any(|p| !simple_privilege_is_authed(world, p, player))
}

/// `IsBuildingBlockedByVehicle`, then `IsBuildingBlockedByEntity`: each check's first two.
fn blocked_by_another(world: &World, player: Entity, obb: &Obb) -> bool {
    super::vehicle_privilege::is_building_blocked_by_vehicle(world, player, obb) || is_building_blocked_by_entity(world, player, obb)
}

/// port: BasePlayer.CanBuild(bool,float) (cached) — at the player's own bounds.
#[crate::probe::hit]
pub fn can_build(world: &World, player: Entity) -> bool {
    player_obb(world, player).is_none_or(|o| can_build_at(world, player, &o))
}

/// port: BasePlayer.CanBuild(OBB)
#[crate::probe::hit]
pub fn can_build_at(world: &World, player: Entity, obb: &Obb) -> bool {
    !blocked_by_another(world, player,obb)
        && privilege_at(world, obb, None).is_none_or(|p| privilege_can_build(world, p, player))
}

/// port: BasePlayer.IsBuildingBlocked(OBB)
#[crate::probe::hit]
pub fn is_building_blocked_at(world: &World, player: Entity, obb: &Obb) -> bool {
    blocked_by_another(world, player,obb)
        || privilege_at(world, obb, None).is_some_and(|p| !privilege_can_build(world, p, player))
}

/// port: BasePlayer.IsBuildingAuthed(bool,float,bool) (cached) — at the player's own bounds.
/// The cache only holds while the bounds' centre is unchanged, so it is left out.
#[crate::probe::hit]
pub fn is_building_authed(world: &World, player: Entity) -> bool {
    player_obb(world, player).is_some_and(|o| is_building_authed_at(world, player, &o))
}

/// port: BasePlayer.IsBuildingAuthed(OBB) — false without a cupboard.
#[crate::probe::hit]
pub fn is_building_authed_at(world: &World, player: Entity, obb: &Obb) -> bool {
    !blocked_by_another(world, player,obb)
        && privilege_at(world, obb, None).is_some_and(|p| privilege_can_build(world, p, player))
}

/// port: BasePlayer.IsNearEnemyBase(bool cached) — another's shelter, or a cupboard over the player
/// it isn't authed on that anyone is.
#[crate::probe::hit]
pub fn is_near_enemy_base(world: &World, player: Entity) -> bool {
    let Some(obb) = player_obb(world, player) else { return false };
    if blocked_by_another(world, player,&obb) {
        return true;
    }
    let Some(p) = privilege_at(world, &obb, None) else { return false };
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    world.get::<Privilege>(p).is_some_and(|c| !c.is_authed(userid) && c.any_authed())
}

/// port: BasePlayer.CanPlaceBuildingPrivilege(Vector3,Quaternion,Bounds,BuildingPrivlidge) (position, rotation, bounds) —
/// no cupboard and no other's shelter there.
#[crate::probe::hit]
pub fn can_place_building_privilege(world: &World, player: Entity, obb: &Obb) -> bool {
    !blocked_by_another(world, player,obb) && privilege_at(world, obb, None).is_none()
}

/// An entity's pose as `IsBuildingBlocked(transform.position, transform.rotation, bounds)` takes
/// it (the construction's root bounds).
pub fn entity_obb(world: &World, e: Entity) -> Option<Obb> {
    let tf = world.get::<crate::entity::Transform>(e)?;
    let bounds = world.get::<Placed>(e)?.construction.bounds;
    Some(obb_of(
        tf.position.into(),
        crate::entity::bounds::rotation_of(world, e),
        bounds,
    ))
}
