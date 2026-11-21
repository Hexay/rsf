//! `GamePhysics` overloads that forward to a ported one (GamePhysics.cs:42-45, 69-72, 1305-1313,
//! 1378-1401). Breadth pass: unwired. The `Realm` is server only, so it is dropped.

use bevy_ecs::prelude::*;
use rsf_physics::layers::mask;
use rsf_physics::{ColliderRef, Owner, Vec3};

use super::Physics;
use super::game_port::{TriggerInteraction, line_of_sight_radius};

/// port: GamePhysics.CheckSphere(Realm,Vector3,Single,Int32,QueryTriggerInteraction)
#[crate::probe::hit]
pub fn check_sphere_realm(world: &World, position: Vec3, radius: f32, layer_mask: i32, t: TriggerInteraction) -> bool {
    let Some(p) = world.get_resource::<Physics>() else { return false };
    match t {
        TriggerInteraction::Ignore => p.game().check_sphere(position, radius, layer_mask),
        _ => p.game().check_sphere_global(position, radius, layer_mask),
    }
}

/// port: GamePhysics.CheckCapsule(Realm,Vector3,Vector3,Single,Int32,QueryTriggerInteraction) — no ignore entity.
/// TODO(exact): `rsf_physics::GamePhysics::check_capsule` always ignores triggers.
#[crate::probe::hit]
pub fn check_capsule_realm(world: &World, start: Vec3, end: Vec3, radius: f32, layer_mask: i32) -> bool {
    world.get_resource::<Physics>().is_some_and(|p| p.game().check_capsule(start, end, radius, layer_mask, None))
}

/// port: GamePhysics.LineOfSight(Vector3,Vector3,Int32,Single,BaseEntity) — one padding both ends.
#[crate::probe::hit]
pub fn line_of_sight_padded(world: &World, p0: Vec3, p1: Vec3, layer_mask: i32, padding: f32, ignore: Option<Owner>) -> bool {
    line_of_sight_radius(world, p0, p1, layer_mask, 0.0, padding, padding, ignore)
}

/// port: GamePhysics.LineOfSight(Vector3,Vector3,Int32,BaseEntity) — no padding.
#[crate::probe::hit]
pub fn line_of_sight(world: &World, p0: Vec3, p1: Vec3, layer_mask: i32, ignore: Option<Owner>) -> bool {
    line_of_sight_radius(world, p0, p1, layer_mask, 0.0, 0.0, 0.0, ignore)
}

/// port: GamePhysics.Verify(Collider,Vector3,BaseEntity) — `collider` None = a water hit;
/// `owner` = the collider's entity (0: none). Every world collider is enabled.
/// TODO(exact): `WaterSystem.Collision.GetIgnore` volumes aren't modelled (water always passes).
#[crate::probe::hit]
pub fn verify_collider(world: &World, collider: Option<ColliderRef>, owner: Owner, point: Vec3, ignore: Option<Owner>) -> bool {
    match collider {
        None | Some(ColliderRef::Water) => true,
        // `TerrainMeta.Collision.GetIgnore(point)`: the terrain bit HandleIgnoreCollision clears.
        Some(ColliderRef::Terrain) => world.get_resource::<Physics>().is_none_or(|p| p.game().handle_ignore_collision(point, mask::TERRAIN) != 0),
        Some(_) => !(ignore.is_some() && owner != 0 && ignore == Some(owner)),
    }
}
