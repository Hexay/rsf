//! `BaseEntity.RPC_Server` conditions on world entities: `MaxDistance`, `IsVisible`,
//! `IsVisibleTwoWay` (BaseEntity.cs:649-726) and the `IsVisible`/`CanSee` helpers they use
//! (BaseEntity.cs:4308-4425). A failed guard drops the RPC silently.

use bevy_ecs::prelude::*;
use rsf_physics::layers::layer;
use rsf_physics::{Hit, Vec3 as PVec3};
use rsf_physics::math::unity::normalized_managed as normalized;
use rsf_physics::vanilla::Obb;

use super::Networkable;
use super::bounds::{
    center_point, closest_point, distance, eyes_center, eyes_position, world_bounds,
};
use super::colliders::owner;
use super::player::Player;
use super::tick_history::magnitude;
use crate::math::Vec3;
use crate::physics::Physics;

/// `0x48A12001`: Default, Vehicle_Detailed, World, Construction, Terrain, Vehicle_Large, Tree.
pub const VISIBLE_MASK: i32 = 1_218_519_041;

/// port: BaseEntity.RPC_Server.MaxDistance.Test — the entity's bounds within reach of the eyes.
#[crate::probe::hit]
pub fn max_distance(world: &World, ent: Entity, player: Entity, max: f32) -> bool {
    distance(world, ent, eyes_position(world, player)) <= max
}

/// `PlayerEyes.HeadRay`: from the eyes along the view angles.
fn head_ray(world: &World, player: Entity) -> (PVec3, PVec3) {
    let angles = world
        .get::<Player>(player)
        .map_or(Vec3::ZERO, |p| p.view_angles);
    (
        eyes_position(world, player),
        Vec3::forward_from_euler(angles).into(),
    )
}

/// port: OBB.Trace(Ray, out RaycastHit, float) — the entry distance. Gotcha: a ray parallel to a
/// face (direction component exactly 0) skips that slab, even from outside it.
#[crate::probe::hit]
fn obb_trace(obb: &Obb, origin: PVec3, dir: PVec3, max: f32) -> Option<f32> {
    obb.trace(origin, dir, max)
}

/// port: BaseEntity.IsVisible(Ray,int,float) — the ray meets the bounds, and the first physics
/// hit is the entity itself, its parent seen through, or lies beyond the bounds entry.
#[crate::probe::hit]
fn visible_ray(world: &World, e: Entity, origin: PVec3, dir: PVec3, mask: i32, max: f32) -> bool {
    if !origin.is_finite() || !dir.is_finite() || dir == PVec3::ZERO {
        return false;
    }
    let dir = normalized(dir);
    let Some(entry) = world_bounds(world, e).and_then(|b| obb_trace(&b, origin, dir, max)) else {
        return false;
    };
    let phys = world.resource::<Physics>();
    let Some(hit) = phys
        .game()
        .trace(origin, dir, 0.0, max, mask, None)
    else {
        return true;
    };
    let me = world.get::<Networkable>(e).map(|n| owner(n.id));
    if Some(hit.owner) == me && hit.owner != 0 {
        return true;
    }
    let seen = through_parent(world, e, &hit) || hit.distance > entry;
    if !seen {
        tracing::debug!(target: "rsf_server::guard", "ray {origin:?} {dir:?}: {hit:?} before the bounds at {entry}");
    }
    seen
}

/// The hit is the direct parent's, on a Vehicle_Detailed collider or for an entity whose
/// `VisibilityPassesThroughParent` is set (SimpleLight and ComputerStationIO override it).
fn through_parent(world: &World, e: Entity, hit: &Hit) -> bool {
    let is_parent = || {
        let parent = super::hierarchy_port::get_parent_entity(world, e);
        parent.and_then(|p| world.get::<Networkable>(p)).is_some_and(|n| owner(n.id) == hit.owner)
    };
    hit.owner != 0 && is_parent() && (hit.layer == layer::VEHICLE_DETAILED || passes_through_parent(world, e))
}

fn passes_through_parent(world: &World, e: Entity) -> bool {
    let id = world.get::<Networkable>(e).map(|n| n.prefab_id);
    let info = id.and_then(|id| world.get_resource::<crate::truth::Prefabs>()?.get(id));
    info.and_then(|i| i.consts.get("visibilityPassesThroughParent")?.as_bool()).unwrap_or(false)
}

/// port: BaseEntity.IsVisible(Vector3,Vector3,float) — a ray started 1 cm out, at most 0.2 m
/// past the target.
#[crate::probe::hit]
pub fn visible_from(world: &World, e: Entity, from: PVec3, target: PVec3, max: f32) -> bool {
    let v = target - from;
    let m = magnitude(v);
    if m < f32::EPSILON {
        return true;
    }
    let dir = rsf_physics::v3(v.x / m, v.y / m, v.z / m);
    let start = from + dir * m.min(0.01);
    visible_ray(world, e, start, dir, VISIBLE_MASK, max.min(m + 0.2))
}

/// port: BaseEntity.IsVisibleSpecificLayers — `visible_from` without a distance cap.
#[crate::probe::hit]
pub fn visible_specific_layers(world: &World, e: Entity, from: PVec3, target: PVec3, mask: i32) -> bool {
    let v = target - from;
    let m = magnitude(v);
    if m < f32::EPSILON {
        return true;
    }
    let dir = rsf_physics::v3(v.x / m, v.y / m, v.z / m);
    visible_ray(world, e, from + dir * m.min(0.01), dir, mask, f32::INFINITY)
}

/// port: BaseEntity.IsVisible(Vector3,float) — to the centre, else to the closest bounds point.
#[crate::probe::hit]
pub fn is_visible_from(world: &World, e: Entity, position: PVec3, max: f32) -> bool {
    visible_from(world, e, position, center_point(world, e), max)
        || visible_from(world, e, position, closest_point(world, e, position), max)
}

/// port: BaseEntity.CanSee(UnityEngine.Vector3,UnityEngine.Vector3) — line of sight back from the entity, ignoring it.
#[crate::probe::hit]
pub fn can_see(world: &World, e: Entity, from: PVec3, to: PVec3) -> bool {
    let me = world.get::<Networkable>(e).map(|n| owner(n.id));
    world
        .resource::<Physics>()
        .game()
        .line_of_sight(from, to, VISIBLE_MASK, 0.0, 0.0, me)
}

/// port: BaseEntity.IsVisibleAndCanSee(Vector3) — `position` sees the centre (else the closest
/// bounds point) and the entity sees it back.
#[crate::probe::hit]
pub fn is_visible_and_can_see(world: &World, e: Entity, position: PVec3) -> bool {
    [center_point(world, e), closest_point(world, e, position)]
        .into_iter()
        .any(|t| visible_from(world, e, position, t, f32::INFINITY) && can_see(world, e, t, position))
}

fn eyes_clear(world: &World, player: Entity) -> bool {
    let phys = world.resource::<Physics>();
    phys.game().line_of_sight(
        eyes_center(world, player),
        eyes_position(world, player),
        VISIBLE_MASK,
        0.0,
        0.0,
        None,
    )
}

/// port: BaseEntity.RPC_Server.IsVisible.Test
#[crate::probe::hit]
pub fn is_visible(world: &World, ent: Entity, player: Entity, max: f32) -> bool {
    if !eyes_clear(world, player) {
        tracing::debug!(target: "rsf_server::guard", "the player's own eyes are blocked");
        return false;
    }
    let (o, d) = head_ray(world, player);
    if visible_ray(world, ent, o, d, VISIBLE_MASK, max) {
        return true;
    }
    let eyes = eyes_position(world, player);
    visible_from(world, ent, eyes, center_point(world, ent), max)
        || visible_from(world, ent, eyes, closest_point(world, ent, eyes), max)
}

/// port: BaseEntity.RPC_Server.IsVisibleTwoWay.Test — the fallback also needs `CanSee` back.
#[crate::probe::hit]
pub fn is_visible_two_way(world: &World, ent: Entity, player: Entity, max: f32) -> bool {
    if !eyes_clear(world, player) {
        return false;
    }
    let (o, d) = head_ray(world, player);
    if visible_ray(world, ent, o, d, VISIBLE_MASK, max) {
        return true;
    }
    let eyes = eyes_position(world, player);
    [center_point(world, ent), closest_point(world, ent, eyes)]
        .into_iter()
        .any(|t| visible_from(world, ent, eyes, t, max) && can_see(world, ent, t, eyes))
}
