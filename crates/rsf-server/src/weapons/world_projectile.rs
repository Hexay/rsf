//! `BasePlayer.CreateWorldProjectile`: a spent `remainInWorld` projectile (arrows, a thrown rock
//! or spear) becomes its item in the world — broken (`breakProbability`, condition), stuck where
//! it hit (`stickProbability`: parented to the hit entity and bone, `DroppedItem.StickIn`), or
//! loose at the hit point.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_physics::math::unity::normalized_managed as normalized;

use super::world_object::{EntityFlags, Parented, create_and_gib, create_world_object, flags, look_euler};
use crate::building::geom::{inverse, look_rotation, mul, rot};
use crate::combat::hit::HitInfo;
use crate::entity::NetworkDirty;
use crate::entity::bounds::rotation_of;
use crate::item::Item;
use crate::rand;

const SITE: &str = "BasePlayer.CreateWorldProjectile";
use crate::truth::projectile::ProjectileDef;

/// port: BasePlayer.CreateWorldProjectile — `recycle` is the fired record's `pickupItem`, else a
/// new item of `itemid`. A loose one falls and settles (`item_physics`); a stuck one stays.
#[crate::probe::hit]
pub fn create(world: &mut World, info: &HitInfo, itemid: i32, def: &ProjectileDef, recycle: Option<Item>) {
    let velocity = info.projectile.as_ref().map_or(PVec3::ZERO, |p| p.velocity);
    let dir = normalized(velocity);
    let Some(mut item) = recycle.or_else(|| crate::gather::give::create(world, itemid, 1)) else {
        return;
    };
    let at = info.hit_position_world;
    let facing = look_euler(dir);
    if !info.did_hit {
        return create_and_gib(world, item, at, facing);
    }
    if def.break_probability > 0.0 && rand::value(world, SITE) <= def.break_probability {
        return create_and_gib(world, item, at, facing);
    }
    if def.condition_loss > 0.0 {
        item.lose_condition(def.condition_loss * 100.0);
        if item.is_broken() {
            return create_and_gib(world, item, at, facing);
        }
    }
    let stick = def.stick_probability > 0.0
        && rand::value(world, SITE) <= def.stick_probability;
    if !stick {
        // TODO `AddForce(dir × 200)`: the impulse needs `DroppedItem.UpdateItemMass`; it falls
        // from rest (item_physics).
        if let Some(e) = create_world_object(world, item, at, facing, None) {
            crate::item_physics::launch(world, e, PVec3::ZERO);
        }
        return;
    }
    let parent = info.hit_entity.filter(|&t| world.get_entity(t).is_ok()).map(|t| {
        let local_rot = if info.hit_bone != 0 {
            look_rotation(info.hit_normal_local * -1.0, PVec3::UP)
        } else {
            look_rotation(rot(inverse(rotation_of(world, t)), dir), PVec3::UP)
        };
        Parented {
            parent: t,
            bone: info.hit_bone,
            local_pos: info.hit_position_local,
            local_rot,
        }
    });
    // A bone's pose is not modelled: the world pose is the client's hit point and the bone-local
    // rotation applied to the entity's.
    let world_rot = parent.map_or(facing, |p| {
        super::world_object::euler_of(mul(rotation_of(world, p.parent), p.local_rot))
    });
    let Some(e) = create_world_object(world, item, at, world_rot, parent) else {
        return;
    };
    // port: DroppedItem.StickIn — Reserved1, then `SendNetworkUpdate` after the spawn snapshot.
    world.entity_mut(e).insert((EntityFlags(flags::RESERVED1), NetworkDirty));
}
