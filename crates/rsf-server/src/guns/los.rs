//! OnProjectileAttack's line-of-sight tests over rsf-physics `GamePhysics.LineOfSight`
//! (`LineOfSightBasic`, `LineOfSightDetailed`, `LineOfSightPlayer`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::fired::FiredProjectile;
use super::math::{normalize, sphere_trace};
use super::update::BACKTRACKING;
use crate::combat::hit::HitInfo;
use crate::entity::Networkable;
use crate::entity::bounds::{center_point, eyes_position};
use crate::entity::colliders::owner;
use crate::physics::Physics;

/// `antihack.projectile_losforgiveness`.
const LOS_FORGIVENESS: f32 = 0.2;

/// port: HitInfo.PositionOnRay with a projectile prefab — where a sphere of the projectile's
/// thickness around `p` first meets the attack ray, else `p`.
#[crate::probe::hit]
pub fn position_on_ray(info: &HitInfo, thickness: f32, p: PVec3) -> PVec3 {
    let dir = normalize(info.attack_normal());
    sphere_trace(p, thickness, info.point_start, dir).unwrap_or(p)
}

fn ignore(world: &World, p: &FiredProjectile) -> Option<u64> {
    p.last_entity_hit
        .and_then(|e| world.get::<Networkable>(e))
        .map(|n| owner(n.id))
}

/// port: BasePlayer.LineOfSightBidirectional
#[crate::probe::hit]
fn both_ways(world: &World, a: PVec3, b: PVec3, mask: i32, skip: Option<u64>) -> bool {
    let game = world.resource::<Physics>().game();
    game.line_of_sight(a, b, mask, 0.0, 0.0, skip) && game.line_of_sight(b, a, mask, 0.0, 0.0, skip)
}

/// port: BasePlayer.LineOfSightBasic — projectile → ray start → closest ray point → hit, each
/// segment both ways, the first two backtracked by `projectile_backtracking`.
#[crate::probe::hit]
pub fn basic(
    world: &World,
    p: &FiredProjectile,
    start: PVec3,
    on_ray: PVec3,
    hit: PVec3,
    mask: i32,
) -> bool {
    let skip = ignore(world, p);
    let b0 = normalize(start - p.position) * BACKTRACKING;
    let b1 = normalize(on_ray - start) * BACKTRACKING;
    both_ways(world, p.position - b0, start + b0, mask, skip)
        && both_ways(world, start - b1, on_ray, mask, skip)
        && both_ways(world, on_ray, hit, mask, skip)
}

/// port: BasePlayer.LineOfSightDetailed — every simulated step since the last hit, then the last
/// one to the current position.
#[crate::probe::hit]
pub fn detailed(world: &World, p: &FiredProjectile, mask: i32) -> bool {
    let game = world.resource::<Physics>().game();
    let skip = ignore(world, p);
    let s = &p.simulated_positions;
    if s.windows(2)
        .any(|w| !game.line_of_sight(w[0], w[1], mask, 0.0, 0.0, skip))
    {
        return false;
    }
    s.last()
        .is_none_or(|&last| game.line_of_sight(last, p.position, mask, 0.0, 0.0, skip))
}

/// port: BasePlayer.LineOfSightPlayer (to the eyes, else the centre) — padded by
/// `projectile_losforgiveness` at the player's end.
#[crate::probe::hit]
pub fn player(world: &World, hit: PVec3, target: Entity, mask: i32) -> bool {
    let game = world.resource::<Physics>().game();
    let seen = |at: PVec3| {
        game.line_of_sight(hit, at, mask, 0.0, LOS_FORGIVENESS, None)
            && game.line_of_sight(at, hit, mask, LOS_FORGIVENESS, 0.0, None)
    };
    seen(eyes_position(world, target)) || seen(center_point(world, target))
}
