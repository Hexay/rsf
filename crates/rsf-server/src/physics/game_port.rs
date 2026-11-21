//! `GamePhysics` list queries and thin wrappers (GamePhysics.cs:276-560, 760-830, 1285-1300,
//! 1403-1492) over `rsf_physics::GamePhysics`. Breadth pass: unwired. The collider buffer's
//! cap (`colBuffer`, 8192) never binds ours.

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::Obb;
use rsf_physics::{ColliderRef, Hit, Owner, QueryFilter, Vec3};

use super::Physics;

/// `QueryTriggerInteraction`: `UseGlobal` follows `Physics.queriesHitTriggers` (true).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerInteraction {
    UseGlobal,
    Ignore,
    Collide,
}

fn filter(mask: i32, t: TriggerInteraction) -> QueryFilter {
    let f = QueryFilter::mask(mask);
    if t == TriggerInteraction::Ignore { f } else { f.with_triggers() }
}

/// port: GamePhysics.CompareEntity — both real and the same.
#[crate::probe::hit]
pub fn compare_entity(a: Option<Entity>, b: Option<Entity>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a == b)
}

/// port: GamePhysics.BufferToList(Collider[],Int32,List`1) — the first `count` appended in order.
#[crate::probe::hit]
pub fn buffer_to_list(buffer: &mut Vec<ColliderRef>, count: usize, list: &mut Vec<ColliderRef>) {
    list.extend(buffer.drain(..count.min(buffer.len())));
}

/// port: GamePhysics.OverlapSphere(Vector3,Single,List`1,Int32,QueryTriggerInteraction) — the
/// mask through `HandleIgnoreCollision` first.
#[crate::probe::hit]
pub fn overlap_sphere(world: &World, position: Vec3, radius: f32, list: &mut Vec<ColliderRef>, mask: i32, t: TriggerInteraction) {
    let Some(phys) = world.get_resource::<Physics>() else { return };
    let mask = phys.game().handle_ignore_collision(position, mask);
    let mut buf = Vec::new();
    phys.world.overlap_sphere(position, radius, &filter(mask, t), &mut buf);
    let n = buf.len();
    buffer_to_list(&mut buf, n, list);
}

/// port: GamePhysics.OverlapCapsule(Vector3,Vector3,Single,List`1,Int32,QueryTriggerInteraction)
/// — `HandleIgnoreCollision` at both ends.
#[crate::probe::hit]
pub fn overlap_capsule(world: &World, p0: Vec3, p1: Vec3, radius: f32, list: &mut Vec<ColliderRef>, mask: i32, t: TriggerInteraction) {
    let Some(phys) = world.get_resource::<Physics>() else { return };
    let game = phys.game();
    let mask = game.handle_ignore_collision(p0, mask);
    let mask = game.handle_ignore_collision(p1, mask);
    let mut buf = Vec::new();
    phys.world.overlap(&rsf_physics::Volume::Capsule { a: p0, b: p1, radius }, &filter(mask, t), &mut buf);
    let n = buf.len();
    buffer_to_list(&mut buf, n, list);
}

/// port: GamePhysics.OverlapOBB(OBB,List`1,Int32,QueryTriggerInteraction) — `HandleIgnoreCollision`
/// at the centre.
#[crate::probe::hit]
pub fn overlap_obb(world: &World, obb: Obb, list: &mut Vec<ColliderRef>, mask: i32, t: TriggerInteraction) {
    overlap_box(world, obb.position, obb.extents, obb.rotation, list, mask, t);
}

fn overlap_box(world: &World, center: Vec3, half: Vec3, rotation: rsf_physics::Quat, list: &mut Vec<ColliderRef>, mask: i32, t: TriggerInteraction) {
    let Some(phys) = world.get_resource::<Physics>() else { return };
    let mask = phys.game().handle_ignore_collision(center, mask);
    let mut buf = Vec::new();
    phys.world.overlap(&rsf_physics::Volume::Box(rsf_physics::Obb { center, rotation, half }), &filter(mask, t), &mut buf);
    let n = buf.len();
    buffer_to_list(&mut buf, n, list);
}

/// port: GamePhysics.OverlapBounds(Bounds,List`1,Int32,QueryTriggerInteraction) — an unrotated box.
#[crate::probe::hit]
pub fn overlap_bounds(world: &World, center: Vec3, extents: Vec3, list: &mut Vec<ColliderRef>, mask: i32, t: TriggerInteraction) {
    overlap_box(world, center, extents, rsf_physics::Quat::IDENTITY, list, mask, t);
}

/// port: GamePhysics.TraceRealm — `Trace` (the realm is server only).
#[crate::probe::hit]
pub fn trace_realm(world: &World, origin: Vec3, dir: Vec3, radius: f32, max: f32, mask: i32, ignore: Option<Owner>) -> Option<Hit> {
    world.get_resource::<Physics>()?.game().trace(origin, dir, radius, max, mask, ignore)
}

/// port: GamePhysics.Sort(List`1) — by distance. Gotcha: `List.Sort` is introsort (unstable);
/// equal distances may come out in another order. TODO(exact).
#[crate::probe::hit]
pub fn sort(hits: &mut [Hit]) {
    hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
}

/// port: GamePhysics.TraceAll — `TraceAllUnordered`, then `Sort`.
#[crate::probe::hit]
#[allow(clippy::too_many_arguments)]
pub fn trace_all(world: &World, origin: Vec3, dir: Vec3, radius: f32, max: f32, mask: i32, ignore: Option<Owner>, hits: &mut Vec<Hit>) {
    let Some(phys) = world.get_resource::<Physics>() else { return };
    phys.game().trace_all_unordered(origin, dir, radius, max, mask, ignore, hits);
    sort(hits);
}

/// port: GamePhysics.LineOfSightRadius(Vector3,Vector3,Int32,Single,Single,Single,BaseEntity)
#[crate::probe::hit]
#[allow(clippy::too_many_arguments)]
pub fn line_of_sight_radius(world: &World, p0: Vec3, p1: Vec3, mask: i32, radius: f32, pad0: f32, pad1: f32, ignore: Option<Owner>) -> bool {
    world.get_resource::<Physics>().is_some_and(|p| p.game().line_of_sight_radius(p0, p1, mask, radius, pad0, pad1, ignore))
}

/// port: GamePhysics.LineOfSightRadius(Vector3,Vector3,Int32,Single,BaseEntity) — no padding.
#[crate::probe::hit]
pub fn line_of_sight_radius_unpadded(world: &World, p0: Vec3, p1: Vec3, mask: i32, radius: f32, ignore: Option<Owner>) -> bool {
    line_of_sight_radius(world, p0, p1, mask, radius, 0.0, 0.0, ignore)
}
