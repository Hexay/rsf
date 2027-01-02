//! The heavy scientist's backpack: it takes the hits on it until it blows up, its wearer with it.

use bevy_ecs::prelude::*;

use crate::combat::hit::HitInfo;
use crate::combat::{DamageTypes, damage};
use crate::weapons::{thrown, world_object::look_euler};

#[derive(Debug, Clone, PartialEq)]
pub struct Backpack {
    /// `backPackHealth`.
    pub health: f32,
    /// `explosionPrefab`.
    pub explosion: String,
}

/// port: Rust.Ai.Gen2.Scientist2FSM_Heavy.Hurt
/// (`HurtTrans` is senses.rs's.) True: this hit blew it up.
/// Gotcha: "backpack_col" isn't in vanilla's StringPool (its log says so at each hit), so a hit on the
/// backpack is any hit whose `HitBone` is 0, a turret's or an explosion's too.
#[crate::probe::hit]
pub(super) fn hurt(world: &World, pack: &mut Backpack, info: &mut HitInfo) -> bool {
    if info.hit_bone != world.resource::<crate::truth::StringPool>().get("backpack_col") {
        return false;
    }
    pack.health -= info.damage_types.total();
    info.damage_types = DamageTypes::default();
    let blown = pack.health <= 0.0;
    if blown {
        info.damage_types.add(&[(damage::EXPLOSION, 99999.0)]);
    }
    blown
}

/// `CreateEntity(explosionPrefab, HitPositionWorld, LookRotation(HitNormalWorld)).Spawn()`.
pub(super) fn blow_up(world: &mut World, wearer: Entity, prefab: &str, info: &HitInfo) {
    let (at, facing) = (info.hit_position_world, look_euler(info.hit_normal_world));
    if let Some(e) = thrown::create(world, prefab, at, facing, rsf_physics::Vec3::ZERO, None) {
        thrown::spawn_thrown(world, e, wearer, 0, rsf_physics::Vec3::ZERO);
    }
}
