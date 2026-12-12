//! Engine-extension helpers over ours' entities: `Rust.Safety.Check`, `CheckExtensions`, `RayEx`,
//! `RaycastHitEx.GetEntity`, `ArgEx` ids (Rust.Safety/Check.cs, CheckExtensions.cs,
//! UnityEngine/RayEx.cs, RaycastHitEx.cs, UnityEngine/ArgEx.cs). Server-only: `isClient` is
//! always false. Breadth pass: unwired.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::{NetId, NetIndex, Networkable};
use crate::console_args::Args;
use crate::math::unity::{cross_v, dot_v, magnitude, sqr_magnitude};

/// port: Rust.Safety.Check.EntityValid — alive and networked (`IsValid`).
#[crate::probe::hit]
pub fn entity_valid(world: &World, entity: Option<Entity>) -> bool {
    entity.is_some_and(|e| world.get::<Networkable>(e).is_some())
}

/// port: Rust.Safety.Check.EntityIsServer
#[crate::probe::hit]
pub fn entity_is_server(world: &World, entity: Option<Entity>) -> bool {
    entity_valid(world, entity)
}

/// port: Rust.Safety.Check.EntityIsClient — never on the server.
#[crate::probe::hit]
pub fn entity_is_client(world: &World, entity: Option<Entity>) -> bool {
    let _ = (world, entity);
    false
}

/// port: Rust.Safety.Check.EntitySamePrefabs
#[crate::probe::hit]
pub fn entity_same_prefabs(world: &World, a: Entity, b: Entity) -> bool {
    let id = |e| world.get::<Networkable>(e).map(|n| n.prefab_id);
    id(a) == id(b)
}

/// What `Check.IsValidAttackTarget` reads of a player.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AttackTargetState {
    pub alive: bool,
    pub in_safe_zone: bool,
    pub in_tutorial: bool,
    pub sleeping: bool,
    pub invisible: bool,
    /// `IsNpc || IsBot || is HumanNPC`.
    pub npc_or_bot: bool,
}

/// port: Rust.Safety.Check.IsValidAttackTarget
#[crate::probe::hit]
pub fn is_valid_attack_target(ply: Option<AttackTargetState>) -> bool {
    let Some(p) = ply else { return false };
    p.alive && !p.in_safe_zone && !p.in_tutorial && !p.sleeping && !p.invisible && !p.npc_or_bot
}

/// port: Rust.Safety.CheckExtensions.IsValidAttackTarget
#[crate::probe::hit]
pub fn ext_is_valid_attack_target(ply: Option<AttackTargetState>) -> bool {
    is_valid_attack_target(ply)
}

/// port: Rust.Safety.CheckExtensions.IsInsideDeepSea — `DeepSeaManager.IsInsideDeepSea(position)`.
#[crate::probe::hit]
pub fn is_inside_deep_sea(position: Vec3, inside: impl FnOnce(Vec3) -> bool) -> bool {
    inside(position)
}

/// port: UnityEngine.RayEx.ClosestPoint — `origin + Dot(pos - origin, dir) * dir` (unclamped).
#[crate::probe::hit]
pub fn ray_closest_point(origin: Vec3, direction: Vec3, pos: Vec3) -> Vec3 {
    origin + direction * dot_v(pos - origin, direction)
}

/// port: UnityEngine.RayEx.Distance
#[crate::probe::hit]
pub fn ray_distance(origin: Vec3, direction: Vec3, pos: Vec3) -> f32 {
    magnitude(cross_v(direction, pos - origin))
}

/// port: UnityEngine.RayEx.SqrDistance
#[crate::probe::hit]
pub fn ray_sqr_distance(origin: Vec3, direction: Vec3, pos: Vec3) -> f32 {
    sqr_magnitude(cross_v(direction, pos - origin))
}

/// port: UnityEngine.RayEx.IsNaNOrInfinity
#[crate::probe::hit]
pub fn ray_is_nan_or_infinity(origin: Vec3, direction: Vec3) -> bool {
    let bad = |v: Vec3| !(v.x.is_finite() && v.y.is_finite() && v.z.is_finite());
    bad(origin) || bad(direction)
}

/// port: RaycastHitEx.GetEntity — the entity owning the hit collider (`owner` net id; 0 = world
/// geometry or no collider).
#[crate::probe::hit]
pub fn raycast_hit_entity(world: &World, owner: u64) -> Option<Entity> {
    if owner == 0 {
        return None;
    }
    world.get_resource::<NetIndex>()?.0.get(&NetId(owner)).copied()
}

/// port: UnityEngine.ArgEx.GetEntityID — `GetUInt64(i, def)` as a networkable id.
#[crate::probe::hit]
pub fn arg_entity_id(args: &Args, i: usize, def: u64) -> u64 {
    args.uint64(i, def)
}

/// port: UnityEngine.ArgEx.GetPlayerOrSleeper — `GetString(i)` is "" past the end, never null, so a
/// missing argument still searches (and "" prefixes every name).
#[crate::probe::hit]
pub fn arg_player_or_sleeper(world: &mut World, args: &Args, i: usize) -> Option<Entity> {
    let s = args.get(i).to_owned();
    crate::admin::find_awake_or_sleeping(world, &s)
}

/// port: UnityEngine.ArgEx.GetItemID — `GetUInt64(i, def)` as an item id.
#[crate::probe::hit]
pub fn arg_item_id(args: &Args, i: usize, def: u64) -> u64 {
    args.uint64(i, def)
}
