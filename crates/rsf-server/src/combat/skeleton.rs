//! Hit bones → `HitArea`. Vanilla's server has no hitbox geometry (`HitboxSystem.PreProcess`
//! strips every `HitboxDefinition` serverside; the server player prefab has no skeleton): the
//! client's `Attack.hitBone` is trusted, and `SkeletonProperties.FindBone` maps it to an area.
//! The projectile and melee AntiHack reject a player hit whose bone has no area ("Bone is
//! invalid"). API for projectile validation: docs/server/COMBAT.md § Hit bones.

use bevy_ecs::prelude::*;

use super::data::CombatData;
use super::hit::HitInfo;
use crate::entity::Networkable;
use crate::truth::Prefabs;

/// `HitArea` flags; `NONE` is vanilla's `(HitArea)(-1)`.
pub mod area {
    pub const NONE: i32 = -1;
    pub const HEAD: i32 = 1;
    pub const CHEST: i32 = 2;
    pub const STOMACH: i32 = 4;
    pub const ARM: i32 = 8;
    pub const HAND: i32 = 0x10;
    pub const LEG: i32 = 0x20;
    pub const FOOT: i32 = 0x40;
}

fn skeleton_name(world: &World, e: Entity) -> Option<String> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    let info = world.resource::<Prefabs>().get(prefab)?;
    info.fields.combat.as_ref()?.skeleton.clone()
}

/// port: SkeletonProperties.FindBone — `(boneName, area)` of `bone` on `e`'s skeleton.
#[crate::probe::hit]
pub fn find_bone(world: &World, e: Entity, bone: u32) -> Option<(String, i32)> {
    let name = skeleton_name(world, e)?;
    let b = world
        .get_resource::<CombatData>()?
        .skeletons
        .get(&name)?
        .get(&bone)?;
    Some((b.name.clone(), b.area))
}

/// port: BaseCombatEntity.SkeletonLookup — the area of `bone`, `area::NONE` without a skeleton
/// or for a bone it lacks.
#[crate::probe::hit]
pub fn skeleton_lookup(world: &World, e: Entity, bone: u32) -> i32 {
    find_bone(world, e, bone).map_or(area::NONE, |(_, a)| a)
}

/// port: HitInfo.boneArea — `area::NONE` unless the hit entity is a combat entity.
#[crate::probe::hit]
pub fn bone_area(world: &World, info: &HitInfo) -> i32 {
    info.hit_entity
        .filter(|&e| is_combat_entity(world, e))
        .map_or(area::NONE, |e| skeleton_lookup(world, e, info.hit_bone))
}

/// port: HitInfo.isHeadshot
#[crate::probe::hit]
pub fn is_headshot(world: &World, info: &HitInfo) -> bool {
    info.hit_entity
        .and_then(|e| find_bone(world, e, info.hit_bone))
        .is_some_and(|(_, a)| a == area::HEAD)
}

/// port: HitInfo.boneName
#[crate::probe::hit]
pub fn bone_name(world: &World, info: &HitInfo) -> Option<String> {
    info.hit_entity
        .and_then(|e| find_bone(world, e, info.hit_bone))
        .map(|(n, _)| n)
}

pub fn is_combat_entity(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("BaseCombatEntity"))
}
