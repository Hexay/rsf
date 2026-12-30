//! `DroppedItem.CheckValidPosition`: a thin or fast body slips through the ground in vanilla's PhysX too
//! (docs/server/PHYSX.md § Through the ground); each position tick puts it back.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use super::ItemBody;
use crate::base::flags::{self, RESERVED3};
use crate::entity::bounds::{parent_entity, world_frame};
use crate::entity::world_item::WorldItem;
use crate::entity::{Networkable, Transform};
use crate::math::unity::{euler_angles, magnitude, normalized_v};
use crate::physics::Physics;

/// `smallVerticalOffset`
const LIFT: Vec3 = Vec3 { x: 0.0, y: 0.05, z: 0.0 };

/// `lastGoodColliderCentre`, `lastGoodPos` and `lastGoodRot`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LastGood {
    centre: Vec3,
    pos: Vec3,
    rot: Quat,
}

fn pose(world: &World, e: Entity) -> (Vec3, Quat) {
    #[cfg(feature = "physx")]
    if let Some(p) = super::physx::live_pose(world, e) {
        return p;
    }
    world_frame(world, e)
}

/// port: DroppedItem.GetColliderCentre — of an unparented item; `None`: its world model has no collider.
#[crate::probe::hit]
fn collider_centre(world: &World, e: Entity, (pos, rot): (Vec3, Quat)) -> Option<Vec3> {
    let model = super::world_model::model_of(world, e)?;
    let parts = world.get_resource::<Physics>()?.world_models.placed_parts(model, pos, rot, Vec3::ONE);
    // TODO(exact): GetComponentInChildren's first collider, a trigger included
    let b = parts.first()?.geom.aabb();
    Some((b.min + b.max) * 0.5 + LIFT)
}

fn good_now(world: &World, e: Entity) -> Option<LastGood> {
    let (pos, rot) = pose(world, e);
    collider_centre(world, e, (pos, rot)).map(|centre| LastGood { centre, pos, rot })
}

/// `hasLastPos = false` and a check, as `PostInitShared` and `SettleOnGround` do: where `e` is now is good.
pub fn start(world: &mut World, e: Entity) {
    if world.get::<WorldItem>(e).is_none() {
        return;
    }
    let good = good_now(world, e);
    if let Some(mut w) = world.get_mut::<WorldItem>(e) {
        w.3 = good;
    }
}

/// port: DroppedItem.OnPositionalNetworkUpdate
#[crate::probe::hit]
fn on_dropped_item(world: &mut World, e: Entity) {
    if !flags::has(world, e, RESERVED3) {
        check(world, e);
    }
}

/// Every positional update passes here; only a world item reaches the tagged fn.
pub fn on_positional_network_update(world: &mut World, e: Entity) {
    if world.get::<WorldItem>(e).is_some() {
        on_dropped_item(world, e);
    }
}

/// port: DroppedItem.CheckValidPosition
/// TODO(exact): a parented item (its last centre moves with the parent) is not checked
#[crate::probe::hit]
fn check(world: &mut World, e: Entity) {
    if !has_body(world, e) || parent_entity(world, e).is_some() {
        return;
    }
    let Some(now) = good_now(world, e) else { return };
    let own = world.get::<Networkable>(e).map(|n| n.id.0);
    let last = world.get::<WorldItem>(e).and_then(|w| w.3);
    let through = last.filter(|l| {
        let d = now.centre - l.centre;
        crate::physics::game_port::trace_realm(world, l.centre, normalized_v(d), 0.0, magnitude(d), super::MASK, own).is_some()
    });
    match through {
        Some(l) => put_back(world, e, l.pos + LIFT, l.rot),
        None => {
            if let Some(mut w) = world.get_mut::<WorldItem>(e) {
                w.3 = Some(now);
            }
        }
    }
}

/// The last good pose, at rest. Gotcha: no `hasChanged` for the tick: `NetworkPositionTick` clears it after this.
fn put_back(world: &mut World, e: Entity, pos: Vec3, rot: Quat) {
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = pos.into();
        tf.rotation = euler_angles(rot).into();
    }
    crate::entity::colliders::move_colliders(world, e);
    if let Some(mut b) = world.get_mut::<ItemBody>(e) {
        b.velocity = Vec3::ZERO;
    }
    #[cfg(feature = "physx")]
    super::physx::stop_at(world, e, pos, rot);
}

fn has_body(world: &World, e: Entity) -> bool {
    #[cfg(feature = "physx")]
    if super::physx::has_body(world, e) {
        return true;
    }
    world.get::<ItemBody>(e).is_some()
}
