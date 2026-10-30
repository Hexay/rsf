//! `BaseEntity.RPC_Server` conditions on world entities: `MaxDistance`, `IsVisible`,
//! `IsVisibleTwoWay` (BaseEntity.cs:649-726) and the `IsVisible`/`CanSee` helpers they use
//! (BaseEntity.cs:4308-4425). A failed guard drops the RPC silently.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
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

/// port: OBB.Trace(Ray, out RaycastHit, float) — slabs along the box's world axes; the entry
/// distance. Gotcha: an axis the ray is exactly parallel to bounds nothing (vanilla's
/// `float.MinValue..MaxValue`), even with the origin outside that slab.
fn obb_trace(obb: &Obb, origin: PVec3, dir: PVec3, max: f32) -> Option<f32> {
    use rsf_physics::vanilla::dot_managed as dot;
    let rel = origin - obb.position;
    let (mut entry, mut exit) = (f32::MIN, f32::MAX);
    for (axis, e) in [(obb.right, obb.extents.x), (obb.up, obb.extents.y), (obb.forward, obb.extents.z)] {
        let (d, o) = (dot(dir, axis), dot(rel, axis));
        let (near, far) = if d > 0.0 {
            ((-e - o) / d, (e - o) / d)
        } else if d < 0.0 {
            ((e - o) / d, (-e - o) / d)
        } else {
            (f32::MIN, f32::MAX)
        };
        entry = entry.max(near);
        exit = exit.min(far);
    }
    if exit < 0.0 || entry > exit {
        return None;
    }
    let t = entry.max(0.0).min(exit);
    (t <= max).then_some(t)
}

/// port: BaseEntity.IsVisible(Ray,int,float) — the ray meets the bounds, and the first physics
/// hit is the entity itself or lies beyond the bounds entry.
fn visible_ray(world: &World, e: Entity, origin: PVec3, dir: PVec3, mask: i32, max: f32) -> bool {
    if !origin.is_finite() || !dir.is_finite() || dir == PVec3::ZERO {
        return false;
    }
    let Some(entry) = world_bounds(world, e).and_then(|b| obb_trace(&b, origin, dir, max)) else {
        return false;
    };
    let phys = world.resource::<Physics>();
    let Some(hit) = phys
        .game()
        .trace(origin, normalized(dir), 0.0, max, mask, None)
    else {
        return true;
    };
    let me = world.get::<Networkable>(e).map(|n| owner(n.id));
    if Some(hit.owner) == me && hit.owner != 0 {
        return true;
    }
    // The parent's Vehicle_Detailed colliders pass (`VisibilityPassesThroughParent` overrides —
    // computer station IO, simple lights — are not read).
    let parent = crate::children::parent_of(world, e).and_then(|p| world.get::<Networkable>(p)).map(|n| owner(n.id));
    if hit.owner != 0 && Some(hit.owner) == parent && hit.layer == rsf_physics::layers::layer::VEHICLE_DETAILED {
        return true;
    }
    hit.distance > entry
}

/// port: BaseEntity.IsVisible(Vector3,Vector3,float) — a ray started 1 cm out, at most 0.2 m
/// past the target.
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
pub fn is_visible_from(world: &World, e: Entity, position: PVec3, max: f32) -> bool {
    visible_from(world, e, position, center_point(world, e), max)
        || visible_from(world, e, position, closest_point(world, e, position), max)
}

/// port: BaseEntity.CanSee — line of sight back from the entity, ignoring it.
fn can_see(world: &World, e: Entity, from: PVec3, to: PVec3) -> bool {
    let me = world.get::<Networkable>(e).map(|n| owner(n.id));
    world
        .resource::<Physics>()
        .game()
        .line_of_sight(from, to, VISIBLE_MASK, 0.0, 0.0, me)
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
pub fn is_visible(world: &World, ent: Entity, player: Entity, max: f32) -> bool {
    if !eyes_clear(world, player) {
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
