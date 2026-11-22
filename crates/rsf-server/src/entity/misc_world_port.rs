//! Small flag getters and overrides of `FireBall`, `HelicopterDebris`, `ItemPickup`,
//! `ConstructionGrade` (FireBall.cs:50, 127-130, 226-233, 251; HelicopterDebris.cs:67, 99;
//! ItemPickup.cs:11; ConstructionGrade.cs:26). Breadth pass: unwired.

use bevy_ecs::prelude::*;

use crate::base::flags::has;

/// `BaseEntity.Flags.OnFire`.
const ON_FIRE: i32 = 4;
/// `BaseEntity.Flags.Reserved1`.
const RESERVED1: i32 = 0x80;

/// port: FireBall.get_IsStationary — `Reserved1`.
#[crate::probe::hit]
pub fn fireball_is_stationary(world: &World, e: Entity) -> bool {
    has(world, e, RESERVED1)
}

/// `FireBall.generation`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FireGeneration(pub i32);

/// port: FireBall.SetGeneration
#[crate::probe::hit]
pub fn fireball_set_generation(g: &mut FireGeneration, gen_: i32) {
    g.0 = gen_;
}

/// port: FireBall.Extinguish — the pending `Extinguish` invoke cancelled; a live ball is killed.
/// Returns whether to `Kill()`.
#[crate::probe::hit]
pub fn fireball_extinguish(is_destroyed: bool) -> bool {
    !is_destroyed
}

/// port: FireBall.ShouldInheritNetworkGroup
#[crate::probe::hit]
pub fn fireball_should_inherit_network_group() -> bool {
    false
}

/// port: HelicopterDebris.IsTooHot — `OnFire`.
#[crate::probe::hit]
pub fn debris_is_too_hot(world: &World, e: Entity) -> bool {
    has(world, e, ON_FIRE)
}

/// port: HelicopterDebris.ShouldInheritNetworkGroup
#[crate::probe::hit]
pub fn debris_should_inherit_network_group() -> bool {
    false
}

/// port: ItemPickup.GetDespawnDuration — never despawns.
#[crate::probe::hit]
pub fn item_pickup_despawn_duration() -> f32 {
    f32::INFINITY
}

/// port: TreeManager.Vec3ToProtoHalf3 — each component `Mathf.FloatToHalf`.
#[crate::probe::hit]
pub fn vec3_to_proto_half3(v: rsf_physics::Vec3) -> rsf_proto::generated::protobuf::Half3 {
    use crate::math::float_to_half;
    rsf_proto::generated::protobuf::Half3 {
        x: u32::from(float_to_half(v.x)),
        y: u32::from(float_to_half(v.y)),
        z: u32::from(float_to_half(v.z)),
    }
}

/// port: ConstructionGrade.get_maxHealth — `gradeBase.baseHealth * construction.healthMultiplier`,
/// 0 when either is missing.
#[crate::probe::hit]
pub fn construction_grade_max_health(base_health: Option<f32>, health_multiplier: Option<f32>) -> f32 {
    match (base_health, health_multiplier) {
        (Some(b), Some(m)) => (f64::from(b) * f64::from(m)) as f32,
        _ => 0.0,
    }
}
